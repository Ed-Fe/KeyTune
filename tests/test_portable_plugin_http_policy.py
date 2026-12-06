from dataclasses import replace
from ipaddress import ip_address
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.plugins.manifest import PluginPermission
from player.plugins.portable_capabilities import (
    HTTP_DEADLINE_SECONDS,
    MAX_DNS_ANSWERS,
    MAX_REDIRECTS,
    MAX_RESPONSE_BYTES,
    CapabilityDenied,
    HttpGrant,
    PluginArtifact,
    PortableHttpPolicy,
)


class PortableHttpPolicyTests(unittest.TestCase):
    def setUp(self):
        self.artifact = PluginArtifact("org.keytune.example", "1" * 64)
        self.origin = "https://archive.example"
        self.second_origin = "https://second.example:8443"
        approved = frozenset({self.origin, self.second_origin})
        self.grant = HttpGrant(
            self.artifact, True, frozenset({PluginPermission.NETWORK}), approved, approved,
        )
        self.policy = PortableHttpPolicy(lambda _: self.grant)

    def request(self, suffix="/browse", **extra):
        return self.policy.request(self.artifact, {"url": self.origin + suffix, **extra})

    def test_canonical_origin_and_bounded_anonymous_get(self):
        plan = self.policy.request(self.artifact, {
            "url": "https://ARCHIVE.example:443/items?q=caf%C3%A9",
            "method": "GET",
            "headers": {"Accept": "application/json", "accept-language": "pt-BR"},
        })
        self.assertEqual(plan.origin, "https://archive.example")
        self.assertEqual(plan.host, "archive.example")
        self.assertEqual(plan.port, 443)
        self.assertEqual(plan.target, "/items?q=caf%C3%A9")
        self.assertEqual(plan.url, plan.origin + plan.target)
        self.assertEqual(plan.headers, (("accept", "application/json"), ("accept-language", "pt-BR")))
        self.assertEqual(plan.method, "GET")

    def test_requires_exact_declared_and_approved_origin_and_artifact(self):
        self.assertEqual(
            self.policy.request(self.artifact, {"url": self.second_origin}).port, 8443,
        )
        for url in (
            "https://notarchive.example", "https://www.archive.example", "https://archive.example:444",
            "https://archive.example.evil.example", "https://second.example",
        ):
            with self.subTest(url=url), self.assertRaisesRegex(CapabilityDenied, "^network_permission_denied$"):
                self.policy.request(self.artifact, {"url": url})
        grant = self.grant
        for altered in (
            None, replace(grant, enabled=False), replace(grant, permissions=frozenset()),
            replace(grant, approved_origins=frozenset()), replace(grant, declared_origins=frozenset()),
            replace(grant, artifact=PluginArtifact(self.artifact.plugin_id, "2" * 64)),
        ):
            self.grant = altered
            with self.subTest(grant=altered), self.assertRaisesRegex(CapabilityDenied, "^network_permission_denied$"):
                self.request()

    def test_rejects_uncanonical_or_ambiguous_urls(self):
        for url in (
            "http://archive.example", "https://archive.example.", "https://archive.example:0443",
            "https://archive.example:70000", "https://archive.example@other.example",
            "https://user:secret@archive.example", "https://arch%69ve.example",
            "https://archive.example\\path", "https://archive.example//x",
            "https://archive.example/#fragment", "https://archive.example/%z0",
            "https://archive.example/x\r\n", "https://archive.example/café",
            "https://archive.example/" + "x" * 2048, "https://localhost",
            "https://[::1]", "https://127.0.0.1", "https://0x7f.0x00.0x00.0x01",
        ):
            with self.subTest(url=url), self.assertRaisesRegex(CapabilityDenied, "^invalid_http_url$"):
                self.policy.request(self.artifact, {"url": url})

    def test_no_request_body_alternate_method_auth_or_ambient_headers(self):
        for args in (
            {"method": "POST"}, {"method": "HEAD"}, {"method": None}, {"body": None},
            {"cookies": "secret"}, {"headers": None},
            {"headers": {"Authorization": "secret"}}, {"headers": {"Cookie": "secret"}},
            {"headers": {"Proxy-Authorization": "secret"}}, {"headers": {"Host": "elsewhere"}},
            {"headers": {"Referer": "https://user.example"}}, {"headers": {"Range": "bytes=0-9"}},
            {"headers": {"Accept": "anything\r\nCookie: secret"}},
            {"headers": {"Accept": " x"}}, {"headers": {"Accept": "x" * 513}},
            {"headers": {"Accept": "x", "ACCEPT": "y"}},
        ):
            with self.subTest(args=args), self.assertRaises(CapabilityDenied) as cm:
                self.request(**args)
            self.assertNotIn("secret", str(cm.exception))

    def test_redirect_rechecks_grant_and_stays_on_same_origin(self):
        original = self.request("/x/browse")
        redirected = self.policy.redirect(original, "../items?page=2")
        self.assertEqual(redirected.target, "/items?page=2")
        self.assertEqual(redirected.redirects, 1)
        self.assertEqual(self.policy.redirect(redirected, self.origin + "/next").redirects, 2)
        with self.assertRaisesRegex(CapabilityDenied, "^redirect_origin_denied$"):
            self.policy.redirect(original, self.second_origin + "/next")
        for ref in ("http://archive.example", "//archive.example/next", "/x#frag", "/x\r"):
            with self.subTest(ref=ref), self.assertRaises(CapabilityDenied):
                self.policy.redirect(original, ref)
        self.grant = replace(self.grant, enabled=False)
        with self.assertRaisesRegex(CapabilityDenied, "^network_permission_denied$"):
            self.policy.redirect(original, "/next")

    def test_redirect_count_is_bounded(self):
        plan = self.request()
        for hop in range(MAX_REDIRECTS):
            plan = self.policy.redirect(plan, f"/next/{hop}")
        with self.assertRaisesRegex(CapabilityDenied, "^too_many_redirects$"):
            self.policy.redirect(plan, "/one-more")

    def test_dns_and_peer_validation_are_fail_closed(self):
        plan = self.request()
        v4 = "8.8.8.8"
        v6 = "2600:1900::1"
        result = self.policy.after_dns(plan, [v4, v4, v6])
        self.assertEqual(result.addresses, (ip_address(v4), ip_address(v6)))
        self.assertEqual(result.max_response_bytes, MAX_RESPONSE_BYTES)
        self.assertEqual(HTTP_DEADLINE_SECONDS, 5)
        self.policy.verify_peer(result, "2600:1900:0:0:0:0:0:1")
        with self.assertRaisesRegex(CapabilityDenied, "^unexpected_http_peer$"):
            self.policy.verify_peer(result, "1.1.1.1")
        with self.assertRaisesRegex(CapabilityDenied, "^unsafe_dns_answer$"):
            self.policy.verify_peer(result, "127.0.0.1")
        for bad in (
            "0.0.0.0", "10.1.2.3", "100.64.0.1", "127.0.0.1", "169.254.169.254",
            "172.16.0.1", "192.0.0.9", "192.88.99.1", "192.168.0.1", "192.0.2.1",
            "198.18.0.10", "224.10.0.1", "240.0.0.1", "::", "::1", "::ffff:8.8.8.8",
            "64:ff9b::808:808", "2001:0:1234::1", "2002:0808:0808::1", "2001:db8::1",
            "3fff::1", "fc00::1", "fe80::1%3", "ff02::1", "invalid",
        ):
            with self.subTest(bad=bad), self.assertRaisesRegex(CapabilityDenied, "^unsafe_dns_answer$"):
                self.policy.after_dns(plan, [v4, bad])
        for answers in ([], [v4] * (MAX_DNS_ANSWERS + 1)):
            with self.assertRaisesRegex(CapabilityDenied, "^unsafe_dns_answer$"):
                self.policy.after_dns(plan, answers)
        self.grant = None
        with self.assertRaisesRegex(CapabilityDenied, "^network_permission_denied$"):
            self.policy.after_dns(plan, [v4])
        with self.assertRaisesRegex(CapabilityDenied, "^network_permission_denied$"):
            self.policy.verify_peer(result, v4)


if __name__ == "__main__":
    unittest.main()
