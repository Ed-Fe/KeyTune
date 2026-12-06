param(
    [Parameter(Mandatory = $true)][string]$Setup,
    [Parameter(Mandatory = $true)][string]$PythonExe
)
$ErrorActionPreference = "Stop"
if ($env:GITHUB_ACTIONS -ne "true" -or -not $env:RUNNER_TEMP) {
    throw "This smoke installs KeyTune in an ephemeral GitHub Actions Windows runner only."
}
$installDir = Join-Path $env:RUNNER_TEMP ("keytune-installer-smoke-" + [guid]::NewGuid().ToString("N"))
$setupExe = (Resolve-Path -LiteralPath $Setup).Path
try {
    $process = Start-Process -FilePath $setupExe -ArgumentList @(
        "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER",
        "/KEYTUNE_NOLAUNCH", "/NOICONS", '/TASKS=""', ('/DIR="' + $installDir + '"')
    ) -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        throw "The installer failed with exit code $($process.ExitCode)."
    }
    & $PythonExe (Join-Path $PSScriptRoot "check_portable_plugin_runtime.py") --bundle-dir $installDir
    if ($LASTEXITCODE -ne 0) {
        throw "The installed portable runtime did not pass its smoke check."
    }
} finally {
    $uninstaller = Join-Path $installDir "unins000.exe"
    if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
        $removed = Start-Process -FilePath $uninstaller -ArgumentList @(
            "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"
        ) -Wait -PassThru
        if ($removed.ExitCode -ne 0) {
            throw "Test uninstall failed with exit code $($removed.ExitCode)."
        }
    }
}
