# Windows isolated fixture launcher

This is a **build-time fixture only**. Nothing in KeyTune launches it, a plugin
cannot supply a source through this host, and neither executable is part of the
release installer. A trusted developer or CI is the only intended caller.

Build the existing proof from a verified pinned engine checkout as described
in the parent README. Build the separate Windows launcher with the Windows
SDK and stage the two trusted executables side by side. The launcher names the
only permissible worker itself.

```powershell
cmake -S runtime/portable_plugins/windows -B build/windows-launcher
cmake --build build/windows-launcher --config Release
$fixture = Join-Path $env:RUNNER_TEMP "keytune-fixture-$([guid]::NewGuid())"
New-Item -Type Directory $fixture | Out-Null
try {
    Copy-Item build/windows-launcher/Release/keytune-portable-fixture-launcher.exe $fixture
    Copy-Item build/portable-proof/Release/keytune-portable-proof.exe $fixture
    # Grant read/execute only to this fresh fixture directory, not the checkout
    # or the KeyTune installation. AppContainers may need to traverse its parent.
    icacls $fixture /grant '*S-1-15-2-1:(OI)(CI)(RX)'
    if ($LASTEXITCODE) { throw 'Failed to grant fixture read/execute' }
    python runtime/portable_plugins/windows/test_fixture.py (Join-Path $fixture keytune-portable-fixture-launcher.exe)
    if ($LASTEXITCODE) { throw 'Isolated fixture failed' }
} finally {
    Remove-Item -Force -Recurse $fixture
}
```

The launcher creates a fresh AppContainer profile with no declared
capabilities, gives the worker just the two intended pipe directions and a
null log sink, and uses a minimal environment. The process starts suspended,
already assigned to a kill-on-close job. It checks the worker token before
resuming. The trusted launcher receives only the Windows directory and the
caller's `LOCALAPPDATA` to locate the new profile. Its explicit worker
environment does not copy the caller's environment. The job allows one process
and caps CPU time and committed process
memory independently of the engine. The launcher and Python harness each
enforce a wall deadline; failure has no less-isolated fallback. The only
brokered response is one static fixture; no network request is made.

## Must still be validated before enabling third-party code

- Build and run with the supported Windows versions, including app/package and
  updater paths. Test denied access to normal user files, credentials, inherited
  handles, other processes, child process creation, outbound network and local
  network in a disposable environment. Test timeouts, abnormal termination,
  startup errors and stale profile cleanup.
- Put the worker and launcher under a versioned, authenticated packaging policy
  in a protected directory. Verify binary provenance and immutable ACL/reparse
  policy before launching. The sample harness explicitly trusts its developer
  supplied path and is not sufficient to launch anything from a marketplace.
  The test ACL is deliberately not a production installer recipe.
- Test least-privilege profile/ACL decisions for Windows versions in scope.
  Regular AppContainer isolation does not mean it cannot read resources
  intentionally accessible to AppContainers. Audit access and consider LPAC
  rather than treating the test as proof of a production sandbox.
- Keep the production broker separate. Require manifest permissions and strict
  request/result validation, and reject capability or protocol failures rather
  than retrying as a regular process. Do not enable downloaded code while these
  gates are pending.

References: [AppContainer launch and access
control](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer),
[process attributes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute),
and [Windows job objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects).
