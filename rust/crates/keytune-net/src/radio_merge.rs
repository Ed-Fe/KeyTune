//! Uma lista só a partir de várias buscas do diretório, como se fosse uma
//! (`radio/merge.py` do Python).
//!
//! Um idioma junta várias grafias, e o diretório só busca uma por vez. O paginador
//! pede um pedaço de cada grafia, intercala tudo pela audiência (o mesmo critério
//! de cada busca) e tira as rádios repetidas. Para a tela, é uma lista paginada
//! comum: a página seguinte continua de onde a anterior parou.

use std::collections::{HashSet, VecDeque};

use crate::Page;
use crate::http::Result;
use crate::radio::{self, Station};

/// Quantas buscas podem estar no ar ao mesmo tempo; o resto espera a vez.
const PARALLEL_FETCHES: usize = 6;

/// `fetch(start, count)` devolve rádios em ordem decrescente de audiência.
pub type Fetch = Box<dyn Fn(usize, usize) -> Result<Page<Station>> + Send + Sync>;

struct Source {
    fetch: Fetch,
    chunk_size: usize,
    buffer: VecDeque<Station>,
    next_start: usize,
    has_more: bool,
    returned: HashSet<String>,
}

/// `page(start, count)` sobre várias fontes.
///
/// Se uma busca falha, a página inteira falha e a fonte fica como estava, para o
/// próximo pedido tentar de novo: seguir sem ela deixaria a lista incompleta, ou
/// fora de ordem quando ela voltasse.
pub struct MergedPager {
    sources: Vec<Source>,
    produced: Vec<Station>,
    seen: HashSet<String>,
}

impl MergedPager {
    /// Cada fonte vem com o tamanho do seu pedaço: uma grafia com poucas rádios
    /// pede só essas, em vez de um pedaço inteiro.
    pub fn new(sources: Vec<(Fetch, usize)>, chunk_size: usize) -> Self {
        let default = chunk_size.max(1);
        let source = |(fetch, wanted): (Fetch, usize)| Source {
            fetch,
            chunk_size: wanted.clamp(1, default),
            buffer: VecDeque::new(),
            next_start: 0,
            has_more: true,
            returned: HashSet::new(),
        };
        Self { sources: sources.into_iter().map(source).collect(), produced: Vec::new(), seen: HashSet::new() }
    }

    pub fn page(&mut self, start: usize, count: usize) -> Result<Page<Station>> {
        let wanted = start + count.max(1);
        // Uma falha sobe daqui; o que já entrou na lista fica guardado para a próxima vez.
        while self.produced.len() < wanted && self.take_next()? {}
        let end = wanted.min(self.produced.len());
        let items = self.produced.get(start..end).unwrap_or_default().to_vec();
        let has_more = self.produced.len() > wanted || self.can_produce_more();
        Ok(Page { items, has_more, next: None })
    }

    fn can_produce_more(&self) -> bool {
        self.sources.iter().any(|source| !source.buffer.is_empty() || source.has_more)
    }

