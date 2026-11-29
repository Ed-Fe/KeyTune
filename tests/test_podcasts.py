"""Podcasts: diretório da Apple, feeds com o feedparser, OPML e a biblioteca.

Nada aqui vai à internet: o diretório e os feeds recebem funções falsas e o
feed de exemplo fica em ``tests/fixtures/podcast_feed.xml``.
"""

import json
import sys
import tempfile
import unittest
import urllib.parse
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.download.plan import download_source_url
from player.library.media_scan import is_audio_playback_media
from player.podcasts.directory import (
    PodcastDirectoryClient,
    PodcastDirectoryError,
    episode_from_directory,
    show_from_directory,
)
from player.podcasts.feeds import PodcastFeedError, PodcastFeedReader, html_to_text, parse_duration, parse_feed
from player.podcasts.folders import (
    FOLDER_IN_PROGRESS,
    FOLDER_NEW_EPISODES,
    FOLDER_SHOW,
    FOLDER_SUBSCRIPTIONS,
    FOLDER_TOP,
    FOLDER_COUNTRIES,
    home_folder_items,
    open_podcast_folder,
)
from player.podcasts.media import (
    build_podcast_media_path,
    feed_key,
    is_podcast_audio,
    is_podcast_media,
    normalize_feed_url,
    podcast_enclosure_url,
)
from player.podcasts.models import PodcastEpisode, PodcastShow, format_date, format_duration
from player.podcasts.opml import OpmlError, build_opml, parse_opml
from player.podcasts.service import PodcastService
from player.podcasts.store import PodcastLibraryStore
from player.smart_library import SmartLibraryService

FIXTURE_PATH = Path(__file__).resolve().parent / "fixtures" / "podcast_feed.xml"
FEED_URL = "https://exemplo.com.br/feed.xml"

DIRECTORY_SHOW = {
    "wrapperType": "track",
    "kind": "podcast",
    "collectionId": 123,
    "collectionName": "Podcast de Teste",
    "artistName": "Equipe Teste",
    "feedUrl": FEED_URL,
    "primaryGenreName": "Tecnologia",
    "trackCount": 42,
    "artworkUrl600": "https://exemplo.com.br/capa600.jpg",
}

DIRECTORY_EPISODE = {
    "wrapperType": "podcastEpisode",
    "trackName": "Episódio da busca",
    "collectionName": "Podcast de Teste",
    "feedUrl": FEED_URL,
    "episodeUrl": "https://cdn.exemplo.com.br/busca.mp3",
    "episodeContentType": "audio",
    "episodeFileExtension": "mp3",
    "trackTimeMillis": 1800000,
    "releaseDate": "2025-01-20T08:00:00Z",
    "episodeGuid": "busca-1",
}


def _fixture_bytes():
    return FIXTURE_PATH.read_bytes()


