//! Uma aba de playlist: itens, fila, ordem aleatória e o que está tocando.
//!
//! Porte de `playlists/models.py`. A ordem aleatória, o histórico de Anterior e
//! a fila seguem as mesmas regras; `tests/reference.rs` repete sequências de
//! operações e compara o estado inteiro com o do Python.

use std::collections::{HashMap, HashSet, VecDeque};

use serde_json::{Map, Value, json};

use crate::constants::{
    AUTODJ_BEAT_COUNTS, AUTODJ_PROFILES, DEFAULT_EQUALIZER_PRESET_ID, MAX_CROSSFADE_SECONDS, REPEAT_MODES, REPEAT_OFF,
};
use crate::i18n::tr;
use crate::paths::{basename, display_name, file_stem};
use crate::pyvalue::{float, in_order, int, string_or_empty, truthy};

/// Quantas faixas ouvidas no aleatório o comando Anterior consegue refazer.
const SHUFFLE_HISTORY_LIMIT: usize = 200;
const FOLDER_SORTS: [&str; 5] = ["name", "modified", "created", "type", "size"];

/// A ordem das chaves de uma playlist no `session.json`, a de `PlaylistState.to_dict` no Python.
const KEY_ORDER: [&str; 30] = [
    "title",
    "items",
    "custom_queue",
    "browser_item_labels",
    "current_index",
    "current_media_path",
    "last_position_ms",
    "was_playing",
    "source_path",
    "shuffle_enabled",
    "repeat_mode",
    "tab_type",
    "folder_root_path",
    "folder_current_path",
    "folder_selected_path",
    "folder_sort_by",
    "folder_sort_descending",
    "equalizer_custom",
    "equalizer_enabled",
    "equalizer_preset_id",
    "playback_gain_db",
    "autodj_session",
    "autodj_source_title",
    "autodj_source_items",
    "autodj_source_labels",
    "autodj_remaining_items",
    "autodj_history",
    "autodj_preparation_paused",
    "autodj_settings",
    "standalone_tab",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// De onde sai o embaralhamento. O fixo existe para comparar com o Python.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shuffler {
    #[default]
    Random,
    Reverse,
}

impl Shuffler {
    fn shuffle(self, items: &mut [usize]) {
        match self {
            Self::Random => fastrand::shuffle(items),
            Self::Reverse => items.reverse(),
        }
    }

    fn pick(self, count: usize) -> usize {
        match self {
            Self::Random => fastrand::usize(1..count),
            Self::Reverse => 1,
        }
    }
}

/// O que uma playlist mudou em relação às preferências do AutoDJ.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoDjOverrides {
    pub enabled: Option<bool>,
    pub profile: Option<String>,
    pub beats: Option<i64>,
    pub transition_sounds: Option<bool>,
    pub crossfade_seconds: Option<i64>,
}

impl AutoDjOverrides {
    fn from_value(value: Option<&Value>) -> Self {
        let Some(Value::Object(data)) = value else {
            return Self::default();
        };
        let flag = |key: &str| match data.get(key)? {
            Value::Null => None,
            Value::String(text) => match text.trim().to_lowercase().as_str() {
                "1" | "true" | "on" | "yes" | "sim" => Some(true),
                "0" | "false" | "off" | "no" | "nao" | "não" => Some(false),
                _ => None,
            },
            other @ (Value::Bool(_) | Value::Number(_)) => Some(truthy(other)),
            _ => None,
        };
        let number = |key: &str| data.get(key).filter(|v| !v.is_boolean()).and_then(int);
        Self {
            enabled: flag("enabled"),
            profile: data
                .get("profile")
                .and_then(Value::as_str)
                .map(|p| p.trim().to_lowercase())
                .filter(|p| AUTODJ_PROFILES.contains(&p.as_str())),
            beats: number("beats").filter(|b| AUTODJ_BEAT_COUNTS.contains(b)),
            transition_sounds: flag("transition_sounds"),
            crossfade_seconds: number("crossfade_seconds").map(|s| s.clamp(0, MAX_CROSSFADE_SECONDS)),
        }
    }

    fn to_value(&self) -> Value {
        let mut data = Map::new();
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                data.insert(key.to_owned(), value);
            }
        };
        put("enabled", self.enabled.map(Value::from));
        put("profile", self.profile.clone().map(Value::from));
        put("beats", self.beats.map(Value::from));
        put("transition_sounds", self.transition_sounds.map(Value::from));
        put("crossfade_seconds", self.crossfade_seconds.map(Value::from));
        Value::Object(data)
    }
}

