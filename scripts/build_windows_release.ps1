param(
    [string]$PythonExe = (Join-Path $PSScriptRoot "..\.venv\Scripts\python.exe"),
    [string]$MpvSource = "",
    [string]$MpvRuntimeArchive = "",
    [ValidateSet("stable", "nightly")]
    [string]$YtDlpChannel = "stable",
    [string]$AppVersion = "2.6.0"
)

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

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Step "Validando pré-requisitos"
if (-not (Get-Command uv -ErrorAction SilentlyContinue)) {
    throw "uv não encontrado no PATH. Instale em https://docs.astral.sh/uv/."
}

Write-Step "Instalando dependências no venv (uv.lock)"
uv sync --frozen --no-default-groups --group dev
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao sincronizar as dependências com o uv."
}
Require-Path -Path $PythonExe -Description "Python do ambiente virtual"

& $PythonExe -m PyInstaller --version | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "PyInstaller não está disponível no ambiente virtual atual.";
}

Write-Step "Limpando artefatos anteriores"
Remove-Item -Path "build" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -Path "dist" -Recurse -Force -ErrorAction SilentlyContinue

Write-Step "Baixando runtime do MPV"
$mpvScriptArgs = @("scripts\download_mpv_runtime.py", "--output-dir", "build\mpv-runtime")
if ($MpvSource) {
    $mpvScriptArgs += @("--source-path", $MpvSource)
}
if ($MpvRuntimeArchive) {
    $mpvScriptArgs += @("--source-archive", $MpvRuntimeArchive)
}
& $PythonExe @mpvScriptArgs
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao baixar ou extrair o runtime do MPV."
}

Write-Step "Compilando o executor isolado de plugins"
& $PythonExe scripts/build_portable_plugin_runtime.py build --build-dir build/portable-view --staging build/portable-view-stage
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao compilar o executor isolado de plugins."
}

Write-Step "Gerando executável principal"
& $PythonExe scripts\build_optional_resources.py --output-dir "dist\optional-resources" --app-version $AppVersion
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao gerar os pacotes de recursos opcionais."
}
$PythonStableAbiDll = & $PythonExe -c "import pathlib, sys; print(pathlib.Path(sys.base_prefix) / 'python3.dll')"
Require-Path -Path $PythonStableAbiDll -Description "DLL da ABI estável do Python"
# The Windows wheel statically links PortAudio into _portaudiowpatch.pyd.
& $PythonExe -m PyInstaller --noconfirm --windowed --name KeyTune --hidden-import mpv --hidden-import _portaudiowpatch --copy-metadata pyaudiowpatch --hidden-import webbrowser --hidden-import sysconfig --hidden-import pydoc --hidden-import fileinput --hidden-import unittest --hidden-import timeit --hidden-import tomllib --collect-all mpv --collect-submodules mutagen --collect-submodules accessible_output2 --collect-data accessible_output2 --collect-submodules winrt --collect-submodules winrt.windows.media --collect-submodules winrt.windows.media.playback --collect-submodules winrt.windows.foundation --exclude-module ytmusicapi --exclude-module librosa --exclude-module numpy --exclude-module scipy --exclude-module numba --exclude-module av --add-binary "$PythonStableAbiDll;." --add-data "src\player\autodj\sounds;player\autodj\sounds" --add-data "src\player\interface_sounds\sounds;player\interface_sounds\sounds" --add-data "build\portable-view-stage\runtime-sha256.json;player\plugins" src/main.py
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao gerar o executável principal."
}
if (-not (Get-ChildItem -LiteralPath "dist\KeyTune\_internal" -Filter "_portaudiowpatch*.pyd" -File)) {
    throw "O executável não incluiu a extensão de monitoração WASAPI."
}
& $PythonExe scripts\validate_main_bundle.py dist\KeyTune
if ($LASTEXITCODE -ne 0) {
    throw "O executável principal incluiu dependências opcionais."
}

Write-Step "Empacotando e validando o executor isolado de plugins"
& $PythonExe scripts/build_portable_plugin_runtime.py bundle --staging build/portable-view-stage --bundle-dir dist/KeyTune
if ($LASTEXITCODE -ne 0) { throw "Falha ao empacotar o executor de plugins." }
& $PythonExe scripts/check_portable_plugin_runtime.py --bundle-dir dist/KeyTune
if ($LASTEXITCODE -ne 0) { throw "O executor empacotado de plugins não passou na validação." }