    /// Busca o próximo pedaço de toda fonte vazia que ainda tem o que dar.
    fn refill(&mut self) -> Result<()> {
        let empty: Vec<usize> = (0..self.sources.len())
            .filter(|&index| self.sources[index].buffer.is_empty() && self.sources[index].has_more)
            .collect();
        let mut outcomes = Vec::new();
        for batch in empty.chunks(PARALLEL_FETCHES) {
            let sources = &self.sources;
            let fetched: Vec<Result<Page<Station>>> = std::thread::scope(|scope| {
                let started: Vec<_> = batch
                    .iter()
                    .map(|&index| {
                        let source = &sources[index];
                        scope.spawn(move || (source.fetch)(source.next_start, source.chunk_size))
                    })
                    .collect();
                started
                    .into_iter()
                    .map(|handle| handle.join().unwrap_or_else(|_| Err(crate::http::Error::Network(String::new()))))
                    .collect()
            });
            outcomes.extend(batch.iter().copied().zip(fetched));
        }
        let mut first_error = None;
        for (index, outcome) in outcomes {
            let page = match outcome {
                Ok(page) => page,
                Err(error) => {
                    // A fonte continua com o que tinha: o próximo pedido tenta de novo.
                    first_error.get_or_insert(error);
                    continue;
                }
            };
            let source = &mut self.sources[index];
            let keys: HashSet<String> = page.items.iter().map(Station::key).collect();
            // Uma página que só repete o que a própria fonte já deu não leva a nada:
            // a fonte acabou, mesmo dizendo que há mais.
            let repeats_itself = !page.items.is_empty() && keys.is_subset(&source.returned);
            source.returned.extend(keys);
            source.has_more = page.has_more && !page.items.is_empty() && !repeats_itself;
            source.buffer.extend(page.items);
            source.next_start += source.chunk_size;
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Põe na lista a próxima rádio inédita; `false` quando não há mais nenhuma.
    fn take_next(&mut self) -> Result<bool> {
        loop {
            // Toda fonte precisa ter a cabeça à vista antes da escolha, senão a
            // ordem por audiência se perderia na emenda entre pedaços.
            self.refill()?;
            let best = self
                .sources
                .iter_mut()
                .filter(|source| !source.buffer.is_empty())
                .max_by_key(|source| source.buffer.front().map_or(0, |station| station.click_count));
            let Some(best) = best else { return Ok(false) };
            let Some(station) = best.buffer.pop_front() else { return Ok(false) };
            if self.seen.insert(station.key()) {
                self.produced.push(station);
                return Ok(true);
            }
        }
    }
}

/// A busca de uma grafia de idioma no diretório.
pub fn language_source(name: &str) -> Fetch {
    let query = radio::Query::Language(name.to_owned());
    Box::new(move |start, count| radio::stations_sized(&query, start, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Error;
    use std::sync::{Arc, Mutex};

    fn station(name: &str, clicks: i64) -> Station {
        Station {
            name: name.to_owned(),
            stream_url: format!("https://example.com/{name}"),
            station_uuid: name.to_owned(),
            click_count: clicks,
            ..Station::default()
        }
    }

    type Calls = Arc<Mutex<Vec<(usize, usize)>>>;

    /// Uma fonte que se comporta como o diretório: respeita o início e o tamanho.
    fn source(stations: Vec<Station>) -> (Fetch, Calls) {
        let calls: Calls = Arc::default();
        let seen = calls.clone();
        let fetch = move |start: usize, count: usize| {
            seen.lock().unwrap().push((start, count));
            let items: Vec<Station> = stations.iter().skip(start).take(count).cloned().collect();
            Ok(Page { items, has_more: start + count < stations.len(), next: None })
        };
        (Box::new(fetch), calls)
    }

    fn names(page: &Page<Station>) -> Vec<&str> {
        page.items.iter().map(|station| station.name.as_str()).collect()
    }

    #[test]
    fn sources_are_interleaved_by_audience_without_repeats() {
        let shared = station("shared", 70);
        let (first, _) = source(vec![station("a", 100), shared.clone(), station("b", 10)]);
        let (second, _) = source(vec![station("c", 90), shared, station("d", 5)]);
        let mut pager = MergedPager::new(vec![(first, 2), (second, 2)], 2);
        let page = pager.page(0, 3).unwrap();
        let rest = pager.page(3, 3).unwrap();
        assert_eq!(names(&page), ["a", "c", "shared"]);
        assert!(page.has_more);
        assert_eq!(names(&rest), ["b", "d"]);
        assert!(!rest.has_more);
    }

    #[test]
    fn a_failure_reaches_the_caller_and_the_next_request_retries() {
        let attempts = Arc::new(Mutex::new(Vec::new()));
        let seen = attempts.clone();
        let flaky: Fetch = Box::new(move |start, count| {
            let mut attempts = seen.lock().unwrap();
            attempts.push(start);
            if attempts.len() == 1 {
                return Err(Error::Network("fora do ar".into()));
            }
            Ok(Page {
                items: vec![station("a", 5)].into_iter().skip(start).take(count).collect(),
                has_more: false,
                next: None,
            })
        });
        let (healthy, healthy_calls) = source(vec![station("b", 3)]);
        let mut pager = MergedPager::new(vec![(flaky, 50), (healthy, 50)], 50);
        assert!(pager.page(0, 50).is_err());
        let page = pager.page(0, 50).unwrap();
        assert_eq!(names(&page), ["a", "b"]);
        assert_eq!(*attempts.lock().unwrap(), [0, 0]);
        assert_eq!(*healthy_calls.lock().unwrap(), [(0, 50)]);
    }

    #[test]
    fn a_failed_load_more_keeps_the_first_page_and_does_not_end_the_list() {
        let stations: Vec<Station> = (0..4).map(|index| station(&index.to_string(), 100 - index)).collect();
        let fail = Arc::new(Mutex::new(false));
        let (inner, _) = source(stations);
        let broken = fail.clone();
        let fetch: Fetch = Box::new(move |start, count| {
            if *broken.lock().unwrap() { Err(Error::Network("fora do ar".into())) } else { inner(start, count) }
        });
        let mut pager = MergedPager::new(vec![(fetch, 2)], 2);
        let first = pager.page(0, 2).unwrap();
        *fail.lock().unwrap() = true;
        assert!(pager.page(2, 2).is_err());
        *fail.lock().unwrap() = false;
        assert!(first.has_more);
        assert_eq!(names(&pager.page(2, 2).unwrap()), ["2", "3"]);
    }

    #[test]
    fn each_source_asks_only_for_its_own_chunk() {
        let (big, big_calls) = source((0..10).map(|index| station(&format!("big{index}"), 100 - index)).collect());
        let (small, small_calls) = source(vec![station("small", 1)]);
        let mut pager = MergedPager::new(vec![(big, 40), (small, 1)], 5);
        pager.page(0, 3).unwrap();
        assert_eq!(*big_calls.lock().unwrap(), [(0, 5)]);
        assert_eq!(*small_calls.lock().unwrap(), [(0, 1)]);
    }

    #[test]
    fn an_error_reaches_the_caller_when_nothing_answers() {
        let broken = || -> Fetch { Box::new(|_, _| Err(Error::Network("fora do ar".into()))) };
        assert!(MergedPager::new(vec![(broken(), 50), (broken(), 50)], 50).page(0, 50).is_err());
    }

    #[test]
    fn a_source_that_repeats_itself_ends_instead_of_looping() {
        let stuck: Fetch = Box::new(|_, _| Ok(Page { items: vec![station("a", 5)], has_more: true, next: None }));
        let page = MergedPager::new(vec![(stuck, 1)], 1).page(0, 50).unwrap();
        assert_eq!(names(&page), ["a"]);
        assert!(!page.has_more);
    }

    #[test]
    fn a_page_already_built_is_not_fetched_again() {
        let (fetch, calls) = source((0..5).map(|index| station(&index.to_string(), 100 - index)).collect());
        let mut pager = MergedPager::new(vec![(fetch, 10)], 10);
        pager.page(0, 2).unwrap();
        pager.page(0, 2).unwrap();
        assert_eq!(*calls.lock().unwrap(), [(0, 10)]);
    }
}