class PodcastMediaTests(unittest.TestCase):
    def test_feed_schemes_become_https(self):
        self.assertEqual(normalize_feed_url("feed://exemplo.com.br/rss"), "https://exemplo.com.br/rss")
        self.assertEqual(normalize_feed_url("itpc://exemplo.com.br/rss"), "https://exemplo.com.br/rss")
        self.assertEqual(normalize_feed_url("pcast://exemplo.com.br/rss"), "https://exemplo.com.br/rss")
        self.assertEqual(normalize_feed_url("http://exemplo.com.br/rss"), "http://exemplo.com.br/rss")
        self.assertEqual(normalize_feed_url("café com leite"), "")
        self.assertEqual(normalize_feed_url("exemplo.com.br/rss"), "")

    def test_feed_key_ignores_scheme_case_and_trailing_slash(self):
        self.assertEqual(feed_key("https://Exemplo.com.br/RSS/"), feed_key("http://exemplo.com.br/rss"))

    def test_episode_path_carries_a_marker_and_keeps_the_file_address(self):
        media_path = build_podcast_media_path("https://cdn.exemplo.com.br/ep1.mp3", FEED_URL)
        self.assertTrue(is_podcast_media(media_path))
        self.assertEqual(podcast_enclosure_url(media_path), "https://cdn.exemplo.com.br/ep1.mp3")
        self.assertFalse(is_podcast_media("https://cdn.exemplo.com.br/ep1.mp3"))
        self.assertFalse(is_podcast_media(r"C:\Musicas\ep1.mp3"))
        # O mesmo arquivo vindo do mesmo feed dá sempre o mesmo caminho: a posição de retomada vale de novo.
        self.assertEqual(media_path, build_podcast_media_path("https://cdn.exemplo.com.br/ep1.mp3", FEED_URL + "/"))

    def test_video_episodes_are_told_apart_from_audio(self):
        audio_path = build_podcast_media_path("https://cdn.exemplo.com.br/ep1.mp3", FEED_URL)
        video_path = build_podcast_media_path("https://cdn.exemplo.com.br/ep2.mp4", FEED_URL)
        self.assertTrue(is_podcast_audio(audio_path))
        self.assertFalse(is_podcast_audio(video_path))
        self.assertFalse(is_podcast_audio(audio_path, "video/mp4"))
        self.assertTrue(is_audio_playback_media(audio_path))
        self.assertFalse(is_audio_playback_media(video_path))

    def test_download_uses_the_file_address(self):
        media_path = build_podcast_media_path("https://cdn.exemplo.com.br/ep1.mp3", FEED_URL)
        self.assertEqual(download_source_url(media_path), "https://cdn.exemplo.com.br/ep1.mp3")


class PodcastFeedTests(unittest.TestCase):
    def test_reads_show_and_episodes_newest_first(self):
        feed = parse_feed(_fixture_bytes(), FEED_URL)
        self.assertEqual(feed.show.title, "Podcast de Teste")
        self.assertEqual(feed.show.author, "Equipe Teste")
        self.assertEqual(feed.show.feed_url, FEED_URL)
        self.assertEqual(feed.show.website, "https://exemplo.com.br/podcast")
        self.assertEqual(feed.show.description, "Um podcast acessível sobre tecnologia.")
        # O item sem arquivo e o arquivo repetido ficam de fora.
        self.assertEqual([episode.guid for episode in feed.episodes], ["ep-2", "ep-1"])
        self.assertEqual(feed.show.episode_count, 2)

    def test_episode_details(self):
        episodes = {episode.guid: episode for episode in parse_feed(_fixture_bytes(), FEED_URL).episodes}
        first = episodes["ep-1"]
        self.assertEqual(first.enclosure_url, "https://cdn.exemplo.com.br/ep1.mp3")
        self.assertEqual(first.podcast_title, "Podcast de Teste")
        self.assertEqual(first.duration_ms, (45 * 60 + 30) * 1000)
        self.assertEqual(first.size_bytes, 1234567)
        self.assertEqual(first.description, "Primeiro parágrafo.\n\nSegundo & último.")
        self.assertEqual(format_date(first.published_epoch), "06/01/2025")
        self.assertTrue(first.is_audio)
        self.assertEqual(episodes["ep-2"].duration_ms, 3725 * 1000)
        self.assertFalse(episodes["ep-2"].is_audio)

    def test_not_a_feed_is_an_error(self):
        with self.assertRaises(PodcastFeedError):
            parse_feed(b"<html><body>Not a feed</body></html>", FEED_URL)

    def test_reader_fetches_the_normalized_address(self):
        requested = []

        def fetch_bytes(url):
            requested.append(url)
            return _fixture_bytes()

        feed = PodcastFeedReader(fetch_bytes=fetch_bytes).read("feed://exemplo.com.br/feed.xml")
        self.assertEqual(requested, ["https://exemplo.com.br/feed.xml"])
        self.assertEqual(len(feed.episodes), 2)

    def test_body_that_looks_like_a_path_is_not_opened(self):
        # O conteúdo do feed nunca é tratado como caminho de arquivo.
        fixture = str(FIXTURE_PATH).encode("utf-8")
        reader = PodcastFeedReader(fetch_bytes=lambda _url: fixture)
        with self.assertRaises(PodcastFeedError):
            reader.read("https://exemplo.com.br/feed")

    def test_reader_wraps_network_errors(self):
        def fetch_bytes(_url):
            raise OSError("sem rede")

        with self.assertRaises(PodcastFeedError):
            PodcastFeedReader(fetch_bytes=fetch_bytes).read(FEED_URL)

    def test_html_to_text_keeps_paragraphs(self):
        self.assertEqual(html_to_text("<p>Um</p><p>Dois <b>três</b></p>"), "Um\n\nDois três")
        self.assertEqual(html_to_text("texto &amp; simples"), "texto & simples")
        self.assertEqual(html_to_text(""), "")

    def test_parse_duration_formats(self):
        self.assertEqual(parse_duration("1:02:03"), 3723000)
        self.assertEqual(parse_duration("02:03"), 123000)
        self.assertEqual(parse_duration("90"), 90000)
        self.assertEqual(parse_duration("abc"), 0)
        self.assertEqual(parse_duration(""), 0)


