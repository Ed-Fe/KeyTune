-- O mesmo esquema do programa em Python (smart_library/database.py).
CREATE TABLE IF NOT EXISTS media (
    id INTEGER PRIMARY KEY,
    path_key TEXT NOT NULL UNIQUE,
    media_path TEXT NOT NULL,
    folder_key TEXT NOT NULL DEFAULT '',
    folder_path TEXT NOT NULL DEFAULT '',
    label TEXT NOT NULL DEFAULT '',
    search_text TEXT NOT NULL DEFAULT '',
    is_remote INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    favorite INTEGER NOT NULL DEFAULT 0,
    rating INTEGER NOT NULL DEFAULT 0,
    play_count INTEGER NOT NULL DEFAULT 0,
    last_played_epoch INTEGER NOT NULL DEFAULT 0,
    resume_position_ms INTEGER NOT NULL DEFAULT 0,
    resume_updated_epoch INTEGER NOT NULL DEFAULT 0,
    indexed_epoch INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS media_folder_key ON media(folder_key);

CREATE INDEX IF NOT EXISTS media_search_text ON media(search_text);

CREATE INDEX IF NOT EXISTS media_favorite ON media(favorite);

CREATE INDEX IF NOT EXISTS media_last_played ON media(last_played_epoch);

CREATE TABLE IF NOT EXISTS history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
    played_epoch INTEGER NOT NULL DEFAULT 0,
    position_ms INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS history_played_epoch ON history(played_epoch);

CREATE INDEX IF NOT EXISTS history_media_id ON history(media_id);

CREATE TABLE IF NOT EXISTS metadata_cache (
    cache_key TEXT PRIMARY KEY,
    namespace TEXT NOT NULL DEFAULT '',
    media_key TEXT NOT NULL DEFAULT '',
    fingerprint TEXT NOT NULL DEFAULT '',
    payload TEXT NOT NULL DEFAULT '',
    updated_epoch INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS metadata_cache_namespace ON metadata_cache(namespace);

CREATE INDEX IF NOT EXISTS metadata_cache_updated ON metadata_cache(updated_epoch);

CREATE TABLE IF NOT EXISTS radio_stations (
    media_id INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,
    details TEXT NOT NULL DEFAULT '',
    updated_epoch INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS podcast_subscriptions (
    feed_key TEXT PRIMARY KEY,
    feed_url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    details TEXT NOT NULL DEFAULT '',
    subscribed_epoch INTEGER NOT NULL DEFAULT 0,
    updated_epoch INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS podcast_episodes (
    media_id INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,
    feed_key TEXT NOT NULL DEFAULT '',
    details TEXT NOT NULL DEFAULT '',
    updated_epoch INTEGER NOT NULL DEFAULT 0
);
