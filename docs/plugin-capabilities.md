# Portable plugin HTTP capability: pre-transport contract

This is a tested policy building block, not a network client or a permission to
enable portable plugins. It makes no network requests. A host using it must still
supply isolated execution, a fresh consent lookup, and an audited transport.

## Request and consent

- Session identity is the installed plugin ID and SHA-256 of the verified
  artifact, supplied by the host. The worker JSON cannot specify or change it.
  Consent for one digest does not apply after replacement or an update.
- A fresh host grant must have the plugin enabled, the `network` permission,
  and the **exact** origin in both its manifest declaration and the user's
  approved origin list. Use lowercase ASCII DNS names and omit the default
  HTTPS port in stored origins. An approved subdomain or other port is a
  separate grant. DNS names must have at least two nonempty labels, with an
  alphabetic first character in the final label. IP literals aren't accepted.
- Accept only an anonymous GET, a URL of up to 2,048 printable ASCII bytes,
  and optionally `Accept` and `Accept-Language` (at most 512 bytes each).
  Non-ASCII URL characters must be percent encoded. Do not forward credentials,
  stored cookies, account state, arbitrary headers, or bodies. No cookie jar.
- Manually handle at most three redirects. Only absolute or relative references
  that resolve to the same origin are accepted, with fresh grants on each hop.
  Omit URL, query, address and plugin exception text from routine diagnostics.

## Transport requirements still to implement

1. Before resolving each hop, obtain its validated request from the policy.
   Resolve only its exact fully qualified hostname (no resolver search suffix,
   proxy, implicit CNAME revisits by the client, PAC, or alternative DNS).
   Bound and time out resolution. The resolver must return numeric answers for
   this host; a renderer or worker must never supply them.
2. Pass every returned address to `after_dns`. It accepts at most 16 answers
   and discards the entire set if any address is not a public address, including
   mixed public/private sets, IPv4-mapped addresses and IPv6 transition ranges.
3. Connect directly to one exact vetted address and port. Do not hand the
   original URL to an HTTP client that could resolve it again or use a proxy.
   Verify the peer against the same set and check consent again before sending
   any HTTP bytes. Validate TLS for the approved hostname; use that name for
   identity and SNI, and the approved authority for the HTTP Host header.
4. Use an independent five-second monotonic budget across DNS, connections,
   TLS, all redirects and response reads. Enforce 256 KiB of response body
   (including after decoding), bound headers, and cancel on denial, overflow,
   deadline, or revocation. Never quietly fall back to a less restricted
   transport. Handle HTML as inert data; do not load secondary resources.
5. Carry these constraints across the Windows and Android brokers, and test
   consent revocation, untrusted IPC, actual-peer pinning and failed/slow DNS
   and HTTP without using real plugin origins. Don't expose the preview runner
   or update the live marketplace as a substitute for these checks.
