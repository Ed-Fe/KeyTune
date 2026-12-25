param(
    # Sem valor, usa a versão de rust\Cargo.toml: é a que o programa traz compilada.
    [string]$AppVersion = "",
    [string]$MpvSource = "",
    [string]$MpvRuntimeArchive = "",
    [ValidateSet("stable", "nightly")]
    [string]$YtDlpChannel = "stable",
    # Fora de "dist" para nunca pisar nos arquivos de uma versão em Python.
    [string]$OutputDir = "dist\rust",
    [switch]$SkipInstaller,
    # Exige o pacote "markdown" do Python para gerar o HTML do manual, dos créditos e dos guias de
    # plugins. Sem a opção, a falta dele é só um aviso. A release (release-rust.yml) usa a opção.
    [switch]$RequireHtmlDocs
)

# Monta a release da versão em Rust: a pasta do programa, o zip portátil e o instalador.
# Espelha scripts\build_windows_release.ps1 (Python). Não publica nada: os arquivos ficam
# em $OutputDir. Para publicar, use o workflow release-rust.yml.

$ErrorActionPreference = "Stop"

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Require-Path {
    param(
        [string]$Path,
        [string]$Description
    )

    if (-not (Test-Path $Path)) {
        throw "$Description não encontrado em: $Path"
    }
}

function Invoke-Checked {
    param(
        [string]$Description,
        [scriptblock]$Command
    )

    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "Falha: $Description."
    }
}

function Invoke-Download {
    param(
        [string]$Description,
        [scriptblock]$Command
    )

    # A consulta da release do GitHub às vezes falha; uma nova tentativa resolve.
    foreach ($attempt in 1..3) {
        & $Command
        if ($LASTEXITCODE -eq 0) {
            return
        }
        if ($attempt -lt 3) {
            Write-Host "Falha em $Description. Nova tentativa em $(20 * $attempt) segundos." -ForegroundColor Yellow
            Start-Sleep -Seconds (20 * $attempt)
        }
    }
    throw "Falha: $Description."
}

function Get-CargoVersion {
    $manifest = Get-Content -LiteralPath "rust\Cargo.toml" -Raw
    $found = [regex]::Match($manifest, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $found.Success) {
        throw "Não achei a versão em rust\Cargo.toml."
    }
    return $found.Groups[1].Value
}

function Get-FourNumberVersion {
    param([string]$Version)

    # 3.1.0-alpha.12 vira 3.1.0.12; uma estável (3.1.0) fica 3.1.0.0.
    $found = [regex]::Match($Version, '^(\d+\.\d+\.\d+)(?:-alpha\.(\d+))?$')
    if (-not $found.Success) {
        return ""
    }
    $build = if ($found.Groups[2].Success) { $found.Groups[2].Value } else { "0" }
    return "$($found.Groups[1].Value).$build"
}

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Step "Validando pré-requisitos"
foreach ($tool in "cargo", "python", "node", "npm", "cmake") {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "$tool não encontrado no PATH."
    }
}
$cargoVersion = Get-CargoVersion
if (-not $AppVersion) {
    $AppVersion = $cargoVersion
}
if ($AppVersion -ne $cargoVersion) {
    throw "A versão $AppVersion não é a de rust\Cargo.toml ($cargoVersion). O programa leva a versão compilada: mude o Cargo.toml (e o Cargo.lock) antes."
}
Write-Host "Versão: $AppVersion"

$package = Join-Path $repoRoot "dist\KeyTune-Rust"
$output = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $OutputDir))

Write-Step "Limpando artefatos anteriores da versão em Rust"
Remove-Item -Path $package -Recurse -Force -ErrorAction SilentlyContinue
foreach ($name in "KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256", "KeyTune-Rust.txt") {
    Remove-Item -LiteralPath (Join-Path $output $name) -Force -ErrorAction SilentlyContinue
}
New-Item -ItemType Directory -Force $package, $output | Out-Null

