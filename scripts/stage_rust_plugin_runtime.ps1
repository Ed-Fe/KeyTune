param(
    # A pasta do programa (a que tem o KeyTune.exe) que vai receber o runtime dos plugins portáteis.
    [Parameter(Mandatory = $true)][string]$PackageDir,
    # Onde o runtime é compilado e montado. Precisam não existir: o script do Python recusa pastas feitas.
    [string]$BuildDir = "build\portable-view",
    [string]$StagingDir = "build\portable-view-stage",
    # Usa um runtime já montado em vez de compilar de novo (a mesma pasta de $StagingDir).
    [switch]$UseExisting
)

# Coloca ao lado do KeyTune.exe o runtime que roda as telas dos plugins portáteis, do mesmo jeito
# que a versão em Python (scripts\build_windows_release.ps1 + scripts\build_portable_plugin_runtime.py):
#
#   <pasta do programa>\runtime-sha256.json           o manifesto de confiança (a âncora)
#   <pasta do programa>\portable_plugins\             o iniciador, o executor, o manifesto e a licença
#
# A versão em Rust não embute o manifesto no executável como o PyInstaller faz: ela lê a âncora
# desta pasta (keytune_plugins::portable_runtime::PortableRuntime::discover). Por isso as duas
# cópias do manifesto precisam ser iguais, e o script confere isso e os SHA-256 no fim.
#
# Precisa de Python, CMake e das ferramentas x64 do Visual Studio (já vêm no windows-latest).
# Não instala nada e baixa só o código do QuickJS-ng, com o SHA-256 fixado no script do Python.

$ErrorActionPreference = "Stop"

$runtimeFiles = @(
    "keytune-portable-view-launcher.exe",
    "keytune-portable-view-worker.exe",
    "runtime-sha256.json",
    "QUICKJS-NG-LICENSE.txt"
)

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Get-FileSha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Confere a pasta do programa; escreve o motivo e falha se algo não bate.
function Assert-RuntimeInPlace {
    param([string]$Package)

    $directory = Join-Path $Package "portable_plugins"
    foreach ($name in $runtimeFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $directory $name) -PathType Leaf)) {
            throw "Falta o arquivo do runtime dos plugins portáteis: portable_plugins\$name"
        }
    }
    $anchor = Join-Path $Package "runtime-sha256.json"
    if (-not (Test-Path -LiteralPath $anchor -PathType Leaf)) {
        throw "Falta o manifesto de confiança ao lado do KeyTune.exe: runtime-sha256.json"
    }
    if ((Get-FileSha256 $anchor) -ne (Get-FileSha256 (Join-Path $directory "runtime-sha256.json"))) {
        throw "O manifesto ao lado do KeyTune.exe é diferente do que está em portable_plugins."
    }
    $manifest = Get-Content -LiteralPath $anchor -Raw | ConvertFrom-Json
    foreach ($name in "keytune-portable-view-launcher.exe", "keytune-portable-view-worker.exe") {
        $expected = $manifest.files.$name
        if (-not $expected -or (Get-FileSha256 (Join-Path $directory $name)) -ne $expected.ToLowerInvariant()) {
            throw "O SHA-256 de $name não confere com o manifesto."
        }
    }
}

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    if (-not (Test-Path -LiteralPath $PackageDir -PathType Container)) {
        throw "Pasta do programa não encontrada: $PackageDir"
    }
    $package = (Resolve-Path -LiteralPath $PackageDir).Path
    $staging = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $StagingDir))
    $build = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $BuildDir))

    if (-not $UseExisting) {
        if (-not (Get-Command python -ErrorAction SilentlyContinue)) {
            throw "python não encontrado no PATH."
        }
        if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
            throw "cmake não encontrado no PATH."
        }
        # O script de compilação pede "-A x64": só os geradores do Visual Studio aceitam isso.
        # Numa máquina em que o CMake padrão é outro (MinGW, Ninja), indique CMAKE_GENERATOR.
        if (-not $env:CMAKE_GENERATOR) {
            $default = (cmake --help | Select-String -Pattern '^\*\s+(.+?)\s+=' | Select-Object -First 1)
            if ($default -and $default.Matches[0].Groups[1].Value -notlike "Visual Studio*") {
                throw "O CMake padrão desta máquina não gera projetos do Visual Studio. Defina CMAKE_GENERATOR, por exemplo 'Visual Studio 17 2022'."
            }
        }
        # O script de compilação usa hashlib.file_digest e tarfile com filtro: pedem o Python 3.12.
        python -c "import sys; sys.exit(0 if sys.version_info >= (3, 12) else 1)"
        if ($LASTEXITCODE -ne 0) {
            throw "O runtime dos plugins portáteis precisa do Python 3.12 ou mais novo."
        }
        Write-Step "Compilando o runtime dos plugins portáteis"
        foreach ($folder in $build, $staging) {
            Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
        }
        python scripts\build_portable_plugin_runtime.py build --build-dir $build --staging $staging
        if ($LASTEXITCODE -ne 0) {
            throw "Falha: a compilação do runtime dos plugins portáteis."
        }
    }
    foreach ($name in $runtimeFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $staging $name) -PathType Leaf)) {
            throw "O runtime montado não tem $name em: $staging"
        }
    }

    Write-Step "Copiando o runtime dos plugins portáteis para a pasta do programa"
    $target = Join-Path $package "portable_plugins"
    Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $target | Out-Null
    foreach ($name in $runtimeFiles) {
        Copy-Item -LiteralPath (Join-Path $staging $name) -Destination $target
    }
    # O manifesto de confiança fica fora de portable_plugins, ao lado do KeyTune.exe.
    Copy-Item -LiteralPath (Join-Path $staging "runtime-sha256.json") -Destination (Join-Path $package "runtime-sha256.json") -Force

    Assert-RuntimeInPlace $package
    Write-Host "Runtime dos plugins portáteis conferido em: $package"
} finally {
    Pop-Location
}