Write-Step "Validando controles de mídia do sistema no executável"
$smtcSmokeProcess = Start-Process `
    -FilePath (Resolve-Path "dist\KeyTune\KeyTune.exe") `
    -ArgumentList "--smtc-smoke-test" `
    -Wait `
    -PassThru `
    -WindowStyle Hidden
if ($smtcSmokeProcess.ExitCode -ne 0) {
    throw "O executável não conseguiu inicializar os controles de mídia do sistema."
}

Write-Step "Validando dependências opcionais do YouTube no executável"
$youtubeSmokeAppData = Join-Path (Resolve-Path "build") "youtube-resource-smoke"
$youtubeSmokeResourceDir = Join-Path $youtubeSmokeAppData "KeyTune\resources\youtube_music\youtube"
Expand-Archive -LiteralPath "dist\optional-resources\KeyTune-YouTubePython-win-x64.zip" -DestinationPath $youtubeSmokeResourceDir
$nodeSmokeResourceDir = Join-Path $youtubeSmokeAppData "KeyTune\resources\youtube_music\node"
Expand-Archive -LiteralPath "dist\optional-resources\KeyTune-NodeJS-win-x64.zip" -DestinationPath $nodeSmokeResourceDir
$youtubeJsSmokeResourceDir = Join-Path $youtubeSmokeAppData "KeyTune\resources\youtubejs"
Expand-Archive -LiteralPath "dist\optional-resources\KeyTune-YouTubeJS-win-x64.zip" -DestinationPath $youtubeJsSmokeResourceDir
$savedAppData = $env:APPDATA
try {
    $env:APPDATA = $youtubeSmokeAppData
    $youtubeSmokeProcess = Start-Process `
        -FilePath (Resolve-Path "dist\KeyTune\KeyTune.exe") `
        -ArgumentList "--youtube-dependencies-smoke-test" `
        -Wait `
        -PassThru `
        -WindowStyle Hidden
    if ($youtubeSmokeProcess.ExitCode -ne 0) {
        throw "As dependências opcionais do YouTube não puderam ser importadas."
    }
    $youtubeJsSmokeProcess = Start-Process `
        -FilePath (Resolve-Path "dist\KeyTune\KeyTune.exe") `
        -ArgumentList "--youtubejs-dependencies-smoke-test" `
        -Wait `
        -PassThru `
        -WindowStyle Hidden
    if ($youtubeJsSmokeProcess.ExitCode -ne 0) {
        throw "O Node.js ou o pacote YouTube.js não passou na validação do executável."
    }
} finally {
    $env:APPDATA = $savedAppData
}

Write-Step "Validando dependências opcionais do AutoDJ no executável"
$autodjSmokeAppData = Join-Path (Resolve-Path "build") "autodj-resource-smoke"
$autodjSmokeResourceDir = Join-Path $autodjSmokeAppData "KeyTune\resources\autodj"
Expand-Archive -LiteralPath "dist\optional-resources\KeyTune-AutoDJ-win-x64.zip" -DestinationPath $autodjSmokeResourceDir
$autodjSmokeResult = Join-Path $autodjSmokeAppData "autodj-result.json"
$autodjSmokeSample = (Resolve-Path "src\player\autodj\sounds\dj_record_swipe.wav").Path
$savedAppData = $env:APPDATA
try {
    $env:APPDATA = $autodjSmokeAppData
    $autodjSmokeProcess = Start-Process `
        -FilePath (Resolve-Path "dist\KeyTune\KeyTune.exe") `
        -ArgumentList @("--autodj-analyzer", "`"$autodjSmokeSample`"", "22050", "60", "`"$autodjSmokeResult`"") `
        -Wait `
        -PassThru `
        -WindowStyle Hidden
    if ($autodjSmokeProcess.ExitCode -ne 0) {
        throw "O processo isolado do AutoDJ falhou com o código $($autodjSmokeProcess.ExitCode)."
    }
    $autodjSmokePayload = Get-Content -LiteralPath $autodjSmokeResult -Raw | ConvertFrom-Json
    if (-not $autodjSmokePayload.ok) {
        throw "O processo isolado do AutoDJ não retornou uma análise válida."
    }
} finally {
    $env:APPDATA = $savedAppData
}

Write-Step "Baixando yt-dlp oficial ($YtDlpChannel)"
& $PythonExe scripts\download_yt_dlp_release.py --channel $YtDlpChannel --output-dir "dist\KeyTune"
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao baixar o yt-dlp oficial."
}

Write-Step "Compilando catálogos de tradução"
& $PythonExe scripts\i18n.py compile
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao compilar os catálogos de tradução."
}

Write-Step "Empacotando catálogos de tradução"
if (Test-Path "locale") {
    Copy-Item -Path "locale" -Destination "dist\KeyTune\locale" -Recurse -Force
}

Write-Step "Renderizando documentação de plugins em HTML (por idioma)"
foreach ($guide in Get-ChildItem -Path "docs" -Filter "plugins*.md") {
    & $PythonExe scripts\render_manual.py $guide.FullName ("dist\KeyTune\docs\" + $guide.BaseName + ".html")
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao renderizar documentação de plugins: $($guide.Name)."
    }
}

Write-Step "Renderizando manual em HTML (por idioma)"
& $PythonExe scripts\render_manual.py docs\manual.md dist\KeyTune\docs\manual.html
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao renderizar o manual em HTML."
}
foreach ($manual in Get-ChildItem -Path "docs" -Filter "manual.*.md" -ErrorAction SilentlyContinue) {
    & $PythonExe scripts\render_manual.py $manual.FullName ("dist\KeyTune\docs\" + $manual.BaseName + ".html")
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao renderizar o manual traduzido: $($manual.Name)."
    }
}

Write-Step "Empacotando o histórico de mudanças (por idioma)"
New-Item -ItemType Directory -Force "dist\KeyTune\docs\changelog" | Out-Null
Copy-Item -Path "docs\changelog\*.md" -Exclude "unreleased*" -Destination "dist\KeyTune\docs\changelog" -Force

Write-Step "Empacotando o manual em Markdown (a janela do manual lê estes arquivos)"
Copy-Item -Path "docs\manual.md", "docs\manual.*.md" -Exclude "manual.preview*" -Destination "dist\KeyTune\docs" -Force

Write-Step "Gerando créditos de bibliotecas e contribuidores (por idioma)"
& $PythonExe scripts\generate_credits.py --language pt_BR --language en --language es
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao gerar os créditos."
}

Write-Step "Renderizando créditos em HTML (por idioma)"
& $PythonExe scripts\render_manual.py docs\credits.md dist\KeyTune\docs\credits.html
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao renderizar os créditos em HTML."
}
foreach ($credit in Get-ChildItem -Path "docs" -Filter "credits.*.md" -ErrorAction SilentlyContinue) {
    & $PythonExe scripts\render_manual.py $credit.FullName ("dist\KeyTune\docs\" + $credit.BaseName + ".html")
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao renderizar os créditos traduzidos: $($credit.Name)."
    }
}

Write-Step "Copiando runtime do MPV"
$MpvRuntimeDir = "build\mpv-runtime"
$targetRoot = "dist\KeyTune\mpv"
New-Item -Path $targetRoot -ItemType Directory -Force | Out-Null
Copy-Item -Path "$MpvRuntimeDir\*" -Destination $targetRoot -Recurse -Force

# A libmpv importa funções do Vulkan 1.1+; um vulkan-1.dll antigo em System32 impede o carregamento (erro 127).
Require-Path -Path "third_party\vulkan-loader\vulkan-1.dll" -Description "Loader Vulkan empacotado"
Copy-Item -Path "third_party\vulkan-loader\vulkan-1.dll" -Destination $targetRoot -Force

$licenseDir = "dist\KeyTune\THIRD_PARTY_LICENSES"
New-Item -Path $licenseDir -ItemType Directory -Force | Out-Null
$possibleLicenseFiles = @(
    "$MpvRuntimeDir\LICENSE.txt",
    "$MpvRuntimeDir\COPYING.txt",
    "$MpvRuntimeDir\COPYING"
)

Copy-Item -Path "third_party\vulkan-loader\LICENSE.txt" -Destination (Join-Path $licenseDir "VULKAN-LOADER-LICENSE.txt") -Force

foreach ($file in $possibleLicenseFiles) {
    if (Test-Path $file) {
        Copy-Item -Path $file -Destination $licenseDir -Force
    }
}

Write-Step "Gerando o atualizador da versão portátil"
# distpath separado para o KeyTuneUpdater.exe não entrar na pasta que o Inno empacota.
& $PythonExe -m PyInstaller --noconfirm --onefile --windowed --name KeyTuneUpdater --distpath "build\portable-updater" --workpath "build\portable-updater-work" src/updater_main.py
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao gerar o atualizador da versão portátil."
}
$portableUpdater = "build\portable-updater\KeyTuneUpdater.exe"
Require-Path -Path $portableUpdater -Description "Atualizador da versão portátil"

Write-Step "Gerando o pacote portátil"
& (Join-Path $PSScriptRoot "package_portable_zip.ps1") -SourceDir "dist\KeyTune" -DestinationZip "dist\KeyTune-Portable.zip" -ExtraFile $portableUpdater
if (-not (Test-Path -LiteralPath "dist\KeyTune-Portable.zip")) {
    throw "Falha ao gerar o zip portátil."
}
if (-not (Test-Path -LiteralPath "dist\KeyTune-Portable.zip.sha256")) {
    throw "Falha ao gerar o checksum do zip portátil."
}

& $PythonExe scripts/check_portable_plugin_runtime.py --portable-zip dist/KeyTune-Portable.zip
if ($LASTEXITCODE -ne 0) { throw "O executor de plugins não passou na validação do ZIP portátil." }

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
} else {
    & $iscc "/DAppVersion=$AppVersion" "installer\keytune.iss"
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao compilar o instalador."
    }
    $setupPath = "dist\KeyTune-Setup.exe"
    $setupHash = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -Path "$setupPath.sha256" -Value "$setupHash  KeyTune-Setup.exe" -Encoding ascii
    Write-Step "Release local gerada com sucesso"
    Write-Host "Instalador: $setupPath"
    Write-Host "Checksum: $setupPath.sha256"
}