class PodcastDirectoryTests(unittest.TestCase):
    def test_show_and_episode_from_directory(self):
        show = show_from_directory(DIRECTORY_SHOW)
        self.assertEqual(show.title, "Podcast de Teste")
        self.assertEqual(show.genre, "Tecnologia")
        self.assertEqual(show.episode_count, 42)
        self.assertEqual(show.collection_id, "123")
        self.assertIsNone(show_from_directory({"collectionName": "Sem feed"}))

        episode = episode_from_directory(DIRECTORY_EPISODE)
        self.assertEqual(episode.title, "Episódio da busca")
        self.assertEqual(episode.duration_ms, 1800000)
        self.assertEqual(format_date(episode.published_epoch), "20/01/2025")
        self.assertTrue(episode.is_audio)
        self.assertIsNone(episode_from_directory({"trackName": "Sem arquivo"}))

    def test_search_asks_for_podcasts_in_the_country(self):
        requested = []

        def fetch_json(url):
            requested.append(url)
            return {"resultCount": 1, "results": [DIRECTORY_SHOW]}

        results = PodcastDirectoryClient(fetch_json=fetch_json).search_shows("tecnologia", country_code="br", limit=10)
        self.assertEqual(len(results), 1)
        query = urllib.parse.parse_qs(urllib.parse.urlsplit(requested[0]).query)
        self.assertEqual(query["term"], ["tecnologia"])
        self.assertEqual(query["media"], ["podcast"])
        self.assertEqual(query["entity"], ["podcast"])
        self.assertEqual(query["country"], ["BR"])
        self.assertEqual(query["limit"], ["10"])

    def test_invalid_country_falls_back(self):
        requested = []
        client = PodcastDirectoryClient(fetch_json=lambda url: requested.append(url) or {"results": []})
        client.search_episodes("x", country_code="mundo")
        query = urllib.parse.parse_qs(urllib.parse.urlsplit(requested[0]).query)
        self.assertEqual(query["country"], ["US"])
        self.assertEqual(query["entity"], ["podcastEpisode"])

    def test_top_chart_ids(self):
        payload = {"feed": {"results": [{"id": "1"}, {"id": "2"}, {"id": "1"}, {"id": "x"}]}}
        client = PodcastDirectoryClient(fetch_json=lambda _url: payload)
        self.assertEqual(client.top_show_ids(country_code="BR"), ["1", "2"])

    def test_network_errors_become_directory_errors(self):
        def fetch_json(_url):
            raise OSError("sem rede")

        with self.assertRaises(PodcastDirectoryError):
            PodcastDirectoryClient(fetch_json=fetch_json).search_shows("x")


