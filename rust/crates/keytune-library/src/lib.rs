//! O banco da biblioteca (`smart_library.db`), o mesmo do programa em Python.
//!
//! Guarda favoritos, avaliações, histórico, busca e posições de retomada. Todas
//! as chamadas podem esperar pelo disco: quem usa roda isto fora da tela.

use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use keytune_core::paths::{absolute, basename, file_key};
use keytune_core::text::normalize_search_text;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};

pub use rusqlite::Error;
pub type Result<T> = rusqlite::Result<T>;

pub const FILE_NAME: &str = "smart_library.db";
const SCHEMA_VERSION: i64 = 1;
const SEARCH_LIMIT: i64 = 500;
const RESUME_LIMIT: i64 = 100;
const COLUMNS: &str = "media_path, label, folder_path, duration_ms, favorite, rating, play_count, resume_position_ms, \
     id, is_remote, last_played_epoch, resume_updated_epoch";

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}

/// Se o caminho é um endereço e não um arquivo: qualquer coisa com `://`, como na versão em Python.
fn is_remote(path: &str) -> bool {
    path.contains("://")
}

/// A chave de uma mídia no banco. Vazia quando não há mídia.
pub fn path_key(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() {
        String::new()
    } else if is_remote(path) {
        path.to_lowercase()
    } else {
        file_key(path)
    }
}

fn folder_of(path: &str) -> String {
    if is_remote(path) {
        return String::new();
    }
    absolute(path).parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default()
}

fn default_label(path: &str) -> &str {
    let path = path.trim_end_matches(['\\', '/']);
    if is_remote(path) || basename(path).is_empty() { path } else { basename(path) }
}

/// Uma mídia conhecida pela biblioteca.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub path: String,
    pub label: String,
    pub folder: String,
    pub duration_ms: i64,
    pub favorite: bool,
    pub rating: i64,
    pub play_count: i64,
    pub resume_ms: i64,
    /// O número da mídia no banco (`media.id`), o mesmo que o programa em Python usa.
    pub id: i64,
    pub is_remote: bool,
    /// Quando foi ouvida por último, em segundos desde 1970; 0 se nunca.
    pub last_played_epoch: i64,
    /// Quando a posição de retomada foi gravada; 0 se não há.
    pub resume_updated_epoch: i64,
}

