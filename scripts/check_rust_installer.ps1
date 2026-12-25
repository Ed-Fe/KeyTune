param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("Compile", "Install", "Update", "Uninstall", "Portable")]
    [string]$Action,
    # A pasta do programa montada: a mesma que o instalador empacota (dist\KeyTune-Rust).
    [string]$Package = "",
    # Compile: onde sai o KeyTune-Setup.exe. Portable: onde sai o KeyTune-Portable.zip.
    [string]$OutputDir = "",
    # O KeyTune-Setup.exe já compilado (Install e Update).
    [string]$Setup = "",
    # O KeyTuneUpdater.exe que entra no zip portátil (Portable).
    [string]$Updater = "",
    # Sem valor, usa a versão de rust\Cargo.toml.
    [string]$Version = "",
    # Só o teste do GitHub usa uma compressão mais rápida; a release usa a do .iss.
    [string]$Compression = "lzma2/fast",
    [string]$WorkDir = ""
)

# Compila o instalador da versão em Rust e confere, num Windows descartável do GitHub Actions, o que
# um instalador de verdade faria: instalar em silêncio, registrar as associações, atualizar por cima
# com o programa aberto (o mesmo caminho da atualização de dentro do KeyTune), desinstalar e limpar.
# Também confere o zip portátil. Não publica nada.
#
# Instalar, atualizar e desinstalar mexem no registro e em arquivos do usuário: por isso só rodam
# quando GITHUB_ACTIONS é "true". Nunca rode essas ações no seu computador.
#
# Cada falha sai como erro do GitHub (aparece no resumo da execução) e para o script.

$ErrorActionPreference = "Stop"

# O mesmo AppId do instalador do Python (installer\keytune.iss): é ele que faz instalar por cima atualizar.
$AppIdKey = "{A7F3C2E1-9B4D-4E6A-8C1F-2D5E7A9B3C4D}_is1"
$ProgId = "KeyTune.MediaFile"
$UrlProgId = "KeyTuneURL"
$EnqueueVerb = "KeyTune.enqueue"
$UninstallRoot = "Software\Microsoft\Windows\CurrentVersion\Uninstall"
# O que o instalador deixa de fora da instalação, mesmo estando na pasta do programa.
$NotInstalled = @("portable.ini", "KeyTuneUpdater.exe")
# As extensões escolhidas no teste: uma de vídeo, uma de áudio e uma de playlist. Uma de vídeo fica de fora.
$TaskNames = "assocvideo\mp4,assocaudio\mp3,assocplaylist\m3u,linkhandler"

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

# Escreve o erro como anotação do GitHub e para.
function Stop-Check {
    param([string]$Title, [string]$Message)
    $text = $Message.Replace("%", "%25").Replace("`r", "").Replace("`n", "%0A")
    Write-Host "::error title=$Title::$text"
    throw "${Title}: $Message"
}

function Assert-Check {
    param([bool]$Condition, [string]$Title, [string]$Message)
    if (-not $Condition) {
        Stop-Check $Title $Message
    }
}

function Assert-DisposableMachine {
    if ($env:GITHUB_ACTIONS -ne "true" -or -not $env:RUNNER_TEMP) {
        throw "Este teste instala e desinstala o KeyTune: só roda no Windows descartável do GitHub Actions, nunca no seu computador."
    }
}

function Get-CargoVersion {
    param([string]$RepoRoot)
    $manifest = Get-Content -LiteralPath (Join-Path $RepoRoot "rust\Cargo.toml") -Raw
    $found = [regex]::Match($manifest, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $found.Success) {
        throw "Não achei a versão em rust\Cargo.toml."
    }
    return $found.Groups[1].Value
}

# 3.1.0-alpha.12 vira 3.1.0.12; uma estável (3.1.0) fica 3.1.0.0. Igual a build_rust_release.ps1.
function Get-FourNumberVersion {
    param([string]$Text)
    $found = [regex]::Match($Text, '^(\d+\.\d+\.\d+)(?:-alpha\.(\d+))?$')
    if (-not $found.Success) {
        return ""
    }
    $build = if ($found.Groups[2].Success) { $found.Groups[2].Value } else { "0" }
    return "$($found.Groups[1].Value).$build"
}

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Find-Iscc {
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )
    return $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}

function Get-WorkDirectory {
    if ($WorkDir) {
        return $WorkDir
    }
    return Join-Path $env:RUNNER_TEMP "keytune-installer-check"
}

function Read-State {
    $path = Join-Path (Get-WorkDirectory) "state.json"
    Assert-Check (Test-Path -LiteralPath $path) "Instalador" "Falta o estado da instalação de teste ($path). O passo que instala não rodou."
    return Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
}

function Write-State {
    param($State)
    $folder = Get-WorkDirectory
    New-Item -ItemType Directory -Force $folder | Out-Null
    Set-Content -LiteralPath (Join-Path $folder "state.json") -Value ($State | ConvertTo-Json) -Encoding ascii
}