class PodcastOpmlTests(unittest.TestCase):
    def test_round_trip(self):
        shows = [
            PodcastShow(title="Podcast A & B", feed_url="https://a.exemplo/feed", website="https://a.exemplo"),
            PodcastShow(title="Podcast C", feed_url="https://c.exemplo/rss"),
        ]
        content = build_opml(shows)
        self.assertTrue(content.startswith('<?xml version="1.0" encoding="UTF-8"?>'))
        parsed = parse_opml(content)
        self.assertEqual([show.feed_url for show in parsed], [show.feed_url for show in shows])
        self.assertEqual(parsed[0].title, "Podcast A & B")

    def test_nested_outlines_and_duplicates(self):
        content = b"""<?xml version="1.0"?>
<opml version="1.0"><body>
  <outline text="Pasta">
    <outline type="rss" text="Um" xmlUrl="https://um.exemplo/feed"/>
    <outline type="rss" text="Um de novo" xmlUrl="http://um.exemplo/feed/"/>
  </outline>
  <outline type="rss" title="Dois" xmlUrl="feed://dois.exemplo/rss"/>
</body></opml>"""
        shows = parse_opml(content)
        self.assertEqual([show.title for show in shows], ["Um", "Dois"])
        self.assertEqual(shows[1].feed_url, "https://dois.exemplo/rss")

    def test_rejects_entities_and_other_documents(self):
        with self.assertRaises(OpmlError):
            parse_opml(b'<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "b">]><opml><body/></opml>')
        utf16 = '<?xml version="1.0" encoding="UTF-16"?><!DOCTYPE x [<!ENTITY a "b">]><opml><body/></opml>'
        with self.assertRaises(OpmlError):
            parse_opml(utf16.encode("utf-16"))
        with self.assertRaises(OpmlError):
            parse_opml(b"<rss><channel/></rss>")
        with self.assertRaises(OpmlError):
            parse_opml(b"isto nao e xml")


class _FakeDirectory:
    def __init__(self, shows=(), episodes=()):
        self.shows = list(shows)
        self.episodes = list(episodes)
        self.calls = []

    def search_shows(self, term, *, country_code="", limit=50):
        self.calls.append(("shows", term, country_code, limit))
        return self.shows[:limit]

    def search_episodes(self, term, *, country_code="", limit=50):
        self.calls.append(("episodes", term, country_code, limit))
        return self.episodes[:limit]

    def top_show_ids(self, *, country_code=""):
        return ["123"]

    def lookup(self, identifiers, *, country_code=""):
        return [DIRECTORY_SHOW] if "123" in identifiers else []


class _FakeFeedReader:
    def __init__(self, fail_urls=()):
        self.reads = []
        self.fail_urls = set(fail_urls)

    def read(self, url):
        self.reads.append(url)
        if url in self.fail_urls:
            raise PodcastFeedError("falhou")
        return parse_feed(_fixture_bytes(), url)


class _LibraryTestCase(unittest.TestCase):
    def setUp(self):
        self._directory = tempfile.TemporaryDirectory()
        self.addCleanup(self._directory.cleanup)
        self.database_path = str(Path(self._directory.name) / "library.db")
        self.library = SmartLibraryService(self.database_path)
        self.addCleanup(lambda: self.library.close())
        self.store = PodcastLibraryStore(lambda: self.library)

    def reopen_library(self):
        self.library.close()
        self.library = SmartLibraryService(self.database_path)


