"""Acesso às tabelas de podcasts: as assinaturas e os episódios conhecidos.

A assinatura é do feed, não de uma mídia: ela fica em `podcast_subscriptions`,
fora de `media`, e por isso sobrevive à limpeza do índice. O episódio, esse sim,
é uma mídia como as outras (histórico e posição de retomada moram na linha dele
em `media`); `podcast_episodes` guarda só o que o feed diz dele, em JSON, e some
junto com a mídia.
"""

import json
import time

from .models import media_path_key


DEFAULT_PODCAST_LIMIT = 1000

_EPISODE_QUERY = (
    "SELECT podcast_episodes.details AS details, media.resume_position_ms AS resume_position_ms, "
    "media.last_played_epoch AS last_played_epoch "
    "FROM podcast_episodes JOIN media ON media.id = podcast_episodes.media_id "
)


def _load(value):
    try:
        details = json.loads(value)
    except (TypeError, ValueError):
        return None
    return details if isinstance(details, dict) else None


def _dump(details):
    return json.dumps(details if isinstance(details, dict) else {}, ensure_ascii=False)


class PodcastTable:
    def __init__(self, database, record_store):
        self._database = database
        self._records = record_store

    # -- Assinaturas -------------------------------------------------------------

    def subscribe(self, feed_key, feed_url, title, details):
        """Assina (ou atualiza os dados de) um feed; a data da assinatura não muda."""
        normalized_key = str(feed_key or "").strip()
        if not normalized_key or not str(feed_url or "").strip():
            return False
        now = int(time.time())
        cursor = self._database.execute(
            """
            INSERT INTO podcast_subscriptions (feed_key, feed_url, title, details, subscribed_epoch, updated_epoch)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(feed_key) DO UPDATE SET
                feed_url = excluded.feed_url,
                title = excluded.title,
                details = excluded.details,
                updated_epoch = excluded.updated_epoch
            """,
            (normalized_key, str(feed_url).strip(), str(title or "").strip(), _dump(details), now, now),
        )
        return cursor is not None

    def update_subscription(self, feed_key, title, details):
        """Atualiza os dados de um feed já assinado; não assina nada novo."""
        cursor = self._database.execute(
            "UPDATE podcast_subscriptions SET title = ?, details = ?, updated_epoch = ? WHERE feed_key = ?",
            (str(title or "").strip(), _dump(details), int(time.time()), str(feed_key or "").strip()),
        )
        return cursor is not None

    def unsubscribe(self, feed_key):
        cursor = self._database.execute(
            "DELETE FROM podcast_subscriptions WHERE feed_key = ?",
            (str(feed_key or "").strip(),),
        )
        return cursor is not None

    def is_subscribed(self, feed_key):
        row = self._database.query_one(
            "SELECT 1 AS found FROM podcast_subscriptions WHERE feed_key = ?",
            (str(feed_key or "").strip(),),
        )
        return row is not None

    def subscription_keys(self):
        return {str(row["feed_key"]) for row in self._database.query("SELECT feed_key FROM podcast_subscriptions")}

    def subscriptions(self, limit=DEFAULT_PODCAST_LIMIT):
        rows = self._database.query(
            "SELECT details FROM podcast_subscriptions ORDER BY title COLLATE NOCASE LIMIT ?",
            (max(1, int(limit)),),
        )
        return [details for details in (_load(row["details"]) for row in rows) if details is not None]

    # -- Episódios ---------------------------------------------------------------

    def save_episode(self, media_path, label, feed_key, details):
        media_id = self._records.media_id_for_path(media_path)
        if media_id is None:
            media_id = self._records.register(media_path, label=label)
        if media_id is None:
            return False
        cursor = self._database.execute(
            """
            INSERT INTO podcast_episodes (media_id, feed_key, details, updated_epoch)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(media_id) DO UPDATE SET
                feed_key = excluded.feed_key,
                details = excluded.details,
                updated_epoch = excluded.updated_epoch
            """,
            (media_id, str(feed_key or "").strip(), _dump(details), int(time.time())),
        )
        return cursor is not None

    def episode(self, media_path):
        row = self._database.query_one(_EPISODE_QUERY + "WHERE media.path_key = ?", (media_path_key(media_path),))
        return _load(row["details"]) if row is not None else None

    def _episodes(self, where_and_order, limit):
        rows = self._database.query(_EPISODE_QUERY + where_and_order + " LIMIT ?", (max(1, int(limit)),))
        return [details for details in (_load(row["details"]) for row in rows) if details is not None]

    def in_progress(self, limit=DEFAULT_PODCAST_LIMIT):
        """Episódios com posição de retomada, do mais recente para o mais antigo."""
        return self._episodes(
            "WHERE media.resume_position_ms > 0 ORDER BY media.resume_updated_epoch DESC",
            limit,
        )

    def recently_played(self, limit=DEFAULT_PODCAST_LIMIT):
        return self._episodes(
            "WHERE media.last_played_epoch > 0 ORDER BY media.last_played_epoch DESC",
            limit,
        )
