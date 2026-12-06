# Portable plugin runner proof

This is a standalone **experiment**, not installed in KeyTune and not a production
sandbox. It runs the existing synthetic source module through QuickJS-ng with no
Node, browser, qjs CLI, or `quickjs-libc`; no network or file APIs are exposed.
The trusted fixture broker answers only the known synthetic HTTP/HTML calls and
doesn't make network requests. Do not supply downloaded or untrusted modules.

Tested engine source: [QuickJS-ng v0.18.0](https://github.com/quickjs-ng/quickjs/releases/tag/v0.18.0),
commit `d7215b0ad3fc2c562e8317fd9bca058fd4863804`. Acquire and verify the source
before building; the build never fetches code. Use an out-of-tree build.

```sh
cmake -S runtime/portable_plugins -B build/portable-proof -DQUICKJS_SOURCE_DIR=/absolute/path/to/quickjs
cmake --build build/portable-proof --target keytune-portable-proof --config Release
python runtime/portable_plugins/test_runner.py build/portable-proof/keytune-portable-proof
```

For Windows multi-configuration generators, pass
`build/portable-proof/Release/keytune-portable-proof.exe` instead. Host smoke tests
were run with GCC on Linux; Windows and Android app builds are not verified
by this experiment.

## Process contract (experimental, not an installed-plugin API)

Launch a fresh worker for one source operation with separate binary stdin and stdout
pipes, a scrubbed environment and an independent wall-clock deadline. Do not give
the worker a filesystem path, an existing app channel, inherited handles, credentials,
or the ability to start other processes.

1. Write the decimal source byte length, LF, exactly that many UTF-8 ECMAScript source
   bytes, LF, then one UTF-8 JSON line. The invocation object contains `source`,
   `operation` (`search`, `browse`, or `details`) and an `args` object.
2. The worker loads only that module as `plugin.mjs`. It calls the module's
   `createPlugin(api)`, then invokes the requested member of `sources[source]`.
   Methods can return a value or a promise. Loading additional ECMAScript or native
   modules is denied in this proof.
3. Each capability call emits `{"type":"call","id":1,"method":"http.request","args":{…}}`.
   The host must validate the method, manifest grants and arguments on **every** call.
   It responds with `{"id":1,"ok":true,"value":…}` or `{"id":1,"ok":false}`.
   The only capabilities currently wired are `http.request` and `html.select`.
4. The worker emits either `{"type":"result","value":{…}}` on successful exit, or
   a generic `plugin_failed` error. The trusted caller must validate result shape and
   size and discard any result if exit or protocol is invalid. No source exception
   text or URL is emitted as an error.

Limits: 256 KiB source; 512 KiB JSON per message; 32 host calls; 256 jobs;
16 MiB engine heap; 512 KiB engine stack; 2-second engine interrupt deadline.
The engine deadline does **not** interrupt blocked pipe I/O. The outer broker must
own a deadline with process kill and bound process memory, output, and CPU as well.
Engine limits alone do not replace OS restrictions or a current, patched interpreter.

## Gates before shipping any portable code

- Windows: start a least-privilege worker (for example, appropriately configured
  AppContainer with no network capabilities), pass only intended IPC handles, and
  enforce watchdog and process resource limits independently. Test it in the app.
- Android: compile the engine for supported ABIs, run it under a non-exported,
  isolated UID service, broker over a narrow IPC and enforce watchdog/resource limits.
  Verify package and binary alignment on 16 KiB Android and test on-device.
- Keep the host broker out of the worker. Enforce per-plugin approved origins, fresh
  authorization, request sizes/timeouts, private-network exclusions after DNS and
  on every redirect, and no cookie/account forwarding. Parse HTML as data only.
- Add reviewed artifact provenance, dependency/license/update handling and regression
  testing on both platforms. Do not advertise marketplace compatibility before the
  production runner and the end-to-end app gates pass.