class PodcastServiceTests(_LibraryTestCase):
    def make_service(self, directory=None, reader=None):
        return PodcastService(self.store, client=directory or _FakeDirectory(), feed_reader=reader or _FakeFeedReader())

    def test_search_pages_by_asking_for_more(self):
        shows = [dict(DIRECTORY_SHOW, collectionId=index, feedUrl=f"https://p{index}.exemplo/feed") for index in range(7)]
        directory = _FakeDirectory(shows=shows)
        service = self.make_service(directory)

        first = service.fetch_show_search_page("p", country_code="BR", start=0, count=3)
        self.assertEqual(len(first.results), 3)
        self.assertTrue(first.has_more)
        second = service.fetch_show_search_page("p", country_code="BR", start=3, count=3)
        self.assertEqual([show.feed_url for show in second.results], [f"https://p{index}.exemplo/feed" for index in (3, 4, 5)])
        last = service.fetch_show_search_page("p", country_code="BR", start=6, count=3)
        self.assertEqual(len(last.results), 1)
        self.assertFalse(last.has_more)
        self.assertEqual([call[3] for call in directory.calls], [3, 6, 9])

    def test_episode_search(self):
        service = self.make_service(_FakeDirectory(episodes=[DIRECTORY_EPISODE]))
        page = service.fetch_episode_search_page("busca")
        self.assertEqual([episode.title for episode in page.results], ["Episódio da busca"])
        # Um episódio achado na busca é reconhecido quando toca.
        found = service.episode_for_media_path(page.results[0].media_path)
        self.assertEqual(found.podcast_title, "Podcast de Teste")

    def test_top_shows_come_from_lookup(self):
        page = self.make_service().fetch_top_shows(country_code="BR")
        self.assertEqual([show.title for show in page.results], ["Podcast de Teste"])

    def test_feed_is_cached_and_merged_with_the_directory(self):
        reader = _FakeFeedReader()
        service = self.make_service(_FakeDirectory(shows=[DIRECTORY_SHOW]), reader)
        show = service.fetch_show_search_page("teste").results[0]

        service.fetch_show_episodes(show)
        service.fetch_show_episodes(show)
        self.assertEqual(len(reader.reads), 1)
        known = service.known_show(show)
        self.assertEqual(known.genre, "Tecnologia")
        self.assertEqual(known.website, "https://exemplo.com.br/podcast")

        service.forget_cached_feeds(show)
        service.fetch_show_episodes(show)
        self.assertEqual(len(reader.reads), 2)

    def test_pasted_feed_takes_the_feed_title(self):
        service = self.make_service()
        show = service.custom_show("feed://exemplo.com.br/feed.xml")
        self.assertEqual(show.title, "https://exemplo.com.br/feed.xml")
        service.read_feed(show)
        self.assertEqual(service.known_show(show).title, "Podcast de Teste")
        self.assertIsNone(service.custom_show("só texto"))

    def test_new_episodes_join_all_subscriptions_and_report_failures(self):
        broken = PodcastShow(title="Quebrado", feed_url="https://quebrado.exemplo/feed")
        service = self.make_service(reader=_FakeFeedReader(fail_urls={broken.feed_url}))
        good = PodcastShow(title="Podcast de Teste", feed_url=FEED_URL)
        self.assertTrue(service.subscribe(good))
        self.assertTrue(service.subscribe(broken))

        episodes, failed = service.new_episodes()
        self.assertEqual([episode.guid for episode in episodes], ["ep-2", "ep-1"])
        self.assertEqual([show.title for show in failed], ["Quebrado"])

    def test_toggle_subscription(self):
        service = self.make_service()
        show = PodcastShow(title="Podcast de Teste", feed_url=FEED_URL)
        self.assertTrue(service.toggle_subscription(show))
        self.assertTrue(service.is_subscribed(PodcastShow(title="x", feed_url="http://exemplo.com.br/feed.xml/")))
        self.assertFalse(service.toggle_subscription(show))
        self.assertFalse(service.is_subscribed(show))

    def test_toggle_without_library_reports_it(self):
        service = PodcastService(PodcastLibraryStore(lambda: None), client=_FakeDirectory(), feed_reader=_FakeFeedReader())
        self.assertIsNone(service.toggle_subscription(PodcastShow(title="x", feed_url=FEED_URL)))

    def test_import_and_export_opml(self):
        service = self.make_service()
        service.subscribe(PodcastShow(title="Já assinado", feed_url="https://um.exemplo/feed"))
        content = build_opml(
            [
                PodcastShow(title="Já assinado", feed_url="https://um.exemplo/feed"),
                PodcastShow(title="Novo", feed_url="https://dois.exemplo/feed"),
            ]
        )
        added, already, failed = service.import_opml(content)
        self.assertEqual([show.title for show in added], ["Novo"])
        self.assertEqual([show.title for show in already], ["Já assinado"])
        self.assertEqual(failed, [])

        exported = parse_opml(service.export_opml())
        self.assertEqual(sorted(show.feed_url for show in exported), ["https://dois.exemplo/feed", "https://um.exemplo/feed"])


