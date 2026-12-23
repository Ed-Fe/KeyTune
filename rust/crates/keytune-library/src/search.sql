-- O índice de texto da busca e os gatilhos que o mantêm em dia.
CREATE VIRTUAL TABLE IF NOT EXISTS media_fts USING fts5(
    search_text,
    content='media',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS media_fts_insert AFTER INSERT ON media BEGIN
    INSERT INTO media_fts(rowid, search_text) VALUES (new.id, new.search_text);
END;

CREATE TRIGGER IF NOT EXISTS media_fts_delete AFTER DELETE ON media BEGIN
    INSERT INTO media_fts(media_fts, rowid, search_text)
    VALUES ('delete', old.id, old.search_text);
END;

CREATE TRIGGER IF NOT EXISTS media_fts_update AFTER UPDATE OF search_text ON media BEGIN
    INSERT INTO media_fts(media_fts, rowid, search_text)
    VALUES ('delete', old.id, old.search_text);
    INSERT INTO media_fts(rowid, search_text) VALUES (new.id, new.search_text);
END;
