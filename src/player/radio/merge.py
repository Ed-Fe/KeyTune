"""Uma lista só a partir de várias buscas do diretório, como se fosse uma.

Um idioma junta várias grafias, e o diretório só busca uma por vez. O paginador
pede um pedaço de cada grafia, intercala tudo pela audiência (o mesmo critério
de cada busca) e tira as rádios repetidas. Para a tela, é uma lista paginada
comum: a página seguinte continua de onde a anterior parou.
"""

import threading
from collections import deque
from concurrent.futures import ThreadPoolExecutor

from .client import RadioBrowserError
from .models import RadioResultPage

# Quantas buscas podem estar no ar ao mesmo tempo; o resto espera a vez.
_PARALLEL_FETCHES = 4


class _Source:
    def __init__(self, fetch_page):
        self.fetch_page = fetch_page
        self.buffer = deque()
        self.next_start = 0
        self.has_more = True


class MergedStationPager:
    """``page(start, count)`` sobre várias fontes ``fetch_page(start, count)``.

    As fontes devolvem RadioResultPage com rádios em ordem decrescente de
    audiência. Uma fonte que falha sai da lista; só quando todas falham sem
    ter dado nada o erro chega a quem pediu.
    """

    def __init__(self, sources, *, chunk_size=50):
        self._sources = [_Source(fetch_page) for fetch_page in sources]
        self._chunk_size = max(1, int(chunk_size))
        self._produced = []
        self._seen_keys = set()
        self._last_error = None
        self._lock = threading.Lock()

    def page(self, start, count):
        start = max(0, int(start))
        count = max(1, int(count))
        with self._lock:
            wanted = start + count
            while len(self._produced) < wanted and self._take_next():
                pass
            if not self._produced and self._last_error is not None:
                raise RadioBrowserError(str(self._last_error)) from self._last_error
            results = self._produced[start:wanted]
            has_more = len(self._produced) > wanted or self._can_produce_more()
            return RadioResultPage(results=list(results), has_more=has_more)

    def _can_produce_more(self):
        return any(source.buffer or source.has_more for source in self._sources)

    def _refill(self):
        """Busca o próximo pedaço de toda fonte vazia que ainda tem o que dar."""
        empty = [source for source in self._sources if not source.buffer and source.has_more]
        if not empty:
            return

        def fetch(source):
            try:
                return source, source.fetch_page(source.next_start, self._chunk_size), None
            except Exception as exc:
                return source, None, exc

        if len(empty) == 1:
            outcomes = [fetch(empty[0])]
        else:
            with ThreadPoolExecutor(max_workers=min(_PARALLEL_FETCHES, len(empty))) as executor:
                outcomes = list(executor.map(fetch, empty))

        for source, page, error in outcomes:
            if error is not None:
                self._last_error = error
                source.has_more = False
                continue
            results = list(page.results or [])
            source.buffer.extend(results)
            source.next_start += self._chunk_size
            source.has_more = bool(page.has_more and results)

    def _take_next(self):
        """Põe na lista a próxima rádio inédita; ``False`` quando não há mais nenhuma."""
        while True:
            # Toda fonte precisa ter a cabeça à vista antes da escolha, senão a
            # ordem por audiência se perderia na emenda entre pedaços.
            self._refill()
            ready = [source for source in self._sources if source.buffer]
            if not ready:
                return False
            best = max(ready, key=lambda source: getattr(source.buffer[0], "click_count", 0))
            station = best.buffer.popleft()
            key = getattr(station, "key", None) or id(station)
            if key in self._seen_keys:
                continue
            self._seen_keys.add(key)
            self._produced.append(station)
            return True