class PodcastLibraryStoreTests(_LibraryTestCase):
    def test_subscriptions_survive_reopening_and_clearing_the_library(self):
        show = PodcastShow(title="Podcast de Teste", feed_url=FEED_URL, author="Equipe", genre="Tecnologia")
        self.assertTrue(self.store.subscribe(show))
        self.reopen_library()

        subscriptions = self.store.subscriptions()
        self.assertEqual([item.title for item in subscriptions], ["Podcast de Teste"])
        self.assertEqual(subscriptions[0].genre, "Tecnologia")
        self.assertEqual(self.store.subscription_keys(), {show.key})

        self.library.clear_everything()
        self.assertTrue(self.store.is_subscribed(show))

    def test_update_only_touches_existing_subscriptions(self):
        show = PodcastShow(title="Antigo", feed_url=FEED_URL)
        self.assertFalse(self.store.update(show))
        self.store.subscribe(show)
        self.assertTrue(self.store.update(PodcastShow(title="Novo nome", feed_url=FEED_URL)))
        self.assertEqual(self.store.subscriptions()[0].title, "Novo nome")

    def test_episode_is_remembered_and_listed_while_in_progress(self):
        episode = parse_feed(_fixture_bytes(), FEED_URL).episodes[1]
        self.assertTrue(self.store.remember_episode(episode))
        self.assertEqual(self.store.find_episode(episode.media_path), episode)
        self.assertEqual(self.store.in_progress(), [])

        self.library.remember_position(episode.media_path, 60000, duration_ms=episode.duration_ms)
        self.reopen_library()
        self.assertEqual([item.guid for item in self.store.in_progress()], ["ep-1"])
        record = self.store.records([episode])[episode.key]
        self.assertEqual(record.resume_position_ms, 60000)
        self.assertEqual(record.label, "Episódio 1: o começo — Podcast de Teste")

    def test_recently_played_episodes(self):
        episode = parse_feed(_fixture_bytes(), FEED_URL).episodes[0]
        self.store.remember_episode(episode)
        self.assertEqual(self.store.recents(), [])
        self.library.record_playback(episode.media_path, label=episode.playlist_label, duration_ms=1000)
        self.reopen_library()
        self.assertEqual([item.guid for item in self.store.recents()], ["ep-2"])


