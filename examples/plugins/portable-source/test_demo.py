import json
import unittest
from urllib.parse import parse_qs, urlsplit

from demo import HERE, MAX_BYTES, listing_request, normalize, same_origin_link


class SourceContractTest(unittest.TestCase):
    def setUp(self):
        self.source = json.loads((HERE / "source.json").read_text(encoding="utf-8"))

    def fixture(self, op, file, query):
        url = listing_request(self.source, op, query)
        return normalize(self.source, op, url, (HERE / "fixtures" / file).read_bytes())

    def test_html_and_json_have_the_same_normalized_items(self):
        search = self.fixture("search", "search.html", "música")
        browse = self.fixture("browse", "browse.json", "history")
        self.assertEqual(search["items"], browse["items"])
        self.assertEqual([item["id"] for item in search["items"]], ["lecture-01", "lecture-02"])
        self.assertEqual(search["items"][0]["title"], "Introdução & história")
        self.assertEqual(parse_qs(urlsplit(search["next_request"]).query), {"q": ["música"], "page": ["2"]})

    def test_search_parameters_cannot_change_the_request(self):
        value = "música &page=99#"
        url = listing_request(self.source, "search", value)
        self.assertEqual(urlsplit(url).path, "/search")
        self.assertEqual(parse_qs(urlsplit(url).query), {"q": [value]})
        self.assertFalse(urlsplit(url).fragment)

    def test_rejects_external_origins_and_non_web_schemes(self):
        base = self.source["listing_origin"]
        for url in ("//outside.example/path", "http://archive.example/path", "file:///secret",
                    "https://archive.example:8443/", "https://u:p@archive.example/", "https://archive.example\\@outside.example"):
            with self.subTest(url=url):
                self.assertIsNone(same_origin_link(base, url))
        with self.assertRaisesRegex(ValueError, "origin"):
            normalize(self.source, "search", "https://outside.example/", b"")

    def test_size_limit_empty_listing_and_invalid_json_are_distinct(self):
        url = listing_request(self.source, "browse", "history")
        with self.assertRaisesRegex(ValueError, "large"):
            normalize(self.source, "browse", url, b" " * (MAX_BYTES + 1))
        with self.assertRaisesRegex(ValueError, "format"):
            normalize(self.source, "browse", url, b'{"error":"unavailable"}')
        self.assertEqual(normalize(self.source, "browse", url, b'{"items":[]}')["items"], [])

    def test_ignores_embedded_scripts_and_untrusted_pagination(self):
        url = listing_request(self.source, "search", "a")
        body = b'''<script><a data-id="fake" class="media-card" href="/fake">Fake</a></script>
                   <a data-next href="//outside.example/">Next</a>'''
        self.assertEqual(normalize(self.source, "search", url, body), {"items": [], "next_request": None})


if __name__ == "__main__":
    unittest.main()