/// Os nomes usados na linha da playlist salva.
const M3U_AUTODJ_KEYS: [(&str, &str); 5] = [
    ("enabled", "enabled"),
    ("profile", "profile"),
    ("beats", "beats"),
    ("sounds", "transition_sounds"),
    ("crossfade", "crossfade_seconds"),
];
const M3U_AUTODJ_DIRECTIVE: &str = "#KEYTUNE-AUTODJ:";

impl AutoDjOverrides {
    /// Lê a linha `#KEYTUNE-AUTODJ:enabled=on;beats=32` de um arquivo salvo.
    pub fn from_m3u(line: &str) -> Self {
        let text = line.get(M3U_AUTODJ_DIRECTIVE.len()..).unwrap_or_default();
        let mut data = Map::new();
        for (key, value) in text.split(';').filter_map(|part| part.split_once('=')) {
            let key = key.trim().to_lowercase();
            if let Some((_, name)) = M3U_AUTODJ_KEYS.iter().find(|(short, _)| *short == key) {
                data.insert((*name).to_owned(), value.trim().into());
            }
        }
        Self::from_value(Some(&Value::Object(data)))
    }

    /// A linha para o arquivo, ou nada se a playlist segue as preferências.
    pub fn to_m3u(&self) -> Option<String> {
        let data = self.to_value();
        let parts: Vec<String> = M3U_AUTODJ_KEYS
            .iter()
            .filter_map(|(short, name)| {
                let text = match data.get(name)? {
                    Value::Bool(flag) => if *flag { "on" } else { "off" }.to_owned(),
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                Some(format!("{short}={text}"))
            })
            .collect();
        (!parts.is_empty()).then(|| format!("{M3U_AUTODJ_DIRECTIVE}{}", parts.join(";")))
    }
}

/// Uma entrada do histórico do aleatório: o caminho e em que ordem foi ouvido.
type Heard = (String, Option<u64>);

#[derive(Debug, Clone, PartialEq)]
struct Position {
    current: Option<usize>,
    last_position_ms: i64,
    was_playing: bool,
    queue: VecDeque<String>,
    autodj_next: Option<String>,
    order: Vec<usize>,
    order_position: usize,
    history: Vec<Heard>,
    history_cursor: Option<usize>,
    generation: u64,
    gain_db: f64,
}

/// O que tocava antes de uma troca, para voltar se a faixa nova falhar.
#[derive(Debug, Clone)]
pub struct Snapshot(Position);

#[derive(Debug, Clone)]
pub struct Playlist {
    pub title: String,
    items: Vec<String>,
    labels: Vec<String>,
    index: HashMap<String, usize>,
    /// Muda a cada alteração dos itens: a tela sabe quando refazer a lista.
    revision: u64,
    at: Position,
    pub source_path: Option<String>,
    shuffle: bool,
    pub shuffler: Shuffler,
    repeat_mode: String,
    pub standalone_tab: bool,
    pub equalizer_custom: bool,
    pub equalizer_enabled: bool,
    pub equalizer_preset_id: String,
    pub autodj: AutoDjOverrides,
    /// Campos que só a sessão usa (pasta e sessão do AutoDJ), regravados como vieram.
    carried: Map<String, Value>,
}

impl Playlist {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            items: Vec::new(),
            labels: Vec::new(),
            index: HashMap::new(),
            revision: 0,
            at: Position {
                current: None,
                last_position_ms: 0,
                was_playing: false,
                queue: VecDeque::new(),
                autodj_next: None,
                order: Vec::new(),
                order_position: 0,
                history: Vec::new(),
                history_cursor: None,
                generation: 0,
                gain_db: 0.0,
            },
            source_path: None,
            shuffle: false,
            shuffler: Shuffler::default(),
            repeat_mode: REPEAT_OFF.to_owned(),
            standalone_tab: false,
            equalizer_custom: false,
            equalizer_enabled: false,
            equalizer_preset_id: DEFAULT_EQUALIZER_PRESET_ID.to_owned(),
            autodj: AutoDjOverrides::default(),
            carried: carried_fields(&Map::new()),
        }
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.index.get(path).copied()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.at.current
    }

    pub fn current_path(&self) -> Option<&str> {
        self.at.current.map(|index| self.items[index].as_str())
    }

    pub fn current_label(&self) -> Option<&str> {
        self.at.current.map(|index| self.labels[index].as_str())
    }

    pub fn position_ms(&self) -> i64 {
        self.at.last_position_ms
    }

    pub fn was_playing(&self) -> bool {
        self.at.was_playing
    }

    /// Guarda onde a mídia parou, para retomar depois.
    pub fn remember_position(&mut self, position_ms: i64, playing: bool) {
        self.at.last_position_ms = position_ms.max(0);
        self.at.was_playing = playing;
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat_mode(&self) -> &str {
        &self.repeat_mode
    }

    pub fn set_repeat_mode(&mut self, mode: &str) {
        self.repeat_mode = if REPEAT_MODES.contains(&mode) { mode } else { REPEAT_OFF }.to_owned();
    }

    pub fn is_folder_tab(&self) -> bool {
        self.carried.get("tab_type").and_then(Value::as_str) == Some("folder")
    }

    /// Um campo que a playlist só guarda (a sessão do AutoDJ usa estes).
    pub fn carried(&self, key: &str) -> Option<&Value> {
        self.carried.get(key)
    }

    pub fn set_carried(&mut self, key: &str, value: Value) {
        self.carried.insert(key.to_owned(), value);
    }

    /// Desmarca a faixa que o AutoDJ tinha escolhido para vir a seguir.
    pub fn clear_autodj_next(&mut self) {
        self.at.autodj_next = None;
    }

    /// Liga ou desliga o aleatório, mantendo a faixa atual.
    pub fn set_shuffle(&mut self, enabled: bool) {
        self.shuffle = enabled;
        self.at.history = Vec::new();
        self.at.history_cursor = None;
        self.reset_order(self.at.current, true);
        if let (true, Some(current)) = (enabled, self.at.current) {
            self.record_history(current);
        }
    }

    // Itens

    fn replace_items(&mut self, items: Vec<String>, labels: Vec<Option<String>>) {
        // Qualquer mudança nos itens faz da aba uma playlist comum: o próximo
        // arquivo aberto não pode apagar o que a pessoa pôs ali.
        self.standalone_tab = false;
        let mut wanted: HashMap<&str, VecDeque<String>> = HashMap::new();
        for (item, label) in items.iter().zip(labels) {
            if let Some(label) = label.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()) {
                wanted.entry(item).or_default().push_back(label);
            }
        }
        let labels = items
            .iter()
            .map(|item| {
                let given = wanted.get_mut(item.as_str()).and_then(VecDeque::pop_front);
                given.unwrap_or_else(|| display_name(item).to_owned())
            })
            .collect();
        self.index = items.iter().enumerate().map(|(index, item)| (item.clone(), index)).collect();
        self.items = items;
        self.labels = labels;
        self.revision += 1;
    }

    fn forget_playback(&mut self) {
        self.at = Position { generation: self.at.generation, gain_db: self.at.gain_db, ..Self::new("").at };
    }

    pub fn clear(&mut self) {
        self.replace_items(Vec::new(), Vec::new());
        self.forget_playback();
        self.at.gain_db = 0.0;
    }

    /// Troca todos os itens. `start` escolhe a faixa atual; `None` não escolhe nenhuma.
    pub fn set_items(&mut self, items: Vec<String>, labels: Option<Vec<String>>, start: Option<usize>) {
        let labels = labels.unwrap_or_default().into_iter().map(Some).collect::<Vec<_>>();
        let labels = labels.into_iter().chain(std::iter::repeat(None)).take(items.len()).collect();
        self.replace_items(items, labels);
        if self.items.is_empty() {
            self.forget_playback();
            return;
        }
        self.at.history = Vec::new();
        self.at.history_cursor = None;
        match start {
            Some(start) => {
                self.select(start);
            }
            None => {
                self.at.current = None;
                self.at.last_position_ms = 0;
                self.at.was_playing = false;
                self.reset_order(Some(0), true);
            }
        }
    }

    /// Troca o nome de um item. `false` se ele não está aqui ou já se chama assim.
    pub fn rename(&mut self, path: &str, label: &str) -> bool {
        let Some(index) = self.index_of(path).filter(|index| self.labels[*index] != label) else { return false };
        label.clone_into(&mut self.labels[index]);
        self.revision += 1;
        true
    }

    /// Junta itens no fim, pulando os que já estão na playlist. Devolve os que entraram.
    pub fn append(&mut self, new_items: impl IntoIterator<Item = (String, Option<String>)>) -> Vec<String> {
        let mut seen: HashSet<String> = self.index.keys().cloned().collect();
        let mut items = self.items.clone();
        let mut labels: Vec<Option<String>> = self.labels.iter().cloned().map(Some).collect();
        let mut added = Vec::new();
        for (item, label) in new_items {
            if item.is_empty() || !seen.insert(item.clone()) {
                continue;
            }
            items.push(item.clone());
            labels.push(label);
            added.push(item);
        }
        if !added.is_empty() {
            self.replace_items(items, labels);
            self.sync_order();
        }
        added
    }

    /// Troca a ordem dos itens sem mexer na faixa atual nem na fila.
    pub fn reorder(&mut self, items: Vec<String>) {
        let current = self.current_path().map(str::to_owned);
        let old_order: Vec<String> = self.at.order.iter().filter_map(|index| self.items.get(*index).cloned()).collect();
        let labels: HashMap<String, String> = self.items.iter().cloned().zip(self.labels.iter().cloned()).collect();
        let labels = items.iter().map(|item| labels.get(item).cloned()).collect();
        self.replace_items(items, labels);
        self.at.current = current.as_deref().and_then(|path| self.index_of(path));
        if self.shuffle {
            let mut order: Vec<usize> = old_order.iter().filter_map(|path| self.index_of(path)).collect();
            let present: HashSet<usize> = order.iter().copied().collect();
            order.extend((0..self.items.len()).filter(|index| !present.contains(index)));
            self.at.order = order;
        } else {
            self.at.order = (0..self.items.len()).collect();
        }
        self.at.order_position = self.current_order_position().unwrap_or(0);
        self.prune_history();
    }

    /// Troca o item atual com o vizinho. Devolve o índice novo.
    pub fn move_item(&mut self, index: usize, direction: Direction) -> Option<usize> {
        let target = match direction {
            Direction::Previous => index.checked_sub(1)?,
            Direction::Next => index + 1,
        };
        if index >= self.items.len() || target >= self.items.len() {
            return None;
        }
        let mut items = self.items.clone();
        items.swap(index, target);
        self.reorder(items);
        Some(target)
    }

    /// Tira itens. Se a faixa atual sair, a que ficou no lugar dela vira a atual.
    pub fn remove(&mut self, indexes: &[usize]) -> bool {
        let removed: HashSet<usize> = indexes.iter().copied().filter(|index| *index < self.items.len()).collect();
        if removed.is_empty() {
            return false;
        }
        let current = self.at.current;
        let keep = |index: &usize| !removed.contains(index);
        let items: Vec<String> = (0..self.items.len()).filter(keep).map(|i| self.items[i].clone()).collect();
        self.reorder(items);
        if self.items.is_empty() {
            self.forget_playback();
        } else if let Some(old) = current.filter(|index| removed.contains(index)) {
            let before = removed.iter().filter(|index| **index < old).count();
            self.at.current = Some((old - before).min(self.items.len() - 1));
            self.at.last_position_ms = 0;
            self.at.was_playing = false;
            self.sync_order();
        }
        let index = &self.index;
        self.at.queue.retain(|path| index.contains_key(path));
        true
    }

    // Fila

    pub fn enqueue(&mut self, path: &str, label: Option<String>) -> bool {
        if path.is_empty() {
            return false;
        }
        self.append([(path.to_owned(), label)]);
        if self.is_queued(path) {
            return false;
        }
        self.at.queue.push_back(path.to_owned());
        true
    }

    pub fn dequeue(&mut self, path: &str) -> bool {
        let before = self.at.queue.len();
        self.at.queue.retain(|queued| queued != path);
        self.at.queue.len() != before
    }

    pub fn is_queued(&self, path: &str) -> bool {
        self.at.queue.iter().any(|queued| queued == path)
    }

    pub fn queue(&self) -> impl Iterator<Item = &str> {
        self.at.queue.iter().map(String::as_str)
    }

    pub fn clear_queue(&mut self) -> bool {
        let had = !self.at.queue.is_empty();
        self.at.queue.clear();
        had
    }

    pub fn move_queued(&mut self, position: usize, direction: Direction) -> Option<usize> {
        let target = match direction {
            Direction::Previous => position.checked_sub(1)?,
            Direction::Next => position + 1,
        };
        if position >= self.at.queue.len() || target >= self.at.queue.len() {
            return None;
        }
        self.at.queue.swap(position, target);
        Some(target)
    }

    /// Marca a próxima faixa do AutoDJ. A fila da pessoa vem antes dela.
    pub fn set_autodj_next(&mut self, path: &str) -> bool {
        if !self.at.queue.is_empty() || !self.index.contains_key(path) {
            return false;
        }
        self.at.autodj_next = Some(path.to_owned());
        true
    }

    // Escolha da faixa

    /// Escolhe uma faixa a pedido da pessoa.
    pub fn select(&mut self, index: usize) -> Option<&str> {
        self.select_with(index, true, true)
    }

    fn select_with(&mut self, index: usize, reset_order: bool, record: bool) -> Option<&str> {
        if self.items.is_empty() {
            self.clear();
            return None;
        }
        let index = index.min(self.items.len() - 1);
        self.at.current = Some(index);
        self.at.last_position_ms = 0;
        if reset_order {
            self.at.autodj_next = None;
            self.reset_order(Some(index), true);
        } else {
            self.sync_order();
        }
        if record {
            self.record_history(index);
        }
        self.current_path()
    }

    /// A faixa que viria, sem mudar nada.
    pub fn peek(&self, direction: Direction, wrap: bool) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        let mut copy = self.clone();
        copy.sync_order();
        if direction == Direction::Next {
            if let Some(queued) = copy.at.queue.iter().find(|path| copy.index.contains_key(*path)) {
                return Some(queued.clone());
            }
            if let Some(next) = copy.at.autodj_next.as_ref().filter(|path| copy.index.contains_key(*path)) {
                return Some(next.clone());
            }
            // Ao dar a volta no aleatório a ordem é sorteada de novo: não há resposta ainda.
            if copy.shuffle && copy.step_target(direction).is_none() {
                return None;
            }
        }
        copy.advance(direction, wrap).map(str::to_owned)
    }

    /// No aleatório, para onde o passo iria sem dar a volta.
    fn step_target(&self, direction: Direction) -> Option<usize> {
        if let (Direction::Next, Some(cursor)) = (direction, self.at.history_cursor)
            && cursor + 1 < self.at.history.len()
        {
            return Some(cursor + 1);
        }
        match direction {
            Direction::Next => Some(self.at.order_position + 1).filter(|p| *p < self.at.order.len()),
            Direction::Previous => self.at.order_position.checked_sub(1),
        }
    }

    /// Vai para a faixa seguinte ou anterior. `wrap` dá a volta na lista.
    pub fn advance(&mut self, direction: Direction, wrap: bool) -> Option<&str> {
        if self.items.is_empty() {
            return None;
        }
        self.sync_order();
        if direction == Direction::Next {
            while let Some(path) = self.at.queue.pop_front() {
                if let Some(index) = self.index_of(&path) {
                    self.at.autodj_next = None;
                    self.bring_next(index);
                    return self.select_with(index, false, true);
                }
            }
            if let Some(index) = self.at.autodj_next.take().and_then(|path| self.index_of(&path)) {
                self.bring_next(index);
                return self.select_with(index, false, true);
            }
        }
        if !self.shuffle {
            let index = self.neighbour(direction, wrap)?;
            return self.select_with(index, false, true);
        }

        self.prune_history();
        match (direction, self.at.history_cursor) {
            (Direction::Previous, Some(0)) => {
                return if wrap { self.step_before_history() } else { None };
            }
            (Direction::Previous, Some(cursor)) => return self.go_to_history(cursor - 1),
            (Direction::Next, Some(cursor)) if cursor + 1 < self.at.history.len() => {
                return self.go_to_history(cursor + 1);
            }
            _ => {}
        }
        let target = match direction {
            Direction::Next => Some(self.at.order_position + 1).filter(|p| *p < self.at.order.len()),
            Direction::Previous => self.at.order_position.checked_sub(1),
        };
        if let Some(position) = target {
            return self.go_to_order(position);
        }
        if !wrap {
            return None;
        }
        if direction == Direction::Previous {
            return self.go_to_order(self.at.order.len() - 1);
        }
        // Volta nova: outra ordem, e a faixa que acabou não pode ser a primeira.
        self.reset_order(self.at.current, false);
        self.go_to_order(0)
    }

    fn neighbour(&self, direction: Direction, wrap: bool) -> Option<usize> {
        let count = self.items.len() as i64;
        let current = self.at.current.map_or(-1, |index| index as i64);
        let target = current + if direction == Direction::Next { 1 } else { -1 };
        if wrap {
            Some(target.rem_euclid(count) as usize)
        } else {
            usize::try_from(target).ok().filter(|index| *index < self.items.len())
        }
    }

    fn go_to_order(&mut self, position: usize) -> Option<&str> {
        self.at.order_position = position;
        let index = *self.at.order.get(position)?;
        self.select_with(index, false, true)
    }

    fn go_to_history(&mut self, cursor: usize) -> Option<&str> {
        self.at.history_cursor = Some(cursor);
        let index = self.index_of(&self.at.history[cursor].0)?;
        self.select_with(index, false, false)
    }

    // Ordem de reprodução

    fn current_order_position(&self) -> Option<usize> {
        let current = self.at.current?;
        self.at.order.iter().position(|index| *index == current)
    }

    fn reset_order(&mut self, preferred: Option<usize>, anchor: bool) {
        let count = self.items.len();
        if count == 0 {
            self.at.order = Vec::new();
            self.at.order_position = 0;
            self.at.history = Vec::new();
            self.at.history_cursor = None;
            return;
        }
        let preferred = preferred.filter(|index| *index < count).or(self.at.current).unwrap_or(0);
        self.at.generation += 1;
        let mut order: Vec<usize> = (0..count).collect();
        if !self.shuffle {
            self.at.order = order;
            self.at.order_position = preferred;
            return;
        }
        if anchor {
            order.remove(preferred);
            self.shuffler.shuffle(&mut order);
            order.insert(0, preferred);
            self.at.order = order;
            self.at.order_position = 0;
            self.prune_history();
            // A faixa da vez abre a ordem nova: conta como ouvida nela.
            if let Some(cursor) = self.at.history_cursor
                && self.at.history[cursor].0 == self.items[preferred]
            {
                self.at.history[cursor].1 = Some(self.at.generation);
            }
            return;
        }
        self.shuffler.shuffle(&mut order);
        if count > 1 && order[0] == preferred {
            let other = self.shuffler.pick(count);
            order.swap(0, other);
        }
        self.at.order_position = order.iter().position(|index| *index == preferred).unwrap_or(0);
        self.at.order = order;
        self.prune_history();
    }

    fn sync_order(&mut self) {
        let count = self.items.len();
        let distinct: HashSet<usize> = self.at.order.iter().copied().collect();
        let broken = distinct.len() != self.at.order.len() || distinct.iter().any(|index| *index >= count);
        if count == 0 || self.at.order.is_empty() || broken {
            self.reset_order(self.at.current, true);
            return;
        }
        // Itens novos entram depois do que já estava sorteado, para nada
        // que já tocou voltar antes da hora.
        let mut missing: Vec<usize> = (0..count).filter(|index| !distinct.contains(index)).collect();
        if self.shuffle && !missing.is_empty() {
            self.shuffler.shuffle(&mut missing);
        }
        self.at.order.extend(missing);
        if let Some(position) = self.current_order_position() {
            self.at.order_position = position;
        }
        self.prune_history();
    }

    fn bring_next(&mut self, index: usize) {
        if !self.shuffle {
            return;
        }
        let Some(old) = self.at.order.iter().position(|i| *i == index) else {
            return;
        };
        if old == self.at.order_position {
            return;
        }
        self.at.order.remove(old);
        let position = if old < self.at.order_position { self.at.order_position } else { self.at.order_position + 1 };
        self.at.order.insert(position, index);
        self.at.order_position = position;
    }

    // Histórico do aleatório

    fn record_history(&mut self, index: usize) {
        let path = &self.items[index];
        if self.at.history_cursor.is_some_and(|cursor| self.at.history[cursor].0 == *path) {
            return;
        }
        self.at.history.truncate(self.at.history_cursor.map_or(0, |cursor| cursor + 1));
        self.at.history.push((path.clone(), Some(self.at.generation)));
        let extra = self.at.history.len().saturating_sub(SHUFFLE_HISTORY_LIMIT);
        self.at.history.drain(..extra);
        self.at.history_cursor = Some(self.at.history.len() - 1);
    }

    fn prune_history(&mut self) {
        let old_cursor = self.at.history_cursor;
        let mut cursor = None;
        let mut kept = Vec::with_capacity(self.at.history.len());
        for (position, entry) in std::mem::take(&mut self.at.history).into_iter().enumerate() {
            if self.index.contains_key(&entry.0) {
                kept.push(entry);
                if old_cursor.is_some_and(|old| position <= old) {
                    cursor = Some(kept.len() - 1);
                }
            }
        }
        self.at.history = kept;
        self.at.history_cursor = cursor;
    }

    /// Anterior a partir da primeira faixa ouvida, com repetir tudo ligado.
    fn step_before_history(&mut self) -> Option<&str> {
        let last = self.at.order.len().checked_sub(1)?;
        let heard_in_this_order =
            self.at.history.first().filter(|(_, generation)| *generation == Some(self.at.generation));
        let position = heard_in_this_order
            .and_then(|(path, _)| self.index_of(path))
            .and_then(|index| self.at.order.iter().position(|i| *i == index))
            .and_then(|position| position.checked_sub(1))
            .unwrap_or(last);
        self.at.order_position = position;
        self.select_with(self.at.order[position], false, false);
        let path = self.current_path()?.to_owned();
        let generation = Some(self.at.generation);
        match self.at.history.first_mut() {
            Some(first) if first.0 == path => first.1 = generation,
            _ => {
                self.at.history.insert(0, (path, generation));
                self.at.history.truncate(SHUFFLE_HISTORY_LIMIT);
            }
        }
        self.at.history_cursor = Some(0);
        self.current_path()
    }

    /// Tira do histórico a faixa que não tocou: Anterior nunca volta para ela.
    pub fn forget_failed(&mut self, path: &str, direction: Direction) -> bool {
        let Some(cursor) = self.at.history_cursor.filter(|_| self.shuffle) else {
            return false;
        };
        if self.at.history[cursor].0 != path {
            return false;
        }
        self.at.history.remove(cursor);
        self.at.history_cursor = match direction {
            _ if self.at.history.is_empty() => None,
            Direction::Previous => Some(cursor.min(self.at.history.len() - 1)),
            Direction::Next => cursor.checked_sub(1),
        };
        true
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot(self.at.clone())
    }

    /// Volta ao que era antes de uma troca que falhou.
    pub fn restore(&mut self, snapshot: Snapshot) {
        self.at = snapshot.0;
        self.at.current = self.at.current.filter(|index| *index < self.items.len());
        self.prune_history();
    }

    // Sessão

    pub fn from_value(value: &Value) -> Self {
        Self::from_value_with(value, Shuffler::Random)
    }

    #[doc(hidden)]
    pub fn from_value_with(value: &Value, shuffler: Shuffler) -> Self {
        let empty = Map::new();
        let data = value.as_object().unwrap_or(&empty);
        let texts = |key: &str| -> Vec<String> {
            let items = data.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            items.iter().filter(|item| truthy(item)).map(|item| string_or_empty(Some(item))).collect()
        };
        let flag = |key: &str| data.get(key).is_some_and(truthy);
        let items = texts("items");
        let title = string_or_empty(data.get("title"));
        let mut playlist = Self::new(if title.is_empty() { build_title(&items) } else { title });
        playlist.shuffler = shuffler;

        let labels = data.get("browser_item_labels").and_then(Value::as_array).cloned().unwrap_or_default();
        let labels = labels.iter().map(|label| Some(string_or_empty(Some(label)))).chain(std::iter::repeat(None));
        let count = items.len();
        playlist.replace_items(items, labels.take(count).collect());
        playlist.at.queue = texts("custom_queue").into_iter().filter(|p| playlist.index.contains_key(p)).collect();
        playlist.source_path = data.get("source_path").and_then(Value::as_str).map(str::to_owned);
        playlist.shuffle = flag("shuffle_enabled");
        playlist.standalone_tab = flag("standalone_tab");
        playlist.set_repeat_mode(data.get("repeat_mode").and_then(Value::as_str).unwrap_or(REPEAT_OFF));
        playlist.equalizer_custom = flag("equalizer_custom");
        playlist.equalizer_enabled = flag("equalizer_enabled");
        let preset = string_or_empty(data.get("equalizer_preset_id"));
        if !preset.is_empty() {
            playlist.equalizer_preset_id = preset;
        }
        playlist.at.gain_db = data.get("playback_gain_db").and_then(float).unwrap_or(0.0).clamp(-6.0, 0.0);
        playlist.autodj = AutoDjOverrides::from_value(data.get("autodj_settings"));
        playlist.carried = carried_fields(data);

        if count > 0 {
            let path = data.get("current_media_path").and_then(Value::as_str);
            let by_path = path.and_then(|path| playlist.items.iter().position(|item| item == path));
            let by_index = data.get("current_index").and_then(Value::as_i64).and_then(|i| usize::try_from(i).ok());
            playlist.at.current = by_path.or(by_index.filter(|index| *index < count)).or(Some(0));
        }
        playlist.at.last_position_ms = data.get("last_position_ms").and_then(int).unwrap_or(0).max(0);
        playlist.at.was_playing = flag("was_playing");
        playlist.reset_order(playlist.at.current, true);
        playlist
    }

    pub fn to_value(&self) -> Value {
        let data = json!({
            "title": self.title,
            "items": self.items,
            "custom_queue": self.at.queue,
            "browser_item_labels": self.labels,
            "current_index": self.at.current.map_or(-1, |index| index as i64),
            "current_media_path": self.current_path(),
            "last_position_ms": self.at.last_position_ms,
            "was_playing": self.at.was_playing,
            "source_path": self.source_path,
            "shuffle_enabled": self.shuffle,
            "repeat_mode": self.repeat_mode,
            "equalizer_custom": self.equalizer_custom,
            "equalizer_enabled": self.equalizer_enabled,
            "equalizer_preset_id": self.equalizer_preset_id,
            "playback_gain_db": self.at.gain_db,
            "autodj_settings": self.autodj.to_value(),
            "standalone_tab": self.standalone_tab,
        });
        match data {
            Value::Object(mut map) => {
                map.extend(self.carried.clone());
                Value::Object(in_order(map, &KEY_ORDER))
            }
            other => other,
        }
    }

    /// Ordem e histórico, para os testes compararem com o Python.
    #[doc(hidden)]
    pub fn debug_order(&self) -> Value {
        json!({
            "current": self.at.current.map_or(-1, |index| index as i64),
            "queue": self.at.queue,
            "order": self.at.order,
            "order_position": self.at.order_position,
            "history": self.at.history.iter().map(|(path, _)| path).collect::<Vec<_>>(),
            "cursor": self.at.history_cursor.map_or(-1, |cursor| cursor as i64),
        })
    }
}