class PodcastFolderTests(_LibraryTestCase):
    def setUp(self):
        super().setUp()
        self.service = PodcastService(self.store, client=_FakeDirectory(), feed_reader=_FakeFeedReader())

    def test_home_lists_the_podcast_folders(self):
        self.service.subscribe(PodcastShow(title="Podcast de Teste", feed_url=FEED_URL))
        items = home_folder_items(self.service, ("BR", "Brasil"))
        self.assertEqual(
            [item.kind for item in items],
            [FOLDER_SUBSCRIPTIONS, FOLDER_NEW_EPISODES, FOLDER_IN_PROGRESS, "recents", FOLDER_TOP, FOLDER_COUNTRIES],
        )
        self.assertEqual(items[0].choice_label, "Minhas assinaturas — 1 podcast")
        self.assertEqual(items[-2].title, "Mais populares em Brasil")

    def test_opening_a_country_uses_its_chart(self):
        region = ("BR", "Brasil")
        countries_item = home_folder_items(self.service, region)[-1]
        countries = open_podcast_folder(countries_item, self.service, region)
        portugal = next(item for item in countries.results if item.payload == "PT")
        chart = open_podcast_folder(portugal, self.service, region)
        self.assertEqual(chart.country_code, "PT")
        self.assertEqual(chart.title, "Mais populares em Portugal")
        self.assertEqual(len(chart.fetch_page(0, 50).results), 1)

    def test_opening_a_show_lists_its_episodes(self):
        show = PodcastShow(title="Podcast de Teste", feed_url=FEED_URL)
        content = open_podcast_folder(show, self.service, ("BR", "Brasil"))
        self.assertEqual(content.kind, FOLDER_SHOW)
        self.assertIs(content.show, show)
        page = content.fetch_page(0, 50)
        self.assertEqual(len(page.results), 2)
        self.assertEqual(content.fetch_page(50, 50).results, [])

    def test_subscriptions_folder_is_local(self):
        self.service.subscribe(PodcastShow(title="Podcast de Teste", feed_url=FEED_URL))
        content = open_podcast_folder(home_folder_items(self.service, ("", ""))[0], self.service, ("", ""))
        self.assertIsNone(content.fetch_page)
        self.assertEqual([show.title for show in content.results], ["Podcast de Teste"])


    def test_new_episodes_without_any_answer_is_an_error_not_an_empty_list(self):
        from player.podcasts.folders import NewEpisodesUnavailable

        service = PodcastService(self.store, client=_FakeDirectory(), feed_reader=_FakeFeedReader(fail_urls={FEED_URL}))
        service.subscribe(PodcastShow(title="Podcast de Teste", feed_url=FEED_URL))
        content = open_podcast_folder(home_folder_items(service, ("", ""))[1], service, ("", ""))
        with self.assertRaises(NewEpisodesUnavailable):
            content.fetch_page(0, 50)

class PodcastModelTests(unittest.TestCase):
    def test_round_trip_and_labels(self):
        episode = PodcastEpisode(
            title="Episódio 1",
            enclosure_url="https://cdn.exemplo/ep1.mp3",
            feed_url=FEED_URL,
            podcast_title="Podcast de Teste",
            published_epoch=1736157600,
            duration_ms=2730000,
        )
        self.assertEqual(PodcastEpisode.from_dict(json.loads(json.dumps(episode.to_dict()))), episode)
        self.assertEqual(episode.playlist_label, "Episódio 1 — Podcast de Teste")
        self.assertEqual(episode.choice_label, "Episódio 1 — 06/01/2025 — 45:30")
        self.assertEqual(episode.choice_label_with_podcast, "Episódio 1 — Podcast de Teste — 06/01/2025 — 45:30")
        # O nome do podcast não se repete quando já está no título.
        repeated = PodcastEpisode(title="Podcast de Teste #3", enclosure_url="https://cdn.exemplo/3.mp3", podcast_title="Podcast de Teste")
        self.assertEqual(repeated.playlist_label, "Podcast de Teste #3")

    def test_format_duration(self):
        self.assertEqual(format_duration(0), "")
        self.assertEqual(format_duration(65000), "1:05")
        self.assertEqual(format_duration(3723000), "1:02:03")

    def test_show_merge_keeps_what_is_known(self):
        directory = PodcastShow(title="Nome", feed_url=FEED_URL, genre="Tecnologia")
        feed = PodcastShow(title="Nome do feed", feed_url=FEED_URL, website="https://site")
        merged = directory.merged_with(feed)
        self.assertEqual((merged.title, merged.genre, merged.website), ("Nome do feed", "Tecnologia", "https://site"))

    def test_feed_without_title_does_not_replace_a_real_name(self):
        known = PodcastShow(title="Nome de verdade", feed_url=FEED_URL)
        untitled = PodcastShow(title=FEED_URL, feed_url=FEED_URL)
        self.assertEqual(known.merged_with(untitled).title, "Nome de verdade")


if __name__ == "__main__":
    unittest.main()