impl Media {
    fn from_row(row: &Row) -> Result<Self> {
        let path: String = row.get(0)?;
        let label: String = row.get(1)?;
        Ok(Self {
            label: if label.is_empty() { default_label(&path).to_owned() } else { label },
            path,
            folder: row.get(2)?,
            duration_ms: row.get(3)?,
            favorite: row.get(4)?,
            rating: row.get::<_, i64>(5)?.clamp(0, 5),
            play_count: row.get(6)?,
            resume_ms: row.get(7)?,
            id: row.get(8)?,
            is_remote: row.get(9)?,
            last_played_epoch: row.get(10)?,
            resume_updated_epoch: row.get(11)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Favorites,
    Rated,
    Played,
}

/// Uma playlist inteligente, com os mesmos campos do `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartRule {
    pub name: String,
    pub favorites_only: bool,
    pub minimum_rating: i64,
    pub folder_path: String,
    pub not_played_for_days: i64,
    pub minimum_play_count: i64,
    pub include_never_played: bool,
    pub exclude_remote: bool,
    pub sort_order: String,
    pub limit: i64,
}

impl Default for SmartRule {
    fn default() -> Self {
        Self {
            name: String::new(),
            favorites_only: false,
            minimum_rating: 0,
            folder_path: String::new(),
            not_played_for_days: 0,
            minimum_play_count: 0,
            include_never_played: true,
            exclude_remote: true,
            sort_order: "recently_played".into(),
            limit: 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Uma linha por mídia, a ouvida por último no topo.
    Recent,
    /// Uma linha por reprodução.
    All,
    MostPlayed,
}

/// Data e hora locais de uma reprodução.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Moment {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    /// 0 é segunda-feira.
    pub weekday: i64,
    pub time: String,
    /// Dias inteiros até hoje; negativo se o relógio voltou.
    pub days_ago: i64,
}

/// O texto que o SQLite monta para um [`Moment`], no fuso do computador.
const MOMENT: &str = "strftime('%Y|%m|%d|%w|%H:%M|', {0}, 'unixepoch', 'localtime') || \
    CAST(julianday('now', 'localtime', 'start of day') - julianday({0}, 'unixepoch', 'localtime', 'start of day') AS INTEGER)";

fn moment_sql(column: &str) -> String {
    MOMENT.replace("{0}", column)
}

impl Moment {
    fn parse(text: &str) -> Self {
        let parts: Vec<&str> = text.split('|').collect();
        let number = |index: usize| parts.get(index).and_then(|part| part.parse::<i64>().ok()).unwrap_or(0);
        Self {
            year: number(0),
            month: number(1),
            day: number(2),
            weekday: (number(3) + 6) % 7,
            time: parts.get(4).copied().unwrap_or_default().to_owned(),
            days_ago: number(5),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Played {
    /// O id da reprodução; nas listas por mídia, o da última.
    pub id: i64,
    pub path: String,
    pub label: String,
    /// `None` quando a data não foi gravada.
    pub when: Option<Moment>,
    pub play_count: i64,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub favorite: bool,
    pub rating: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Statistics {
    pub media: i64,
    pub folders: i64,
    pub favorites: i64,
    pub history: i64,
}

/// Se vale guardar onde a mídia parou: só as longas, e longe das pontas.
pub fn should_remember(position_ms: i64, duration_ms: i64, minimum_ms: i64, edge_ms: i64) -> bool {
    position_ms > 0
        && duration_ms > 0
        && duration_ms >= minimum_ms
        && position_ms >= edge_ms
        && position_ms <= duration_ms - edge_ms
}

fn terms(query: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for term in normalize_search_text(query).split_whitespace() {
        if !found.iter().any(|known| known == term) {
            found.push(term.to_owned());
        }
    }
    found
}

fn like(term: &str) -> String {
    format!("%{}%", term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// Todos os termos, cada um pelo começo da palavra. As aspas impedem que a
/// pontuação digitada vire operador do FTS5.
fn full_text_query(terms: &[String]) -> String {
    let clean = |term: &String| {
        let text: String = term.chars().filter(|c| !"\"*():^-,".contains(*c)).collect();
        (!text.trim().is_empty()).then(|| format!("\"{}\"*", text.trim()))
    };
    terms.iter().filter_map(clean).collect::<Vec<_>>().join(" AND ")
}

pub struct Library {
    db: Connection,
    full_text: bool,
}

impl Library {
    pub fn open(folder: &Path) -> Result<Self> {
        // Sem a pasta, quem falha é a abertura do banco, com o erro certo.
        let _ = std::fs::create_dir_all(folder);
        Self::prepare(Connection::open(folder.join(FILE_NAME))?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        let full_text = Self::prepare_full_text(&db).is_ok();
        Ok(Self { db, full_text })
    }

    fn prepare_full_text(db: &Connection) -> Result<()> {
        db.execute_batch(include_str!("search.sql"))?;
        // Linhas de antes do índice existir: os gatilhos nunca as viram.
        let missing: i64 =
            db.query_row("SELECT COUNT(*) FROM media WHERE id NOT IN (SELECT rowid FROM media_fts)", [], |row| {
                row.get(0)
            })?;
        if missing > 0 {
            db.execute("INSERT INTO media_fts(media_fts) VALUES ('rebuild')", [])?;
        }
        Ok(())
    }

    /// Registra mídias, sem mexer nos marcadores da pessoa. Devolve quantas.
    pub fn register<'a>(&mut self, entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<usize> {
        let transaction = self.db.transaction()?;
        let mut count = 0;
        for (path, label) in entries {
            count += usize::from(register_one(&transaction, path, label, 0)?);
        }
        transaction.commit()?;
        Ok(count)
    }

    /// Garante a linha da mídia, sem trocar o rótulo de uma já conhecida.
    fn ensure(&self, path: &str, label: &str) -> Result<()> {
        let known =
            self.db.query_row("SELECT 1 FROM media WHERE path_key = ?", [path_key(path)], |_| Ok(())).optional()?;
        if known.is_none() {
            register_one(&self.db, path, label, 0)?;
        }
        Ok(())
    }

    pub fn get(&self, path: &str) -> Result<Option<Media>> {
        let sql = format!("SELECT {COLUMNS} FROM media WHERE path_key = ?");
        self.db.query_row(&sql, [path_key(path)], Media::from_row).optional()
    }

    /// O favorito e as estrelas das mídias que têm algum dos dois.
    pub fn marks<'a>(&self, paths: impl IntoIterator<Item = &'a str>) -> Result<HashMap<String, (bool, i64)>> {
        let marked: HashMap<String, (bool, i64)> = self
            .db
            .prepare("SELECT path_key, favorite, rating FROM media WHERE favorite <> 0 OR rating > 0")?
            .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get::<_, i64>(2)?.clamp(0, 5)))))?
            .collect::<Result<_>>()?;
        if marked.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(paths.into_iter().filter_map(|path| Some((path.to_owned(), *marked.get(&path_key(path))?))).collect())
    }

    pub fn set_favorite(&self, path: &str, favorite: bool, label: &str) -> Result<()> {
        self.ensure(path, label)?;
        self.db.execute("UPDATE media SET favorite = ? WHERE path_key = ?", params![favorite, path_key(path)])?;
        Ok(())
    }

    /// Inverte o favorito e devolve como ficou.
    pub fn toggle_favorite(&self, path: &str, label: &str) -> Result<bool> {
        let favorite = !self.get(path)?.is_some_and(|media| media.favorite);
        self.set_favorite(path, favorite, label)?;
        Ok(favorite)
    }

    pub fn set_rating(&self, path: &str, rating: i64, label: &str) -> Result<()> {
        self.ensure(path, label)?;
        self.db
            .execute("UPDATE media SET rating = ? WHERE path_key = ?", params![rating.clamp(0, 5), path_key(path)])?;
        Ok(())
    }

    pub fn search(&self, query: &str, scope: Scope) -> Result<Vec<Media>> {
        let terms = terms(query);
        let filter = match scope {
            Scope::All => None,
            Scope::Favorites => Some("favorite = 1"),
            Scope::Rated => Some("rating > 0"),
            Scope::Played => Some("last_played_epoch > 0"),
        };
        // Sem texto e sem filtro, listar tudo seria só ruído.
        if terms.is_empty() && filter.is_none() {
            return Ok(Vec::new());
        }
        let order = match scope {
            Scope::Played => "last_played_epoch DESC, label COLLATE NOCASE",
            _ => "favorite DESC, rating DESC, last_played_epoch DESC, label COLLATE NOCASE",
        };
        let match_query = full_text_query(&terms);
        if self.full_text && !match_query.is_empty() {
            let by_text = "id IN (SELECT rowid FROM media_fts WHERE media_fts MATCH ?)";
            let conditions: Vec<&str> = std::iter::once(by_text).chain(filter).collect();
            let found = self.select(&conditions, &[match_query], order, SEARCH_LIMIT)?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        // O índice só acha começos de palavra; a varredura acha o meio também.
        let conditions: Vec<&str> = terms.iter().map(|_| "search_text LIKE ? ESCAPE '\\'").chain(filter).collect();
        let patterns: Vec<String> = terms.iter().map(|term| like(term)).collect();
        self.select(&conditions, &patterns, order, SEARCH_LIMIT)
    }

    fn select(&self, conditions: &[&str], values: &[String], order: &str, limit: i64) -> Result<Vec<Media>> {
        let sql =
            format!("SELECT {COLUMNS} FROM media WHERE {} ORDER BY {order} LIMIT {limit}", conditions.join(" AND "));
        self.db.prepare(&sql)?.query_map(params_from_iter(values), Media::from_row)?.collect()
    }

    pub fn favorites(&self) -> Result<Vec<Media>> {
        let order = "rating DESC, last_played_epoch DESC, label COLLATE NOCASE";
        self.select(&["favorite = 1"], &[], order, SEARCH_LIMIT)
    }

    /// As mídias que atendem a uma playlist inteligente, na ordem dela.
    pub fn smart(&self, rule: &SmartRule) -> Result<Vec<Media>> {
        let mut conditions = Vec::new();
        let mut values: Vec<String> = Vec::new();
        let mut add = |condition: String| conditions.push(condition);
        if rule.favorites_only {
            add("favorite = 1".into());
        }
        if rule.minimum_rating > 0 {
            add(format!("rating >= {}", rule.minimum_rating));
        }
        if rule.exclude_remote {
            add("is_remote = 0".into());
        }
        if rule.minimum_play_count > 0 {
            add(format!("play_count >= {}", rule.minimum_play_count));
        }
        let cutoff = now() - rule.not_played_for_days * 86_400;
        match (rule.not_played_for_days > 0, rule.include_never_played) {
            (true, true) => add(format!("last_played_epoch <= {cutoff}")),
            (true, false) => add(format!("last_played_epoch BETWEEN 1 AND {cutoff}")),
            (false, false) => add("last_played_epoch > 0".into()),
            (false, true) => {}
        }
        if !rule.folder_path.is_empty() {
            // A pasta e tudo abaixo dela.
            let key = path_key(&rule.folder_path);
            let inside = like(&format!("{}{}", key.trim_end_matches(MAIN_SEPARATOR), MAIN_SEPARATOR));
            add("(folder_key = ? OR folder_key LIKE ? ESCAPE '\\')".into());
            values.extend([key, inside.trim_start_matches('%').to_owned()]);
        }
        let order = match rule.sort_order.as_str() {
            "least_recently_played" => "last_played_epoch ASC, label COLLATE NOCASE",
            "most_played" => "play_count DESC, last_played_epoch DESC, label COLLATE NOCASE",
            "highest_rated" => "rating DESC, favorite DESC, label COLLATE NOCASE",
            "title" => "label COLLATE NOCASE",
            "random" => "RANDOM()",
            _ => "last_played_epoch DESC, label COLLATE NOCASE",
        };
        let conditions: Vec<&str> = std::iter::once("1").chain(conditions.iter().map(String::as_str)).collect();
        self.select(&conditions, &values, order, rule.limit.clamp(1, 5000))
    }

    // Histórico

    pub fn record_playback(
        &mut self,
        path: &str,
        label: &str,
        position_ms: i64,
        duration_ms: i64,
        limit: i64,
    ) -> Result<()> {
        let transaction = self.db.transaction()?;
        if !register_one(&transaction, path, label, duration_ms)? {
            return Ok(());
        }
        let source = if is_remote(path) { "remote" } else { "local" };
        transaction.execute(
            "INSERT INTO history (media_id, played_epoch, position_ms, duration_ms, source)
             SELECT id, ?2, ?3, ?4, ?5 FROM media WHERE path_key = ?1",
            params![path_key(path), now(), position_ms.max(0), duration_ms.max(0), source],
        )?;
        transaction.execute(
            "UPDATE media SET play_count = play_count + 1, last_played_epoch = ? WHERE path_key = ?",
            params![now(), path_key(path)],
        )?;
        transaction.execute(
            "DELETE FROM history WHERE id NOT IN
             (SELECT id FROM history ORDER BY played_epoch DESC, id DESC LIMIT ?)",
            [limit.max(1)],
        )?;
        transaction.commit()
    }

    /// O histórico num dos modos de ver. `limit` negativo traz tudo.
    pub fn history(&self, view: View, query: &str, limit: i64) -> Result<Vec<Played>> {
        let terms = terms(query);
        let filter = match terms.len() {
            0 => String::new(),
            count => format!("WHERE {}", vec!["media.search_text LIKE ? ESCAPE '\\'"; count].join(" AND ")),
        };
        let sql = if view == View::All {
            format!(
                "SELECT history.id, media_path, label, played_epoch, {}, 1, position_ms, history.duration_ms, favorite, rating
                 FROM history JOIN media ON media.id = history.media_id {filter}
                 ORDER BY played_epoch DESC, history.id DESC LIMIT {limit}",
                moment_sql("played_epoch"),
            )
        } else {
            let most_played = if view == View::MostPlayed { "COUNT(history.id) DESC," } else { "" };
            format!(
                "SELECT MAX(history.id), media_path, label, MAX(played_epoch), {}, COUNT(history.id),
                        resume_position_ms, media.duration_ms, favorite, rating
                 FROM history JOIN media ON media.id = history.media_id {filter} GROUP BY media.id
                 ORDER BY {most_played} MAX(played_epoch) DESC, MAX(history.id) DESC, label COLLATE NOCASE LIMIT {limit}",
                moment_sql("MAX(played_epoch)"),
            )
        };
        let read = |row: &Row| {
            let path: String = row.get(1)?;
            let label: String = row.get(2)?;
            let moment: Option<String> = row.get(4)?;
            Ok(Played {
                id: row.get(0)?,
                label: if label.is_empty() { default_label(&path).to_owned() } else { label },
                path,
                when: moment.filter(|_| row.get::<_, i64>(3).is_ok_and(|epoch| epoch > 0)).map(|m| Moment::parse(&m)),
                play_count: row.get(5)?,
                position_ms: row.get(6)?,
                duration_ms: row.get(7)?,
                favorite: row.get(8)?,
                rating: row.get::<_, i64>(9)?.clamp(0, 5),
            })
        };
        let patterns = terms.iter().map(|term| like(term));
        self.db.prepare(&sql)?.query_map(params_from_iter(patterns), read)?.collect()
    }

    /// Apaga uma reprodução.
    pub fn remove_history_entry(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM history WHERE id = ?", [id]).map(drop)
    }

    /// Apaga todas as reproduções de uma mídia.
    pub fn remove_history_of(&self, path: &str) -> Result<()> {
        self.db
            .execute(
                "DELETE FROM history WHERE media_id IN (SELECT id FROM media WHERE path_key = ?)",
                [path_key(path)],
            )
            .map(drop)
    }

    pub fn clear_history(&self) -> Result<()> {
        self.db.execute_batch(
            "BEGIN; DELETE FROM history; UPDATE media SET play_count = 0, last_played_epoch = 0; COMMIT;",
        )
    }

    // Retomada

    pub fn remember_position(&self, path: &str, label: &str, position_ms: i64, duration_ms: i64) -> Result<()> {
        self.ensure(path, label)?;
        self.db.execute(
            "UPDATE media SET resume_position_ms = ?1, resume_updated_epoch = ?2,
                duration_ms = CASE WHEN ?3 > 0 THEN ?3 ELSE duration_ms END
             WHERE path_key = ?4",
            params![position_ms.max(0), now(), duration_ms.max(0), path_key(path)],
        )?;
        Ok(())
    }

    pub fn forget_position(&self, path: &str) -> Result<()> {
        self.db
            .execute(
                "UPDATE media SET resume_position_ms = 0, resume_updated_epoch = 0 WHERE path_key = ?",
                [path_key(path)],
            )
            .map(drop)
    }

    /// As mídias longas paradas no meio, da mais recente para a mais antiga.
    pub fn unfinished(&self) -> Result<Vec<Media>> {
        let order = "resume_updated_epoch DESC, label COLLATE NOCASE";
        self.select(&["resume_position_ms > 0"], &[], order, RESUME_LIMIT)
    }

    pub fn clear_positions(&self) -> Result<()> {
        self.db.execute("UPDATE media SET resume_position_ms = 0, resume_updated_epoch = 0", []).map(drop)
    }

    // Rádios e podcasts: os dados vêm e vão como JSON, no formato do programa em Python

    /// Guarda os dados de uma rádio e registra a mídia dela.
    pub fn save_station(&self, path: &str, label: &str, details: &str) -> Result<()> {
        self.ensure(path, label)?;
        self.db.execute(
            "INSERT INTO radio_stations (media_id, details, updated_epoch)
             SELECT id, ?2, ?3 FROM media WHERE path_key = ?1
             ON CONFLICT(media_id) DO UPDATE SET details = excluded.details, updated_epoch = excluded.updated_epoch",
            params![path_key(path), details, now()],
        )?;
        Ok(())
    }

    fn texts(&self, sql: &str) -> Result<Vec<String>> {
        self.db.prepare(sql)?.query_map([], |row| row.get(0))?.collect()
    }

    pub fn favorite_stations(&self) -> Result<Vec<String>> {
        self.texts(
            "SELECT details FROM radio_stations JOIN media ON media.id = media_id
             WHERE favorite = 1 ORDER BY label COLLATE NOCASE LIMIT 500",
        )
    }

    pub fn recent_stations(&self) -> Result<Vec<String>> {
        self.texts(
            "SELECT details FROM radio_stations JOIN media ON media.id = media_id
             WHERE last_played_epoch > 0 ORDER BY last_played_epoch DESC LIMIT 500",
        )
    }

    pub fn subscribe(&self, feed_key: &str, feed_url: &str, title: &str, details: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO podcast_subscriptions (feed_key, feed_url, title, details, subscribed_epoch, updated_epoch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(feed_key) DO UPDATE SET feed_url = excluded.feed_url, title = excluded.title,
                details = excluded.details, updated_epoch = excluded.updated_epoch",
            params![feed_key, feed_url, title, details, now()],
        )?;
        Ok(())
    }

    pub fn unsubscribe(&self, feed_key: &str) -> Result<()> {
        self.db.execute("DELETE FROM podcast_subscriptions WHERE feed_key = ?", [feed_key]).map(drop)
    }

    pub fn subscriptions(&self) -> Result<Vec<String>> {
        self.texts("SELECT details FROM podcast_subscriptions ORDER BY title COLLATE NOCASE LIMIT 500")
    }

    pub fn save_episode(&self, path: &str, label: &str, feed_key: &str, details: &str) -> Result<()> {
        self.ensure(path, label)?;
        self.db.execute(
            "INSERT INTO podcast_episodes (media_id, feed_key, details, updated_epoch)
             SELECT id, ?2, ?3, ?4 FROM media WHERE path_key = ?1
             ON CONFLICT(media_id) DO UPDATE SET feed_key = excluded.feed_key, details = excluded.details,
                updated_epoch = excluded.updated_epoch",
            params![path_key(path), feed_key, details, now()],
        )?;
        Ok(())
    }

    /// Os episódios parados no meio, com a posição de cada um.
    pub fn unfinished_episodes(&self) -> Result<Vec<(String, i64)>> {
        self.db
            .prepare(
                "SELECT details, resume_position_ms FROM podcast_episodes JOIN media ON media.id = media_id
                 WHERE resume_position_ms > 0 ORDER BY resume_updated_epoch DESC LIMIT 500",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    pub fn recent_episodes(&self) -> Result<Vec<String>> {
        self.texts(
            "SELECT details FROM podcast_episodes JOIN media ON media.id = media_id
             WHERE last_played_epoch > 0 ORDER BY last_played_epoch DESC LIMIT 500",
        )
    }

    // Manutenção

    pub fn statistics(&self) -> Result<Statistics> {
        self.db.query_row(
            "SELECT (SELECT COUNT(*) FROM media),
                    (SELECT COUNT(DISTINCT folder_key) FROM media WHERE folder_key <> ''),
                    (SELECT COUNT(*) FROM media WHERE favorite = 1),
                    (SELECT COUNT(*) FROM history)",
            [],
            |row| {
                Ok(Statistics {
                    media: row.get(0)?,
                    folders: row.get(1)?,
                    favorites: row.get(2)?,
                    history: row.get(3)?,
                })
            },
        )
    }

    /// Tira as mídias locais que não existem mais. Devolve quantas saíram.
    ///
    /// Um disco desconectado não conta como arquivo apagado: só sai o que
    /// sumiu de uma pasta que ainda existe.
    pub fn forget_missing(&mut self) -> Result<usize> {
        let local: Vec<(i64, String)> = self
            .db
            .prepare("SELECT id, media_path FROM media WHERE is_remote = 0")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_>>()?;
        let gone = |path: &str| {
            let path = Path::new(path);
            !path.exists() && path.ancestors().last().is_none_or(|root| root.as_os_str().is_empty() || root.exists())
        };
        let transaction = self.db.transaction()?;
        let mut count = 0;
        // Um endereço gravado como arquivo por uma versão anterior não é um arquivo que sumiu.
        for (id, _) in local.iter().filter(|(_, path)| !is_remote(path) && gone(path)) {
            count += transaction.execute("DELETE FROM media WHERE id = ?", [id])?;
        }
        transaction.commit()?;
        Ok(count)
    }

    pub fn clear(&self) -> Result<()> {
        self.db.execute("DELETE FROM media", []).map(drop)
    }
}

/// `false` quando não há mídia no caminho.
fn register_one(db: &Connection, path: &str, label: &str, duration_ms: i64) -> Result<bool> {
    let path = path.trim();
    let key = path_key(path);
    if key.is_empty() {
        return Ok(false);
    }
    let label = Some(label.trim()).filter(|label| !label.is_empty()).unwrap_or_else(|| default_label(path));
    let folder = folder_of(path);
    let parts = [label, default_label(path), folder.as_str()];
    let search = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    db.prepare_cached(
        "INSERT INTO media (path_key, media_path, folder_key, folder_path, label, search_text, is_remote, duration_ms,
                            indexed_epoch)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(path_key) DO UPDATE SET
            media_path = excluded.media_path, folder_key = excluded.folder_key, folder_path = excluded.folder_path,
            label = excluded.label, search_text = excluded.search_text, is_remote = excluded.is_remote,
            duration_ms = CASE WHEN excluded.duration_ms > 0 THEN excluded.duration_ms ELSE media.duration_ms END,
            indexed_epoch = excluded.indexed_epoch",
    )?
    .execute(params![
        key,
        path,
        path_key(&folder),
        folder,
        label,
        normalize_search_text(&search),
        is_remote(path),
        duration_ms.max(0),
        now()
    ])?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        Library::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn any_address_is_a_remote_media_like_in_python() {
        // `media_path_key` do Python: o que tem "://" só perde os espaços e a caixa.
        assert_eq!(path_key("  ICY://Host/Stream "), "icy://host/stream");
        assert_eq!(path_key("YTDL://Video/ABC"), "ytdl://video/abc");
        assert_eq!(path_key("HTTPS://Exemplo.com/A.mp3"), "https://exemplo.com/a.mp3");
        assert_eq!(path_key(""), "");
        assert_eq!(folder_of("icy://host/stream"), "");
        assert!(!is_remote("musica/a.mp3"));
    }

    #[test]
    fn searches_ignoring_accents_and_finds_the_middle_of_words() {
        let mut library = library();
        assert!(library.full_text);
        library
            .register([("/músicas/Canção.mp3", ""), ("/outras/estrada_100%.mp3", ""), ("https://x/y", "Rádio")])
            .unwrap();
        let labels = |query, scope| -> Vec<String> {
            library.search(query, scope).unwrap().into_iter().map(|media| media.label).collect()
        };
        assert_eq!(labels("CANCAO", Scope::All), ["Canção.mp3"]);
        assert_eq!(labels("musicas can", Scope::All), ["Canção.mp3"]);
        assert_eq!(labels("ncao", Scope::All), ["Canção.mp3"]);
        assert_eq!(labels("100%", Scope::All), ["estrada_100%.mp3"]);
        assert_eq!(labels("%", Scope::All), ["estrada_100%.mp3"]);
        assert!(labels("\"*(", Scope::All).is_empty());
        assert!(labels("", Scope::All).is_empty());
        library.set_favorite("/músicas/./Canção.mp3", true, "").unwrap();
        assert_eq!(labels("", Scope::Favorites), ["Canção.mp3"]);
        assert!(labels("radio", Scope::Favorites).is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn smart_rules_filter_and_sort() {
        let mut library = library();
        library
            .register([("/rock/a.mp3", "A"), ("/rock/100%/b.mp3", "B"), ("/rocks/c.mp3", "C"), ("https://x/y", "D")])
            .unwrap();
        library.set_rating("/rock/a.mp3", 5, "").unwrap();
        library.set_favorite("/rocks/c.mp3", true, "").unwrap();
        library.record_playback("/rock/100%/b.mp3", "B", 0, 0, 10).unwrap();
        let labels = |rule: SmartRule| -> Vec<String> {
            library.smart(&rule).unwrap().into_iter().map(|media| media.label).collect()
        };
        let base = || SmartRule { sort_order: "title".into(), ..SmartRule::default() };
        assert_eq!(labels(base()), ["A", "B", "C"]);
        assert_eq!(labels(SmartRule { exclude_remote: false, limit: 9, ..base() }).len(), 4);
        assert_eq!(labels(SmartRule { folder_path: "/rock".into(), ..base() }), ["A", "B"]);
        assert_eq!(labels(SmartRule { folder_path: "/rock/100%".into(), ..base() }), ["B"]);
        assert_eq!(labels(SmartRule { minimum_rating: 4, ..base() }), ["A"]);
        assert_eq!(labels(SmartRule { favorites_only: true, ..base() }), ["C"]);
        assert_eq!(labels(SmartRule { include_never_played: false, ..base() }), ["B"]);
        assert_eq!(labels(SmartRule { not_played_for_days: 1, ..base() }), ["A", "C"]);
        assert!(labels(SmartRule { not_played_for_days: 1, include_never_played: false, ..base() }).is_empty());
        assert_eq!(labels(SmartRule { sort_order: "most_played".into(), limit: 1, ..base() }), ["B"]);
    }

    #[test]
    fn registering_again_keeps_the_marks() {
        let mut library = library();
        assert!(library.toggle_favorite("/a.mp3", "Faixa A").unwrap());
        library.set_rating("/a.mp3", 9, "ignorado").unwrap();
        library.remember_position("/a.mp3", "", 90_000, 600_000).unwrap();
        library.register([("/a.mp3", "Novo nome")]).unwrap();
        let media = library.get("/a.mp3").unwrap().unwrap();
        assert_eq!((media.label.as_str(), media.favorite, media.rating), ("Novo nome", true, 5));
        assert_eq!((media.resume_ms, media.duration_ms), (90_000, 600_000));
        assert_eq!(library.marks(["/a.mp3", "/b.mp3"]).unwrap(), HashMap::from([("/a.mp3".to_owned(), (true, 5))]));
        assert_eq!(library.unfinished().unwrap().len(), 1);
        assert!(!library.toggle_favorite("/a.mp3", "").unwrap());
    }

    #[test]
    fn history_groups_and_trims() {
        let mut library = library();
        for path in ["/a.mp3", "/b.mp3", "/a.mp3", "/c.mp3"] {
            library.record_playback(path, "", 1000, 200_000, 3).unwrap();
        }
        let labels = |view| -> Vec<(String, i64)> {
            library.history(view, "", 100).unwrap().into_iter().map(|entry| (entry.label, entry.play_count)).collect()
        };
        let name = |label: &str, count| (label.to_owned(), count);
        assert_eq!(labels(View::All), [name("c.mp3", 1), name("a.mp3", 1), name("b.mp3", 1)]);
        assert_eq!(labels(View::Recent), [name("c.mp3", 1), name("a.mp3", 1), name("b.mp3", 1)]);
        let newest = &library.history(View::All, "c", -1).unwrap()[0];
        assert_eq!(newest.when.as_ref().unwrap().days_ago, 0);
        library.remove_history_of("/c.mp3").unwrap();
        assert_eq!(labels(View::MostPlayed).len(), 2);
        library.clear_history().unwrap();
        assert_eq!(library.statistics().unwrap(), Statistics { media: 3, folders: 1, favorites: 0, history: 0 });
    }

    #[test]
    fn stations_and_podcasts_follow_their_media() {
        let mut library = library();
        library.save_station("http://r#keytune-radio=1", "Rádio", "{\"name\":\"Rádio\"}").unwrap();
        assert!(library.favorite_stations().unwrap().is_empty());
        library.set_favorite("http://r#keytune-radio=1", true, "").unwrap();
        assert_eq!(library.favorite_stations().unwrap(), ["{\"name\":\"Rádio\"}"]);
        library.subscribe("x.com/f", "https://x.com/f", "Pod", "{}").unwrap();
        library.subscribe("x.com/f", "https://x.com/f", "Pod", "{\"a\":1}").unwrap();
        assert_eq!(library.subscriptions().unwrap(), ["{\"a\":1}"]);
        library.save_episode("https://x/e#keytune-podcast=k", "Ep", "x.com/f", "{\"e\":1}").unwrap();
        library.remember_position("https://x/e#keytune-podcast=k", "", 60_000, 600_000).unwrap();
        assert_eq!(library.unfinished_episodes().unwrap(), [("{\"e\":1}".to_owned(), 60_000)]);
        library.record_playback("http://r#keytune-radio=1", "Rádio", 1, 0, 10).unwrap();
        assert_eq!(library.recent_stations().unwrap().len(), 1);
        library.unsubscribe("x.com/f").unwrap();
        library.clear().unwrap();
        assert!(library.subscriptions().unwrap().is_empty() && library.unfinished_episodes().unwrap().is_empty());
    }

    #[test]
    fn resumes_only_long_media_away_from_the_edges() {
        let check = |position, duration| should_remember(position, duration, 300_000, 30_000);
        assert!(check(60_000, 600_000));
        assert!(!check(60_000, 200_000) && !check(10_000, 600_000) && !check(590_000, 600_000));
    }

    #[test]
    fn search_results_carry_the_id_and_the_dates_that_python_stores() {
        let mut library = library();
        library.register([("https://x/y", "Rádio"), ("/a/b.mp3", "B")]).unwrap();
        library.record_playback("/a/b.mp3", "B", 0, 0, 10).unwrap();
        library.remember_position("/a/b.mp3", "", 60_000, 600_000).unwrap();
        let found = library.search("b", Scope::All).unwrap();
        let (media, remote) = (&found[0], library.search("radio", Scope::All).unwrap().remove(0));
        assert!(media.id > 0 && remote.id > 0 && media.id != remote.id);
        assert!(media.last_played_epoch > 0 && media.resume_updated_epoch > 0);
        assert_eq!((media.is_remote, remote.is_remote), (false, true));
        assert_eq!((remote.last_played_epoch, remote.resume_updated_epoch), (0, 0));
        let id: i64 = library.db.query_row("SELECT id FROM media WHERE label = 'B'", [], |row| row.get(0)).unwrap();
        assert_eq!(media.id, id);
    }

    /// As colunas de `media` em `smart_library/database.py`: o mesmo arquivo abre nos dois programas.
    #[test]
    fn the_media_table_has_the_columns_of_the_python_schema() {
        let library = library();
        let columns: Vec<String> = library
            .db
            .prepare("SELECT name FROM pragma_table_info('media')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_>>()
            .unwrap();
        let python = [
            "id",
            "path_key",
            "media_path",
            "folder_key",
            "folder_path",
            "label",
            "search_text",
            "is_remote",
            "duration_ms",
            "favorite",
            "rating",
            "play_count",
            "last_played_epoch",
            "resume_position_ms",
            "resume_updated_epoch",
            "indexed_epoch",
        ];
        assert_eq!(columns, python);
    }

    #[test]
    fn only_really_missing_files_are_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let kept = folder.path().join("fica.mp3");
        std::fs::write(&kept, "").unwrap();
        let mut library = library();
        let gone = folder.path().join("some.mp3");
        library.register([(kept.to_str().unwrap(), ""), (gone.to_str().unwrap(), ""), ("https://x/y", "")]).unwrap();
        library.save_station("rtmp://servidor/radio", "Rádio", "{}").unwrap();
        library.db.execute("UPDATE media SET is_remote = 0 WHERE label = 'Rádio'", []).unwrap();
        assert_eq!(library.forget_missing().unwrap(), 1);
        assert_eq!(library.statistics().unwrap().media, 3);
    }
}