fn carried_fields(data: &Map<String, Value>) -> Map<String, Value> {
    let texts = |key: &str, keep_empty: bool| -> Vec<String> {
        let items = data.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        items.iter().filter(|item| keep_empty || truthy(item)).map(|item| string_or_empty(Some(item))).collect()
    };
    let optional = |key: &str| data.get(key).filter(|v| truthy(v)).cloned().unwrap_or(Value::Null);
    let flag = |key: &str| data.get(key).is_some_and(truthy);
    let sort = string_or_empty(data.get("folder_sort_by"));
    let title = string_or_empty(data.get("autodj_source_title")).trim().to_owned();
    let source = texts("autodj_source_items", false);
    let remaining: Vec<String> =
        texts("autodj_remaining_items", false).into_iter().filter(|item| source.contains(item)).collect();
    let is_folder = data.get("tab_type").and_then(Value::as_str) == Some("folder");
    let fields = json!({
        "tab_type": if is_folder { "folder" } else { "playlist" },
        "folder_root_path": optional("folder_root_path"),
        "folder_current_path": optional("folder_current_path"),
        "folder_selected_path": optional("folder_selected_path"),
        "folder_sort_by": if FOLDER_SORTS.contains(&sort.as_str()) { sort } else { "name".into() },
        "folder_sort_descending": flag("folder_sort_descending"),
        "autodj_session": flag("autodj_session"),
        "autodj_source_title": (!title.is_empty()).then_some(title),
        "autodj_source_items": source,
        "autodj_source_labels": texts("autodj_source_labels", true),
        "autodj_remaining_items": remaining,
        "autodj_history": texts("autodj_history", false),
        "autodj_preparation_paused": flag("autodj_preparation_paused"),
    });
    match fields {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn is_youtube_watch(value: &str) -> bool {
    let value = value.trim().to_lowercase();
    if value.starts_with("watch?v=") {
        return true;
    }
    let Some(rest) = value.strip_prefix("https://").or_else(|| value.strip_prefix("http://")) else {
        return false;
    };
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = address.split_once('/').unwrap_or((address, ""));
    ["music.youtube.com", "www.youtube.com", "youtube.com", "m.youtube.com"].contains(&host.trim_end_matches('.'))
        && path.trim_end_matches('/') == "watch"
        && query.split(['&', '#']).any(|part| part.strip_prefix("v=").is_some_and(|id| !id.is_empty()))
}

/// O nome de uma playlist que a pessoa não nomeou.
pub fn build_title(items: &[String]) -> String {
    match items {
        [] => crate::tr!("Playlist {number}", number = 1),
        [item] if is_youtube_watch(item) => tr("Seleção do YouTube Music"),
        [item] => file_stem(basename(item.trim())).to_owned(),
        _ => {
            let folder = |item: &str| {
                let name = basename(item);
                item[..item.len() - name.len()].trim_end_matches(['/', '\\']).to_owned()
            };
            let first = folder(&items[0]);
            let name = basename(&first);
            if !name.is_empty() && items.iter().all(|item| folder(item) == first) {
                format!("{name} ({})", items.len())
            } else {
                crate::tr!("Seleção ({count})", count = items.len())
            }
        }
    }
}

#[cfg(test)]
mod autodj_tests {
    use super::AutoDjOverrides;

    #[test]
    fn the_saved_line_round_trips() {
        let line = "#KEYTUNE-AUTODJ:enabled=on;profile=party;beats=32;sounds=off;crossfade=8";
        assert_eq!(AutoDjOverrides::from_m3u(line).to_m3u().as_deref(), Some(line));
        assert_eq!(AutoDjOverrides::from_m3u("#KEYTUNE-AUTODJ:nada=1").to_m3u(), None);
    }
}