# O JSON do programa não pode ter BOM: o Set-Content do Windows PowerShell 5.1 poria um.
function Write-Utf8File {
    param([string]$Path, [string]$Text)
    New-Item -ItemType Directory -Force (Split-Path -Parent $Path) | Out-Null
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

# --- Registro (a instalação é só do usuário: HKA vira HKCU) ---

function Get-UserValue {
    param([string]$Key, [string]$Name)
    $handle = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    if ($null -eq $handle) {
        return $null
    }
    try {
        return $handle.GetValue($Name)
    } finally {
        $handle.Close()
    }
}

function Test-UserKey {
    param([string]$Key)
    $handle = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    if ($null -eq $handle) {
        return $false
    }
    $handle.Close()
    return $true
}

function Test-UserValueName {
    param([string]$Key, [string]$Name)
    $handle = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    if ($null -eq $handle) {
        return $false
    }
    try {
        return @($handle.GetValueNames()) -contains $Name
    } finally {
        $handle.Close()
    }
}

# Os valores que o instalador grava, com o que a atualização e o Windows esperam ler.
function Get-ExpectedRegistry {
    param([string]$InstallDir, [string]$Version)
    $exe = Join-Path $InstallDir "KeyTune.exe"
    $open = "`"$exe`" `"%1`""
    $enqueue = "`"$exe`" --enqueue `"%1`""
    $rows = @(
        # A marca que o atualizador lê (install.rs: read_install_info).
        @("Software\KeyTune", "InstallDir", $InstallDir),
        @("Software\KeyTune", "InstallMode", "user"),
        @("Software\KeyTune", "Version", $Version),
        @("Software\Classes\$ProgId\DefaultIcon", "", "$exe,0"),
        @("Software\Classes\$ProgId\shell\open\command", "", $open),
        @("Software\Classes\$ProgId\shell\$EnqueueVerb", "MultiSelectModel", "Player"),
        @("Software\Classes\$ProgId\shell\$EnqueueVerb\command", "", $enqueue),
        @("Software\KeyTune\Capabilities", "ApplicationName", "KeyTune"),
        @("Software\RegisteredApplications", "KeyTune", "Software\KeyTune\Capabilities"),
        # As extensões escolhidas: vídeo, áudio e playlist.
        @("Software\KeyTune\Capabilities\FileAssociations", ".mp4", $ProgId),
        @("Software\KeyTune\Capabilities\FileAssociations", ".mp3", $ProgId),
        @("Software\KeyTune\Capabilities\FileAssociations", ".m3u", $ProgId),
        @("Software\Classes\SystemFileAssociations\.mp4\shell\$EnqueueVerb\command", "", $enqueue),
        @("Software\Classes\SystemFileAssociations\.mp3\shell\$EnqueueVerb\command", "", $enqueue),
        # Os links da web (a tarefa linkhandler).
        @("Software\Classes\$UrlProgId\shell\open\command", "", $open),
        @("Software\Clients\StartMenuInternet\KeyTune\Capabilities\URLAssociations", "http", $UrlProgId),
        @("Software\Clients\StartMenuInternet\KeyTune\Capabilities\URLAssociations", "https", $UrlProgId),
        @("Software\KeyTune\Capabilities\URLAssociations", "http", $UrlProgId),
        # O registro do Windows para "Aplicativos e recursos".
        @("$UninstallRoot\$AppIdKey", "DisplayName", "KeyTune"),
        @("$UninstallRoot\$AppIdKey", "DisplayVersion", $Version),
        @("$UninstallRoot\$AppIdKey", "InstallLocation", "$InstallDir\"),
        @("$UninstallRoot\$AppIdKey", "Publisher", "Eduardo Ferreira")
    )
    return $rows
}

# Chaves e valores que só existem se uma tarefa foi escolhida, e que têm de sumir na desinstalação.
function Get-RegistryKeysOfTheInstall {
    return @(
        "Software\KeyTune",
        "Software\Classes\$ProgId",
        "Software\Classes\$UrlProgId",
        "Software\Clients\StartMenuInternet\KeyTune",
        "Software\Classes\SystemFileAssociations\.mp4\shell\$EnqueueVerb",
        "Software\Classes\SystemFileAssociations\.mp3\shell\$EnqueueVerb",
        "$UninstallRoot\$AppIdKey"
    )
}

function Get-RegistryValueNamesOfTheInstall {
    return @(
        @("Software\RegisteredApplications", "KeyTune"),
        @("Software\Classes\.mp4\OpenWithProgids", $ProgId),
        @("Software\Classes\.mp3\OpenWithProgids", $ProgId),
        @("Software\Classes\.m3u\OpenWithProgids", $ProgId)
    )
}

function Assert-RegistryOfTheInstall {
    param([string]$InstallDir, [string]$Version)
    foreach ($row in Get-ExpectedRegistry $InstallDir $Version) {
        $key, $name, $expected = $row
        $actual = Get-UserValue $key $name
        $label = if ($name) { "$key ($name)" } else { "$key (valor padrão)" }
        Assert-Check ($null -ne $actual) "Registro" "Falta no registro do usuário: $label"
        # O Inno grava InstallLocation com uma barra no fim; o resto é igual ao esperado.
        if ($name -eq "InstallLocation") {
            $actual = "$actual".TrimEnd("\")
            $expected = "$expected".TrimEnd("\")
        }
        Assert-Check ($actual -eq $expected) "Registro" "$label está com '$actual'; devia estar com '$expected'."
    }
    # O texto do tipo de arquivo muda com o idioma do Windows; só precisa existir.
    Assert-Check (-not [string]::IsNullOrWhiteSpace((Get-UserValue "Software\Classes\$ProgId" ""))) "Registro" "O tipo de arquivo $ProgId ficou sem nome."
    Assert-Check (-not [string]::IsNullOrWhiteSpace((Get-UserValue "Software\KeyTune\Capabilities" "ApplicationDescription"))) "Registro" "Software\KeyTune\Capabilities ficou sem descrição."
    foreach ($extension in ".mp4", ".mp3", ".m3u") {
        Assert-Check (Test-UserValueName "Software\Classes\$extension\OpenWithProgids" $ProgId) "Registro" "$extension não ganhou o 'Abrir com' do KeyTune."
    }
    Assert-Check (Test-UserValueName "Software\Classes\$UrlProgId" "URL Protocol") "Registro" "$UrlProgId não é um protocolo de URL."
    # Só o que foi escolhido: o .mkv não foi, e o verbo antigo "enqueue" é apagado na instalação.
    Assert-Check (-not (Test-UserValueName "Software\Classes\.mkv\OpenWithProgids" $ProgId)) "Registro" ".mkv foi registrado sem ser escolhido."
    Assert-Check ($null -eq (Get-UserValue "Software\KeyTune\Capabilities\FileAssociations" ".mkv")) "Registro" ".mkv entrou nas associações sem ser escolhido."
    Assert-Check (-not (Test-UserKey "Software\Classes\SystemFileAssociations\.mkv\shell\$EnqueueVerb")) "Registro" ".mkv ganhou o verbo da playlist sem ser escolhido."
    Assert-Check (-not (Test-UserKey "Software\Classes\$ProgId\shell\enqueue")) "Registro" "O verbo antigo 'enqueue' devia ser apagado na instalação."
}

# --- Arquivos ---

function Get-RelativeFiles {
    param([string]$Root)
    # Os filhos herdam o texto do caminho recebido; por isso o início é cortado desse mesmo texto
    # (o Resolve-Path pode devolver o nome curto 8.3 e desalinhar o corte).
    $base = [System.IO.Path]::GetFullPath($Root).TrimEnd("\")
    $names = @{}
    foreach ($file in Get-ChildItem -LiteralPath $base -Recurse -File -Force) {
        $names[$file.FullName.Substring($base.Length + 1)] = $file.Length
    }
    return $names
}

# Cada arquivo do pacote está na instalação, com o mesmo tamanho; e a instalação não tem nada além disso.
function Assert-InstalledFiles {
    param([string]$Package, [string]$InstallDir)
    $expected = Get-RelativeFiles $Package
    $installed = Get-RelativeFiles $InstallDir
    $missing = @()
    $different = @()
    foreach ($name in $expected.Keys) {
        $skip = ($NotInstalled -contains $name) -or $name.StartsWith("data\", [System.StringComparison]::OrdinalIgnoreCase)
        if ($skip) {
            Assert-Check (-not $installed.ContainsKey($name)) "Arquivos" "$name não pode ir para uma instalação (é só da versão portátil)."
            continue
        }
        if (-not $installed.ContainsKey($name)) {
            $missing += $name
        } elseif ($installed[$name] -ne $expected[$name]) {
            $different += $name
        }
    }
    Assert-Check ($missing.Count -eq 0) "Arquivos" ("Faltam na instalação: " + (($missing | Select-Object -First 20) -join ", ") + $(if ($missing.Count -gt 20) { " (e mais $($missing.Count - 20))" } else { "" }))
    Assert-Check ($different.Count -eq 0) "Arquivos" ("Com tamanho diferente do pacote: " + (($different | Select-Object -First 20) -join ", "))
    $extra = @($installed.Keys | Where-Object { -not $expected.ContainsKey($_) -and $_ -notmatch '^unins\d+\.' })
    Assert-Check ($extra.Count -eq 0) "Arquivos" ("A instalação tem arquivos que não são do pacote: " + (($extra | Select-Object -First 20) -join ", "))
    # Os programas e o manifesto de confiança dos plugins: byte a byte.
    foreach ($name in "KeyTune.exe", "yt-dlp.exe", "node.exe", "runtime-sha256.json", "portable_plugins\keytune-portable-view-launcher.exe", "portable_plugins\keytune-portable-view-worker.exe") {
        Assert-Check (Test-Path -LiteralPath (Join-Path $InstallDir $name) -PathType Leaf) "Arquivos" "Falta $name na instalação."
        Assert-Check ((Get-Sha256 (Join-Path $InstallDir $name)) -eq (Get-Sha256 (Join-Path $Package $name))) "Arquivos" "$name foi instalado diferente do pacote."
    }
    foreach ($name in "youtubejs\resolve.mjs", "youtubejs\node_modules", "locale\en\LC_MESSAGES\keytune.mo", "locale\es\LC_MESSAGES\keytune.mo", "docs\manual.md", "portable_plugins\runtime-sha256.json", "portable_plugins\QUICKJS-NG-LICENSE.txt", "mpv", "unins000.exe", "unins000.dat") {
        Assert-Check (Test-Path -LiteralPath (Join-Path $InstallDir $name)) "Arquivos" "Falta $name na instalação."
    }
    Assert-Check ($null -ne (Get-ChildItem -LiteralPath (Join-Path $InstallDir "mpv") -Filter "*mpv*.dll" -File | Select-Object -First 1)) "Arquivos" "A pasta mpv da instalação não tem a libmpv."
    foreach ($name in "portable.ini", "data", "KeyTuneUpdater.exe", "_internal") {
        Assert-Check (-not (Test-Path -LiteralPath (Join-Path $InstallDir $name))) "Arquivos" "A instalação não pode ter '$name'."
    }
}

# Igual a Assert-RuntimeInPlace de stage_rust_plugin_runtime.ps1: as duas cópias do manifesto e os SHA-256.
function Assert-PluginRuntime {
    param([string]$Folder)
    $anchor = Join-Path $Folder "runtime-sha256.json"
    $directory = Join-Path $Folder "portable_plugins"
    Assert-Check ((Get-Sha256 $anchor) -eq (Get-Sha256 (Join-Path $directory "runtime-sha256.json"))) "Plugins" "O manifesto ao lado do KeyTune.exe é diferente do de portable_plugins."
    $manifest = Get-Content -LiteralPath $anchor -Raw | ConvertFrom-Json
    foreach ($name in "keytune-portable-view-launcher.exe", "keytune-portable-view-worker.exe") {
        $wanted = $manifest.files.$name
        Assert-Check (-not [string]::IsNullOrEmpty($wanted)) "Plugins" "O manifesto não lista $name."
        Assert-Check ((Get-Sha256 (Join-Path $directory $name)) -eq $wanted.ToLowerInvariant()) "Plugins" "O SHA-256 de $name não confere com o manifesto."
    }
}

# --- Processos ---

function Get-InstalledProcesses {
    param([string]$InstallDir)
    $exe = Join-Path $InstallDir "KeyTune.exe"
    return @(Get-Process -Name "KeyTune" -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -eq $exe } catch { $false }
    })
}

function Stop-InstalledProcesses {
    param([string]$InstallDir)
    foreach ($process in Get-InstalledProcesses $InstallDir) {
        try {
            Stop-Process -Id $process.Id -Force -ErrorAction Stop
            $null = $process.WaitForExit(15000)
        } catch {
            Write-Host "Não consegui encerrar o processo $($process.Id): $_"
        }
    }
}

# Abre o programa instalado como o Windows abriria, só que com os dados numa pasta de teste, para
# não depender do perfil do runner nem abrir a tela de boas-vindas.
function Start-Installed {
    param([string]$InstallDir, [string]$Data)
    # As mesmas variáveis do teste com o teclado (tools\smoke_windows.py): dados numa pasta de teste,
    # a fala e as teclas escritas na saída, idioma em português. O instalador herda estas variáveis
    # e o programa que ele reabre na atualização também.
    $env:KEYTUNE_PORTABLE_DIR = $Data
    $env:KEYTUNE_PRINT_SPEECH = "1"
    $env:KEYTUNE_PRINT_KEYS = "1"
    $env:LANGUAGE = "pt_BR"
    $log = Join-Path (Get-WorkDirectory) ("programa-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
    $process = Start-Process -FilePath (Join-Path $InstallDir "KeyTune.exe") -WorkingDirectory $InstallDir -PassThru `
        -RedirectStandardOutput "$log.txt" -RedirectStandardError "$log.erro.txt"
    # Sem tocar no Handle, o ExitCode pode vir vazio.
    $null = $process.Handle
    return $process
}

# O que o programa disse na saída (a fala que o leitor de tela leria), para o registro do GitHub.
function Show-ProgramOutput {
    param([string]$Title)
    foreach ($file in Get-ChildItem -LiteralPath (Get-WorkDirectory) -Filter "programa-*.txt" -ErrorAction SilentlyContinue) {
        $lines = @(Get-Content -LiteralPath $file.FullName -Tail 8 -ErrorAction SilentlyContinue)
        if ($lines.Count -gt 0) {
            Write-Host "---- $Title ($($file.Name)) ----"
            $lines | ForEach-Object { Write-Host $_ }
        }
    }
}

function Assert-StaysAlive {
    param($Process, [int]$Seconds, [string]$What)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        Assert-Check (-not $Process.HasExited) "Programa" "$What fechou sozinho com o código $($Process.ExitCode), antes de $Seconds segundos."
        Start-Sleep -Milliseconds 500
    }
}

function Wait-ForProcessOtherThan {
    param([string]$InstallDir, [int[]]$OldIds, [int]$Seconds)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $found = Get-InstalledProcesses $InstallDir | Where-Object { $OldIds -notcontains $_.Id } | Select-Object -First 1
        if ($found) {
            return $found
        }
        Start-Sleep -Milliseconds 500
    }
    return $null
}

# Roda o Setup ou o desinstalador e espera. Devolve o código de saída.
function Invoke-Installer {
    param([string]$Path, [string[]]$Arguments, [string]$What, [int]$TimeoutSeconds = 900)
    $process = Start-Process -FilePath $Path -ArgumentList $Arguments -PassThru
    # Sem tocar no Handle, o ExitCode pode vir vazio quando não se usa -Wait.
    $null = $process.Handle
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        try { $process.Kill() } catch { }
        Stop-Check "Instalador" "$What não terminou em $TimeoutSeconds segundos (pode estar esperando uma janela)."
    }
    return $process.ExitCode
}

function Show-LogTail {
    param([string]$Log)
    if (Test-Path -LiteralPath $Log) {
        Write-Host "---- fim do registro do instalador ($Log) ----"
        Get-Content -LiteralPath $Log -Tail 60 | ForEach-Object { Write-Host $_ }
        Write-Host "----"
    } else {
        Write-Host "O instalador não gravou o registro $Log."
    }
}

# A pasta onde o KeyTune instalado guardaria os dados de verdade. O teste nunca a usa, mas confere
# que instalar, atualizar e desinstalar não mexem nela (os dados do usuário ficam).
function Get-UserDataMarker {
    return Join-Path $env:APPDATA "KeyTune\keytune-ci-marker.txt"
}

# --- Ações ---

function Invoke-Compile {
    param([string]$RepoRoot)
    Assert-Check (Test-Path -LiteralPath $Package -PathType Container) "Compilação" "A pasta do programa não existe: $Package"
    $iscc = Find-Iscc
    Assert-Check (-not [string]::IsNullOrEmpty($iscc)) "Compilação" "ISCC.exe do Inno Setup 6 não foi encontrado. Instale com: choco install innosetup -y"
    if (-not $Version) {
        $Version = Get-CargoVersion $RepoRoot
    }
    $output = [System.IO.Path]::GetFullPath($OutputDir)
    $source = (Resolve-Path -LiteralPath $Package).Path
    New-Item -ItemType Directory -Force $output | Out-Null
    $arguments = @("/DAppVersion=$Version", "/DSourceDir=$source", "/DOutputDir=$output", "/DSetupCompression=$Compression")
    $numeric = Get-FourNumberVersion $Version
    if ($numeric) {
        $arguments += "/DAppVersionInfo=$numeric"
    }
    Write-Step "Compilando installer\keytune-rust.iss ($Version, $Compression)"
    & $iscc @arguments (Join-Path $RepoRoot "installer\keytune-rust.iss")
    Assert-Check ($LASTEXITCODE -eq 0) "Compilação" "O ISCC falhou com o código $LASTEXITCODE. A causa está acima, no registro do compilador."
    $setupPath = Join-Path $output "KeyTune-Setup.exe"
    Assert-Check (Test-Path -LiteralPath $setupPath -PathType Leaf) "Compilação" "O ISCC terminou, mas não gerou $setupPath."
    $size = (Get-Item -LiteralPath $setupPath).Length
    Assert-Check ($size -gt 10MB) "Compilação" "O KeyTune-Setup.exe tem só $size bytes: o pacote não entrou."
    Set-Content -LiteralPath "$setupPath.sha256" -Value "$(Get-Sha256 $setupPath)  KeyTune-Setup.exe" -Encoding ascii
    Write-Host ("Instalador: {0} ({1:N0} MB)" -f $setupPath, ($size / 1MB))
}

function Invoke-Install {
    param([string]$RepoRoot)
    Assert-DisposableMachine
    if (-not $Version) {
        $Version = Get-CargoVersion $RepoRoot
    }
    $setupPath = (Resolve-Path -LiteralPath $Setup).Path
    $work = Get-WorkDirectory
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $work | Out-Null
    # Com espaço no caminho, para o teste pegar um problema de aspas.
    $installDir = Join-Path $work "KeyTune instalado"
    $smoke = Join-Path $work "dados do teste"
    Write-Utf8File (Join-Path $smoke "data\settings.json") '{"welcome_screen_completed": true}'
    Write-Utf8File (Get-UserDataMarker) "Os dados do usuário não podem ser tocados pelo instalador."
    Write-State @{ install_dir = $installDir; setup = $setupPath; smoke = $smoke; version = $Version }

    Write-Step "Instalando em silêncio em $installDir"
    $log = Join-Path $work "instalacao.log"
    $arguments = @(
        "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/CURRENTUSER", "/KEYTUNE_NOLAUNCH",
        ('/DIR="' + $installDir + '"'), ('/LOG="' + $log + '"'), ('/TASKS="' + $TaskNames + '"')
    )
    $code = Invoke-Installer $setupPath $arguments "A instalação"
    if ($code -ne 0) {
        Show-LogTail $log
        Stop-Check "Instalador" "A instalação silenciosa terminou com o código $code."
    }

    Write-Step "Conferindo os arquivos instalados"
    Assert-InstalledFiles $Package $installDir
    Assert-PluginRuntime $installDir
    Write-Step "Conferindo o registro do usuário"
    Assert-RegistryOfTheInstall $installDir $Version
    $shortcuts = Join-Path ([Environment]::GetFolderPath("Programs")) "KeyTune"
    Assert-Check (Test-Path -LiteralPath (Join-Path $shortcuts "KeyTune.lnk")) "Atalhos" "Falta o atalho KeyTune no menu Iniciar."
    Assert-Check (@(Get-ChildItem -LiteralPath $shortcuts -Filter "*.lnk").Count -eq 2) "Atalhos" "O menu Iniciar devia ter o KeyTune e o atalho para desinstalar."
    Assert-Check (Test-Path -LiteralPath (Get-UserDataMarker)) "Dados" "A instalação apagou os dados do usuário."

    Write-Step "Conferindo que /KEYTUNE_NOLAUNCH não abre o programa"
    Start-Sleep -Seconds 3
    Assert-Check ((Get-InstalledProcesses $installDir).Count -eq 0) "Instalador" "O instalador abriu o KeyTune mesmo com /KEYTUNE_NOLAUNCH."

    Write-Step "Abrindo o programa instalado por alguns segundos"
    $process = Start-Installed $installDir $smoke
    try {
        Assert-StaysAlive $process 10 "O KeyTune instalado"
        Show-ProgramOutput "o KeyTune instalado"
    } finally {
        Stop-InstalledProcesses $installDir
    }
    Write-Host "Instalação conferida."
}

# O caminho da atualização de dentro do KeyTune: o Setup com as opções de install.rs, sem /DIR e
# sem /CURRENTUSER, por cima de uma instalação com o programa aberto.
function Invoke-Update {
    param([string]$RepoRoot)
    Assert-DisposableMachine
    $state = Read-State
    $installDir = $state.install_dir
    $smoke = $state.smoke
    $work = Get-WorkDirectory
    try {
        Write-Step "Abrindo o programa instalado, que a atualização vai precisar fechar"
        $running = Start-Installed $installDir $smoke
        Assert-StaysAlive $running 6 "O KeyTune instalado"
        $oldIds = @($running.Id)

        Write-Step "Simulando as sobras de uma versão em Python e um arquivo perdido"
        # Nomes que o pacote de verdade não tem, para a conferência não confundir com arquivo legítimo
        # (o manual em HTML, por exemplo, vai no pacote).
        $stale = @(
            "_internal\base_library.zip", "_internal\python314.dll", "portable_plugins\python.exe",
            "docs\sobra-da-versao-em-python.html", "locale\keytune.pot", "locale\en\LC_MESSAGES\keytune.po"
        )
        foreach ($name in $stale) {
            Write-Utf8File (Join-Path $installDir $name) "sobra da versão em Python"
        }
        Remove-Item -LiteralPath (Join-Path $installDir "youtubejs\resolve.mjs") -Force

        Write-Step "Rodando o Setup como o KeyTune roda na atualização"
        $log = Join-Path $work "atualizacao.log"
        $arguments = @("/VERYSILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL", ('/LOG="' + $log + '"'))
        $code = Invoke-Installer $state.setup $arguments "A atualização"
        if ($code -ne 0) {
            Show-LogTail $log
            Stop-Check "Atualização" "O Setup silencioso terminou com o código $code, com o KeyTune aberto."
        }

        Write-Step "Conferindo o que a atualização fez"
        $left = @(Get-InstalledProcesses $installDir | Where-Object { $oldIds -contains $_.Id })
        Assert-Check ($left.Count -eq 0) "Atualização" "O instalador não fechou o KeyTune que estava aberto (CloseApplications). Processo: $($oldIds -join ', ')."
        $new = Wait-ForProcessOtherThan $installDir $oldIds 40
        if ($null -eq $new) {
            Show-LogTail $log
            Stop-Check "Atualização" "O instalador não abriu o KeyTune de novo ao terminar (a linha [Run] com skipifnotsilent)."
        }
        Assert-StaysAlive $new 6 "O KeyTune aberto pelo instalador"
        Show-ProgramOutput "o KeyTune reaberto pela atualização"
        Assert-Check (Test-Path -LiteralPath (Join-Path $installDir "youtubejs\resolve.mjs")) "Atualização" "A atualização não repôs youtubejs\resolve.mjs."
        foreach ($name in $stale) {
            Assert-Check (-not (Test-Path -LiteralPath (Join-Path $installDir $name))) "Atualização" "A sobra da versão em Python continua na instalação: $name"
        }
        Assert-Check (-not (Test-Path -LiteralPath (Join-Path $installDir "_internal"))) "Atualização" "A pasta _internal do Python continua na instalação."
        Assert-InstalledFiles $Package $installDir
        Assert-PluginRuntime $installDir
        Assert-RegistryOfTheInstall $installDir $state.version
        # Atualizou no mesmo lugar: a mesma chave de desinstalação e nenhum segundo desinstalador.
        Assert-Check (-not (Test-Path -LiteralPath (Join-Path $installDir "unins001.exe"))) "Atualização" "A atualização criou um segundo desinstalador (unins001.exe): instalou como se fosse outro programa."
        Assert-Check (Test-Path -LiteralPath (Get-UserDataMarker)) "Dados" "A atualização apagou os dados do usuário."
    } finally {
        Stop-InstalledProcesses $installDir
    }
    Write-Host "Atualização por cima conferida."
}

function Invoke-Uninstall {
    param([string]$RepoRoot)
    Assert-DisposableMachine
    $state = Read-State
    $installDir = $state.install_dir
    Stop-InstalledProcesses $installDir
    $uninstaller = Join-Path $installDir "unins000.exe"
    Assert-Check (Test-Path -LiteralPath $uninstaller) "Desinstalação" "Falta o desinstalador: $uninstaller"

    Write-Step "Desinstalando em silêncio"
    $log = Join-Path (Get-WorkDirectory) "desinstalacao.log"
    $code = Invoke-Installer $uninstaller @("/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", ('/LOG="' + $log + '"')) "A desinstalação"
    if ($code -ne 0) {
        Show-LogTail $log
        Stop-Check "Desinstalação" "O desinstalador terminou com o código $code."
    }
    # O desinstalador do Inno se copia para a pasta temporária e a segunda parte pode terminar depois
    # que o primeiro processo sai: espera o fim de verdade.
    $deadline = (Get-Date).AddSeconds(120)
    while ((Get-Date) -lt $deadline -and (Test-Path -LiteralPath $uninstaller)) {
        Start-Sleep -Milliseconds 500
    }
    Assert-Check (-not (Test-Path -LiteralPath $uninstaller)) "Desinstalação" "O desinstalador continua na pasta depois de 120 segundos."

    Write-Step "Conferindo a limpeza"
    if (Test-Path -LiteralPath $installDir) {
        $leftover = @(Get-ChildItem -LiteralPath $installDir -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($installDir.Length + 1) })
        Assert-Check ($leftover.Count -eq 0) "Desinstalação" ("Sobraram arquivos na pasta da instalação: " + (($leftover | Select-Object -First 20) -join ", "))
    }
    foreach ($key in Get-RegistryKeysOfTheInstall) {
        Assert-Check (-not (Test-UserKey $key)) "Desinstalação" "A chave do registro continua lá: HKCU\$key"
    }
    foreach ($row in Get-RegistryValueNamesOfTheInstall) {
        $key, $name = $row
        Assert-Check (-not (Test-UserValueName $key $name)) "Desinstalação" "O valor do registro continua lá: HKCU\$key ($name)"
    }
    $shortcuts = Join-Path ([Environment]::GetFolderPath("Programs")) "KeyTune"
    Assert-Check (-not (Test-Path -LiteralPath $shortcuts)) "Desinstalação" "A pasta de atalhos do menu Iniciar continua lá: $shortcuts"
    # Os dados do usuário e os de teste ficam: desinstalar o programa não apaga as músicas e as preferências.
    Assert-Check (Test-Path -LiteralPath (Get-UserDataMarker)) "Dados" "A desinstalação apagou os dados do usuário."
    Assert-Check (Test-Path -LiteralPath (Join-Path $state.smoke "data\settings.json")) "Dados" "A desinstalação apagou a pasta de dados do teste."
    Remove-Item -LiteralPath (Get-UserDataMarker) -Force -ErrorAction SilentlyContinue
    Write-Host "Desinstalação conferida."
}

function Invoke-Portable {
    param([string]$RepoRoot)
    Assert-Check (Test-Path -LiteralPath $Package -PathType Container) "Zip portátil" "A pasta do programa não existe: $Package"
    Assert-Check ($Updater -and (Test-Path -LiteralPath $Updater -PathType Leaf)) "Zip portátil" "Falta o KeyTuneUpdater.exe para o zip: '$Updater'"
    $output = [System.IO.Path]::GetFullPath($OutputDir)
    New-Item -ItemType Directory -Force $output | Out-Null
    $zip = Join-Path $output "KeyTune-Portable.zip"

    Write-Step "Montando o zip portátil como a release monta"
    & (Join-Path $RepoRoot "scripts\package_portable_zip.ps1") -SourceDir $Package -DestinationZip $zip -ExtraFile $Updater
    Assert-Check (Test-Path -LiteralPath $zip -PathType Leaf) "Zip portátil" "O zip não foi gerado: $zip"

    Write-Step "Conferindo o checksum do zip"
    $checksum = "$zip.sha256"
    Assert-Check (Test-Path -LiteralPath $checksum -PathType Leaf) "Zip portátil" "Falta o arquivo de checksum: $checksum"
    $line = (Get-Content -LiteralPath $checksum -Raw).Trim()
    Assert-Check ($line -eq "$(Get-Sha256 $zip)  KeyTune-Portable.zip") "Zip portátil" "O .sha256 não tem o formato '<hash>  KeyTune-Portable.zip' do hash do zip: $line"

    Write-Step "Conferindo o conteúdo do zip"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entries = @($archive.Entries | ForEach-Object { $_.FullName })
    } finally {
        $archive.Dispose()
    }
    Assert-Check (@($entries | Where-Object { $_.Contains("\") }).Count -eq 0) "Zip portátil" "O zip tem nomes com barra invertida; o atualizador espera o formato do zip (barra normal)."
    $required = @(
        "KeyTune.exe", "KeyTuneUpdater.exe", "portable.ini", "yt-dlp.exe", "node.exe", "youtubejs/resolve.mjs",
        "runtime-sha256.json", "portable_plugins/keytune-portable-view-launcher.exe",
        "portable_plugins/keytune-portable-view-worker.exe", "portable_plugins/runtime-sha256.json",
        "portable_plugins/QUICKJS-NG-LICENSE.txt", "locale/en/LC_MESSAGES/keytune.mo", "locale/es/LC_MESSAGES/keytune.mo",
        "docs/manual.md"
    )
    foreach ($name in $required) {
        Assert-Check (@($entries | Where-Object { $_ -eq $name }).Count -eq 1) "Zip portátil" "O zip portátil devia ter $name uma vez."
    }
    Assert-Check (@($entries | Where-Object { $_ -like "mpv/*" }).Count -gt 0) "Zip portátil" "O zip portátil não tem a pasta mpv."
    foreach ($forbidden in "data", "_internal") {
        Assert-Check (@($entries | Where-Object { $_ -eq $forbidden -or $_.StartsWith("$forbidden/") }).Count -eq 0) "Zip portátil" "O zip portátil não pode ter '$forbidden'."
    }

    Write-Step "Tirando o zip numa pasta de teste para conferir o runtime dos plugins"
    $extract = Join-Path $output "extraido"
    Remove-Item -LiteralPath $extract -Recurse -Force -ErrorAction SilentlyContinue
    [System.IO.Compression.ZipFile]::ExtractToDirectory($zip, $extract)
    Assert-PluginRuntime $extract
    Assert-Check ((Get-Sha256 (Join-Path $extract "KeyTuneUpdater.exe")) -eq (Get-Sha256 $Updater)) "Zip portátil" "O KeyTuneUpdater.exe do zip não é o que foi compilado."
    Assert-Check ((Get-Sha256 (Join-Path $extract "KeyTune.exe")) -eq (Get-Sha256 (Join-Path $Package "KeyTune.exe"))) "Zip portátil" "O KeyTune.exe do zip não é o do pacote."
    Remove-Item -LiteralPath $extract -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Zip portátil conferido: $zip"
}

# Quando o arquivo é carregado com ". script" (para testar as funções), nada roda.
if ($MyInvocation.InvocationName -ne ".") {
    $repoRoot = Split-Path -Parent $PSScriptRoot
    switch ($Action) {
        "Compile" { Invoke-Compile $repoRoot }
        "Install" { Invoke-Install $repoRoot }
        "Update" { Invoke-Update $repoRoot }
        "Uninstall" { Invoke-Uninstall $repoRoot }
        "Portable" { Invoke-Portable $repoRoot }
    }
}