Write-Step "Compilando o KeyTune e o atualizador (release)"
Push-Location "rust"
try {
    Invoke-Checked "a compilação do KeyTune" { cargo build --release --locked -p keytune -p keytune-updater }
} finally {
    Pop-Location
}
$program = "rust\target\release\KeyTune.exe"
$updater = "rust\target\release\KeyTuneUpdater.exe"
Require-Path -Path $program -Description "KeyTune.exe"
Require-Path -Path $updater -Description "KeyTuneUpdater.exe"
Copy-Item -LiteralPath $program -Destination $package

Write-Step "Copiando as bibliotecas do Visual C++"
foreach ($library in "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll") {
    Copy-Item -LiteralPath (Join-Path $env:SystemRoot "System32\$library") -Destination $package
}

Write-Step "Baixando runtime do MPV"
$mpvScriptArgs = @("scripts\download_mpv_runtime.py", "--output-dir", "build\mpv-runtime")
if ($MpvSource) {
    $mpvScriptArgs += @("--source-path", $MpvSource)
}
if ($MpvRuntimeArchive) {
    $mpvScriptArgs += @("--source-archive", $MpvRuntimeArchive)
}
Invoke-Download "o download do runtime do MPV" { python @mpvScriptArgs }

Write-Step "Copiando o MPV, o loader do Vulkan e as licenças"
$mpvTarget = Join-Path $package "mpv"
New-Item -ItemType Directory -Force $mpvTarget | Out-Null
Copy-Item -Path "build\mpv-runtime\*" -Destination $mpvTarget -Recurse -Force
# A libmpv importa funções do Vulkan 1.1+; um vulkan-1.dll antigo em System32 impede o carregamento (erro 127).
Require-Path -Path "third_party\vulkan-loader\vulkan-1.dll" -Description "Loader Vulkan empacotado"
Copy-Item -LiteralPath "third_party\vulkan-loader\vulkan-1.dll" -Destination $mpvTarget -Force
$licenseDir = Join-Path $package "THIRD_PARTY_LICENSES"
New-Item -ItemType Directory -Force $licenseDir | Out-Null
Copy-Item -LiteralPath "third_party\vulkan-loader\LICENSE.txt" -Destination (Join-Path $licenseDir "VULKAN-LOADER-LICENSE.txt") -Force
foreach ($file in "LICENSE.txt", "COPYING.txt", "COPYING") {
    $path = Join-Path "build\mpv-runtime" $file
    if (Test-Path $path) {
        Copy-Item -LiteralPath $path -Destination $licenseDir -Force
    }
}

Write-Step "Baixando yt-dlp oficial ($YtDlpChannel)"
Invoke-Download "o download do yt-dlp" { python scripts\download_yt_dlp_release.py --channel $YtDlpChannel --output-dir $package }

Write-Step "Montando o YouTube.js e o Node.js"
$resolver = Join-Path $package "youtubejs"
New-Item -ItemType Directory -Force $resolver | Out-Null
$resolverSource = "src\player\youtube_music\youtubejs"
foreach ($name in "resolve.mjs", "actions.mjs", "lib", "handlers", "playback", "package.json", "package-lock.json") {
    Copy-Item -LiteralPath (Join-Path $resolverSource $name) -Destination $resolver -Recurse
}
Invoke-Checked "a instalação dos pacotes do YouTube.js" { npm ci --prefix $resolver --omit=dev --ignore-scripts --no-audit --no-fund }
Copy-Item -LiteralPath (Get-Command node).Source -Destination (Join-Path $package "node.exe")

Write-Step "Copiando os catálogos de tradução"
foreach ($language in "en", "es") {
    $folder = Join-Path $package "locale\$language\LC_MESSAGES"
    New-Item -ItemType Directory -Force $folder | Out-Null
    Copy-Item -LiteralPath "locale\$language\LC_MESSAGES\keytune.mo" -Destination $folder
}

# O manual, os créditos, os guias de plugins e o histórico de mudanças: em Markdown (o programa lê
# estes) e em HTML (o que abre no navegador), como na versão em Python.
$docs = Join-Path $package "docs"
& (Join-Path $PSScriptRoot "stage_rust_docs.ps1") -DocsDir $docs -RequireHtml:$RequireHtmlDocs

# O runtime que roda as telas dos plugins portáteis: compilado aqui, como o da versão em Python, e
# posto ao lado do KeyTune.exe junto com o manifesto de confiança (a âncora que o programa lê).
Write-Step "Montando o runtime dos plugins portáteis"
& (Join-Path $PSScriptRoot "stage_rust_plugin_runtime.ps1") -PackageDir $package

Write-Step "Conferindo a pasta do programa"
foreach ($required in "KeyTune.exe", "yt-dlp.exe", "node.exe", "youtubejs\resolve.mjs", "youtubejs\node_modules", "locale\en\LC_MESSAGES\keytune.mo", "locale\es\LC_MESSAGES\keytune.mo", "docs\manual.md", "docs\plugins.md", "mpv", "runtime-sha256.json", "portable_plugins\keytune-portable-view-launcher.exe", "portable_plugins\keytune-portable-view-worker.exe", "portable_plugins\runtime-sha256.json", "portable_plugins\QUICKJS-NG-LICENSE.txt") {
    Require-Path -Path (Join-Path $package $required) -Description "Arquivo obrigatório da release"
}
if (-not (Get-ChildItem -LiteralPath $mpvTarget -Filter "*mpv*.dll" -File)) {
    throw "O runtime do MPV não trouxe a libmpv."
}
foreach ($forbidden in "portable.ini", "data", "KeyTuneUpdater.exe", "_internal") {
    if (Test-Path (Join-Path $package $forbidden)) {
        throw "A pasta do programa não pode levar '$forbidden'."
    }
}

Write-Step "Gerando o pacote portátil"
& (Join-Path $PSScriptRoot "package_portable_zip.ps1") -SourceDir $package -DestinationZip (Join-Path $output "KeyTune-Portable.zip") -ExtraFile $updater
foreach ($name in "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256") {
    Require-Path -Path (Join-Path $output $name) -Description "Pacote portátil"
}

Write-Step "Gerando a marca da versão em Rust"
# O KeyTune em Rust só oferece uma release que tenha este arquivo: assim nunca troca por uma
# versão em Python. O conteúdo é só informativo.
Set-Content -LiteralPath (Join-Path $output "KeyTune-Rust.txt") -Value "KeyTune em Rust $AppVersion" -Encoding ascii

if ($SkipInstaller) {
    Write-Step "Release local gerada (sem instalador, pedido com -SkipInstaller)"
    return
}

Write-Step "Compilando instalador (Inno Setup)"
$isccCandidates = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
)
$iscc = $isccCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    Write-Host "ISCC.exe não encontrado — instalador não foi gerado. Instale com: winget install --id JRSoftware.InnoSetup --exact" -ForegroundColor Yellow
    Write-Step "Release local gerada (sem instalador)"
    return
}
$isccArgs = @("/DAppVersion=$AppVersion", "/DSourceDir=$package", "/DOutputDir=$output")
$numericVersion = Get-FourNumberVersion $AppVersion
if ($numericVersion) {
    $isccArgs += "/DAppVersionInfo=$numericVersion"
}
Invoke-Checked "a compilação do instalador" { & $iscc @isccArgs "installer\keytune-rust.iss" }
$setupPath = Join-Path $output "KeyTune-Setup.exe"
Require-Path -Path $setupPath -Description "Instalador"
$setupHash = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -Path "$setupPath.sha256" -Value "$setupHash  KeyTune-Setup.exe" -Encoding ascii
Write-Step "Release local gerada com sucesso"
Write-Host "Instalador: $setupPath"
Write-Host "Checksum: $setupPath.sha256"
Write-Host "Portátil: $(Join-Path $output 'KeyTune-Portable.zip')"
Write-Host "Marca: $(Join-Path $output 'KeyTune-Rust.txt')"
