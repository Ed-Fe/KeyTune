; Inno Setup script for the Rust version of KeyTune.
;
; It replaces installer\keytune.iss for the Rust release: same AppId, same
; file name (KeyTune-Setup.exe), same registry names and the same tasks, so
; installing it over a Python KeyTune upgrades it in place and keeps the file
; associations, the default-app registration and the user's data (which lives in
; %APPDATA%\KeyTune, outside the install folder). What changes is the payload:
; scripts\build_rust_release.ps1 assembles dist\KeyTune-Rust (KeyTune.exe, mpv,
; locale, yt-dlp, Node.js and YouTube.js, docs) instead of the PyInstaller folder.
;
; Builds KeyTune-Setup.exe from the folder dist\KeyTune-Rust.
; Supports BOTH installation scopes (the user chooses on the install dialog):
;   - per-user    -> {localappdata}\Programs\KeyTune  (no UAC)
;   - per-machine -> {autopf}\KeyTune (Program Files, requires admin)
; Registry roots use HKA (HKLM for all-users, HKCU for current-user) so the
; same script registers default-app Capabilities + file associations in either
; scope.
;
; Compile with: iscc installer\keytune-rust.iss
;   /DAppVersion=1.2.3   overrides the version (the release script passes the one in rust\Cargo.toml).
;   /DSourceDir=...      overrides the payload folder (default ..\dist\KeyTune-Rust).
;   /DOutputDir=...      overrides where KeyTune-Setup.exe is written (default ..\dist\rust, so a
;                        Python build in ..\dist is never overwritten).

#ifndef AppVersion
  #define AppVersion "3.0.0"
#endif

; /DAppVersionInfo=2.7.0.12 sets the four-number file version; the workflow passes
; it for alpha builds, whose AppVersion (2.7.0-alpha.12) is not a valid one.

#ifndef SourceDir
  #define SourceDir "..\dist\KeyTune-Rust"
#endif

#ifndef OutputDir
  #define OutputDir "..\dist\rust"
#endif

; The release keeps the strongest compression. The CI check that installs the setup on a runner
; passes /DSetupCompression=lzma2/fast: the same files, compiled in a fraction of the time.
#ifndef SetupCompression
  #define SetupCompression "lzma2/max"
#endif

#define AppName "KeyTune"
#define AppPublisher "Eduardo Ferreira"
#define AppExeName "KeyTune.exe"
#define AppId "{{A7F3C2E1-9B4D-4E6A-8C1F-2D5E7A9B3C4D}"
#define ProgId "KeyTune.MediaFile"
#define EnqueueVerb "KeyTune.enqueue"
; Keep in sync with link_handler_names() in src/player/link_router.py and in
; rust/crates/keytune-update/src/links.rs.
#define UrlProgId "KeyTuneURL"

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
#ifdef AppVersionInfo
VersionInfoVersion={#AppVersionInfo}
#endif
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExeName}
OutputDir={#OutputDir}
OutputBaseFilename=KeyTune-Setup
Compression={#SetupCompression}
SolidCompression=yes
WizardStyle=modern
; KeyTune.exe, mpv and Node.js are 64-bit only: a 32-bit Windows gets Setup's own message
; instead of an installed program that cannot start.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Show tree lines between the file-association category parents and their
; nested extensions on the "Select Additional Tasks" page.
ShowTasksTreeLines=yes
; Let the user pick the scope; default to the least-privilege (per-user) path.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
; During a silent in-app update, close a running KeyTune so files aren't locked.
CloseApplications=yes
RestartApplications=no
SetupLogging=yes

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

; User-visible installer strings, per language. Inno resolves {cm:Name} to the
; language the user selects on the first wizard page. Keep both lists in sync.
[CustomMessages]
brazilianportuguese.DesktopIcon=Criar um atalho na área de trabalho
english.DesktopIcon=Create a desktop shortcut
spanish.DesktopIcon=Crear un acceso directo en el escritorio
brazilianportuguese.AdditionalShortcuts=Atalhos adicionais:
english.AdditionalShortcuts=Additional shortcuts:
spanish.AdditionalShortcuts=Accesos directos adicionales:
brazilianportuguese.FileAssocGroup=Associações de arquivo (opcional):
english.FileAssocGroup=File associations (optional):
spanish.FileAssocGroup=Asociaciones de archivo (opcional):
brazilianportuguese.AssocVideoAll=Associar todos os arquivos de vídeo
english.AssocVideoAll=Associate all video files
spanish.AssocVideoAll=Asociar todos los archivos de video
brazilianportuguese.AssocAudioAll=Associar todos os arquivos de áudio
english.AssocAudioAll=Associate all audio files
spanish.AssocAudioAll=Asociar todos los archivos de audio
brazilianportuguese.AssocPlaylistAll=Associar todos os arquivos de playlist
english.AssocPlaylistAll=Associate all playlist files
spanish.AssocPlaylistAll=Asociar todos los archivos de lista de reproducción
brazilianportuguese.MediaFileType=Arquivo de mídia — {#AppName}
english.MediaFileType=Media file — {#AppName}
spanish.MediaFileType=Archivo multimedia — {#AppName}
brazilianportuguese.OpenWithApp=Abrir no {#AppName}
english.OpenWithApp=Open with {#AppName}
spanish.OpenWithApp=Abrir con {#AppName}
brazilianportuguese.EnqueueWithApp=Adicionar à playlist do {#AppName}
english.EnqueueWithApp=Add to {#AppName} playlist
spanish.EnqueueWithApp=Añadir a la lista de {#AppName}
brazilianportuguese.AppDescription=Reprodutor de mídia acessível, controlado por teclado.
english.AppDescription=Accessible, keyboard-driven media player.
spanish.AppDescription=Reproductor multimedia accesible, controlado por teclado.
brazilianportuguese.LinkGroup=Links da web (opcional):
english.LinkGroup=Web links (optional):
spanish.LinkGroup=Enlaces web (opcional):
brazilianportuguese.LinkHandler=Oferecer o {#AppName} como navegador, para abrir links do YouTube (os outros links seguem para o seu navegador)
english.LinkHandler=Offer {#AppName} as a browser, to open YouTube links (other links go on to your browser)
spanish.LinkHandler=Ofrecer {#AppName} como navegador, para abrir enlaces de YouTube (los demás enlaces siguen a tu navegador)
brazilianportuguese.UrlFileType=Link da web — {#AppName}
english.UrlFileType=Web link — {#AppName}
spanish.UrlFileType=Enlace web — {#AppName}
brazilianportuguese.UninstallShortcut=Desinstalar o {#AppName}
english.UninstallShortcut=Uninstall {#AppName}
spanish.UninstallShortcut=Desinstalar {#AppName}
brazilianportuguese.LaunchApp=Iniciar o {#AppName}
english.LaunchApp=Start {#AppName}
spanish.LaunchApp=Iniciar {#AppName}
brazilianportuguese.ReadManual=Ler o manual do {#AppName}
english.ReadManual=Read the {#AppName} manual
spanish.ReadManual=Leer el manual de {#AppName}

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:AdditionalShortcuts}"; Flags: unchecked

; File associations are opt-in: nothing is checked by default. Each category
; parent acts as a "select all" toggle for the extensions indented beneath it;
; the user can also pick individual extensions. This only registers KeyTune as
; a candidate handler — Windows still requires the user to confirm the default
; in Settings > Default apps.
; NOTE: these lists mirror VIDEO_EXTENSIONS + AUDIO_EXTENSIONS in
; rust/crates/keytune-core/src/constants.rs (+ .m3u/.m3u8). The tests in
; rust/crates/keytune-update/src/installer_script.rs fail when they drift.

Name: "assocvideo"; Description: "{cm:AssocVideoAll}"; GroupDescription: "{cm:FileAssocGroup}"; Flags: unchecked
Name: "assocvideo\mp4"; Description: ".mp4"; Flags: unchecked
Name: "assocvideo\m4v"; Description: ".m4v"; Flags: unchecked
Name: "assocvideo\mkv"; Description: ".mkv"; Flags: unchecked
Name: "assocvideo\avi"; Description: ".avi"; Flags: unchecked
Name: "assocvideo\mov"; Description: ".mov"; Flags: unchecked
Name: "assocvideo\webm"; Description: ".webm"; Flags: unchecked
Name: "assocvideo\flv"; Description: ".flv"; Flags: unchecked
Name: "assocvideo\wmv"; Description: ".wmv"; Flags: unchecked
Name: "assocvideo\mpg"; Description: ".mpg"; Flags: unchecked
Name: "assocvideo\mpeg"; Description: ".mpeg"; Flags: unchecked
Name: "assocvideo\3gp"; Description: ".3gp"; Flags: unchecked
Name: "assocvideo\ts"; Description: ".ts"; Flags: unchecked
Name: "assocvideo\m2ts"; Description: ".m2ts"; Flags: unchecked
Name: "assocvideo\mts"; Description: ".mts"; Flags: unchecked
Name: "assocvideo\ogv"; Description: ".ogv"; Flags: unchecked

Name: "assocaudio"; Description: "{cm:AssocAudioAll}"; GroupDescription: "{cm:FileAssocGroup}"; Flags: unchecked
Name: "assocaudio\mp3"; Description: ".mp3"; Flags: unchecked
Name: "assocaudio\wav"; Description: ".wav"; Flags: unchecked
Name: "assocaudio\flac"; Description: ".flac"; Flags: unchecked
Name: "assocaudio\aac"; Description: ".aac"; Flags: unchecked
Name: "assocaudio\ogg"; Description: ".ogg"; Flags: unchecked
Name: "assocaudio\oga"; Description: ".oga"; Flags: unchecked
Name: "assocaudio\m4a"; Description: ".m4a"; Flags: unchecked
Name: "assocaudio\opus"; Description: ".opus"; Flags: unchecked
Name: "assocaudio\wma"; Description: ".wma"; Flags: unchecked
Name: "assocaudio\aiff"; Description: ".aiff"; Flags: unchecked
Name: "assocaudio\aif"; Description: ".aif"; Flags: unchecked
Name: "assocaudio\ac3"; Description: ".ac3"; Flags: unchecked
Name: "assocaudio\mka"; Description: ".mka"; Flags: unchecked
Name: "assocaudio\wv"; Description: ".wv"; Flags: unchecked
Name: "assocaudio\ape"; Description: ".ape"; Flags: unchecked

Name: "assocplaylist"; Description: "{cm:AssocPlaylistAll}"; GroupDescription: "{cm:FileAssocGroup}"; Flags: unchecked
Name: "assocplaylist\m3u"; Description: ".m3u"; Flags: unchecked
Name: "assocplaylist\m3u8"; Description: ".m3u8"; Flags: unchecked

; Opt-in: lists KeyTune as a web browser for http/https. Windows has no way to
; hand an app only the YouTube links, so KeyTune receives every link once the
; user makes it the default in Settings > Default apps; keytune-update's links.rs
; plays the YouTube ones and passes the rest on to the previous browser.
Name: "linkhandler"; Description: "{cm:LinkHandler}"; GroupDescription: "{cm:LinkGroup}"; Flags: unchecked

[Files]
; The payload folder as scripts\build_rust_release.ps1 assembles it. Two things never go into
; an installation: a "data" folder (only a portable copy keeps its data beside the program) and
; portable.ini (it would turn the installed copy into a portable one).
Source: "{#SourceDir}\*"; Excludes: "\data\*,\portable.ini,\KeyTuneUpdater.exe,\KeyTune.exe,\yt-dlp.exe,\node.exe,\youtubejs\resolve.mjs,\mpv\*,\locale\en\LC_MESSAGES\keytune.mo,\locale\es\LC_MESSAGES\keytune.mo,\runtime-sha256.json,\portable_plugins\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion
; Explicit mandatory entries make compilation fail when a piece of the runtime is missing
; (they are left out of the wildcard above, so no file is copied twice).
Source: "{#SourceDir}\KeyTune.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\yt-dlp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\node.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\youtubejs\resolve.mjs"; DestDir: "{app}\youtubejs"; Flags: ignoreversion
Source: "{#SourceDir}\mpv\*"; DestDir: "{app}\mpv"; Flags: recursesubdirs createallsubdirs ignoreversion
Source: "{#SourceDir}\locale\en\LC_MESSAGES\keytune.mo"; DestDir: "{app}\locale\en\LC_MESSAGES"; Flags: ignoreversion
Source: "{#SourceDir}\locale\es\LC_MESSAGES\keytune.mo"; DestDir: "{app}\locale\es\LC_MESSAGES"; Flags: ignoreversion
; The runtime that draws the screens of portable plugins, as in the Python installer. The manifest
; beside KeyTune.exe is the one KeyTune trusts; the copy inside portable_plugins must be identical.
Source: "{#SourceDir}\runtime-sha256.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\portable_plugins\keytune-portable-view-launcher.exe"; DestDir: "{app}\portable_plugins"; Flags: ignoreversion
Source: "{#SourceDir}\portable_plugins\keytune-portable-view-worker.exe"; DestDir: "{app}\portable_plugins"; Flags: ignoreversion
Source: "{#SourceDir}\portable_plugins\runtime-sha256.json"; DestDir: "{app}\portable_plugins"; Flags: ignoreversion
Source: "{#SourceDir}\portable_plugins\QUICKJS-NG-LICENSE.txt"; DestDir: "{app}\portable_plugins"; Flags: ignoreversion

[InstallDelete]
; Installing over the Python version: its PyInstaller runtime and the plugin runner it bundled are
; no longer used. They live inside the install folder only; the user's data is in %APPDATA%\KeyTune.
Type: filesandordirs; Name: "{app}\_internal"
Type: filesandordirs; Name: "{app}\portable_plugins"
; The Python release also ships the manual, the credits and the plugin guides rendered as HTML, and
; the whole locale folder (.po files, the .pot). Everything of these two folders is installed again
; below; without this, an old manual.html would win over the new manual.md on the finish page, and
; in the manual window's "open in the browser" button.
Type: filesandordirs; Name: "{app}\docs"
Type: filesandordirs; Name: "{app}\locale"

[UninstallDelete]
; Folders that hold only what this installer put there (and what the program may add to them, such as
; a cache of YouTube.js): they go whole, so an uninstall does not leave a folder with strays behind.
Type: filesandordirs; Name: "{app}\youtubejs"
Type: filesandordirs; Name: "{app}\mpv"
Type: filesandordirs; Name: "{app}\portable_plugins"
Type: filesandordirs; Name: "{app}\docs"
Type: filesandordirs; Name: "{app}\locale"
Type: filesandordirs; Name: "{app}\THIRD_PARTY_LICENSES"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{group}\{cm:UninstallShortcut}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
; --- Install marker so the app knows it was installed (and in which scope). ---
Root: HKA; Subkey: "Software\{#AppName}"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\{#AppName}"; ValueType: string; ValueName: "InstallMode"; ValueData: "{code:GetInstallMode}"
Root: HKA; Subkey: "Software\{#AppName}"; ValueType: string; ValueName: "Version"; ValueData: "{#AppVersion}"

; --- ProgId used for the Open command and as the default handler. ---
Root: HKA; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:MediaFileType}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithApp}"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""
; Player: Explorer runs this verb once and appends every selected file after
; %1 (legacy static verbs cap the selection at 100 items). Document, the
; default for a command verb, would start one process per file.
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\enqueue"; Flags: deletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""

; --- Capabilities + RegisteredApplications root: always present so KeyTune is
;     a registered application; per-extension entries below are opt-in. ---
Root: HKA; Subkey: "Software\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"
Root: HKA; Subkey: "Software\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:AppDescription}"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "Software\{#AppName}\Capabilities"; Flags: uninsdeletevalue

; --- Web links (opt-in task "linkhandler"): the URL ProgId, a StartMenuInternet
;     client so Windows lists KeyTune among the browsers, and URLAssociations in
;     the Capabilities that RegisteredApplications already points to. ---
Root: HKA; Subkey: "Software\Classes\{#UrlProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:UrlFileType}"; Flags: uninsdeletekey; Tasks: linkhandler
Root: HKA; Subkey: "Software\Classes\{#UrlProgId}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: linkhandler
Root: HKA; Subkey: "Software\Classes\{#UrlProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: linkhandler
Root: HKA; Subkey: "Software\Classes\{#UrlProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}"; ValueType: string; ValueName: ""; ValueData: "{#AppName}"; Flags: uninsdeletekey; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"""; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:AppDescription}"; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#UrlProgId}"; Tasks: linkhandler
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#UrlProgId}"; Tasks: linkhandler
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#UrlProgId}"; Flags: uninsdeletevalue; Tasks: linkhandler
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#UrlProgId}"; Flags: uninsdeletevalue; Tasks: linkhandler

; --- Per-extension registration, gated by the opt-in [Tasks]. Each extension
;     adds an OpenWithProgids entry ("Open with" list) and a Capabilities
;     FileAssociation ("Default apps"). The OpenWithProgids entry is an empty
;     string value: with ValueType none Inno creates the key and no value, and
;     Windows lists nothing. ---
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mp4
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\m4v
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mkv
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\avi
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mov
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\webm
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\flv
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\wmv
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mpg
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mpeg
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\3gp
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\ts
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\m2ts
Root: HKA; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\mts
Root: HKA; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvideo\ogv
Root: HKA; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\mp3
Root: HKA; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\wav
Root: HKA; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\flac
Root: HKA; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\aac
Root: HKA; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\ogg
Root: HKA; Subkey: "Software\Classes\.oga\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\oga
Root: HKA; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\m4a
Root: HKA; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\opus
Root: HKA; Subkey: "Software\Classes\.wma\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\wma
Root: HKA; Subkey: "Software\Classes\.aiff\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\aiff
Root: HKA; Subkey: "Software\Classes\.aif\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\aif
Root: HKA; Subkey: "Software\Classes\.ac3\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\ac3
Root: HKA; Subkey: "Software\Classes\.mka\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\mka
Root: HKA; Subkey: "Software\Classes\.wv\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\wv
Root: HKA; Subkey: "Software\Classes\.ape\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocaudio\ape
Root: HKA; Subkey: "Software\Classes\.m3u\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocplaylist\m3u
Root: HKA; Subkey: "Software\Classes\.m3u8\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocplaylist\m3u8

; Media verbs available even when another player owns the extension's ProgID.
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mp4
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mp4
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mp4
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\m4v
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\m4v
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\m4v
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mkv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mkv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mkv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\avi
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\avi
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\avi
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mov
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mov
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mov
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\webm
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\webm
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\webm
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\flv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\flv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\flv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\wmv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\wmv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\wmv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mpg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mpg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mpg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mpeg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mpeg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mpeg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\3gp
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\3gp
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\3gp
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ts\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\m2ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\m2ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\m2ts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\mts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\mts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\mts
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocvideo\ogv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocvideo\ogv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocvideo\ogv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp3\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\mp3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp3\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\mp3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp3\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\mp3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wav\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\wav
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wav\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\wav
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wav\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\wav
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flac\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\flac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flac\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\flac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flac\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\flac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aac\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\aac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aac\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\aac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aac\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\aac
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\ogg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogg\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\ogg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogg\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\ogg
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.oga\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\oga
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.oga\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\oga
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.oga\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\oga
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4a\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\m4a
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4a\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\m4a
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4a\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\m4a
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.opus\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\opus
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.opus\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\opus
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.opus\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\opus
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wma\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\wma
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wma\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\wma
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wma\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\wma
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aiff\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\aiff
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aiff\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\aiff
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aiff\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\aiff
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aif\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\aif
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aif\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\aif
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.aif\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\aif
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ac3\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\ac3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ac3\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\ac3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ac3\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\ac3
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mka\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\mka
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mka\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\mka
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mka\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\mka
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\wv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wv\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\wv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wv\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\wv
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ape\shell\{#EnqueueVerb}"; ValueType: string; ValueName: ""; ValueData: "{cm:EnqueueWithApp}"; Flags: uninsdeletekey; Tasks: assocaudio\ape
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ape\shell\{#EnqueueVerb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: assocaudio\ape
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ape\shell\{#EnqueueVerb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --enqueue ""%1"""; Tasks: assocaudio\ape

Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "{#ProgId}"; Tasks: assocvideo\mp4
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "{#ProgId}"; Tasks: assocvideo\m4v
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "{#ProgId}"; Tasks: assocvideo\mkv
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "{#ProgId}"; Tasks: assocvideo\avi
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "{#ProgId}"; Tasks: assocvideo\mov
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "{#ProgId}"; Tasks: assocvideo\webm
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "{#ProgId}"; Tasks: assocvideo\flv
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "{#ProgId}"; Tasks: assocvideo\wmv
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "{#ProgId}"; Tasks: assocvideo\mpg
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "{#ProgId}"; Tasks: assocvideo\mpeg
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "{#ProgId}"; Tasks: assocvideo\3gp
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "{#ProgId}"; Tasks: assocvideo\ts
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "{#ProgId}"; Tasks: assocvideo\m2ts
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mts"; ValueData: "{#ProgId}"; Tasks: assocvideo\mts
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogv"; ValueData: "{#ProgId}"; Tasks: assocvideo\ogv
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "{#ProgId}"; Tasks: assocaudio\mp3
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "{#ProgId}"; Tasks: assocaudio\wav
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "{#ProgId}"; Tasks: assocaudio\flac
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "{#ProgId}"; Tasks: assocaudio\aac
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "{#ProgId}"; Tasks: assocaudio\ogg
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".oga"; ValueData: "{#ProgId}"; Tasks: assocaudio\oga
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "{#ProgId}"; Tasks: assocaudio\m4a
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "{#ProgId}"; Tasks: assocaudio\opus
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wma"; ValueData: "{#ProgId}"; Tasks: assocaudio\wma
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aiff"; ValueData: "{#ProgId}"; Tasks: assocaudio\aiff
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aif"; ValueData: "{#ProgId}"; Tasks: assocaudio\aif
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ac3"; ValueData: "{#ProgId}"; Tasks: assocaudio\ac3
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mka"; ValueData: "{#ProgId}"; Tasks: assocaudio\mka
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wv"; ValueData: "{#ProgId}"; Tasks: assocaudio\wv
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ape"; ValueData: "{#ProgId}"; Tasks: assocaudio\ape
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "{#ProgId}"; Tasks: assocplaylist\m3u
Root: HKA; Subkey: "Software\{#AppName}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "{#ProgId}"; Tasks: assocplaylist\m3u8

[Run]
; Finished-page checkboxes for normal (interactive) installs.
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent
Filename: "{code:GetManualPath}"; Description: "{cm:ReadManual}"; Flags: postinstall shellexec skipifsilent unchecked; Check: ManualExists
; Silent in-app update path: relaunch with the original user token when Inno
; Setup has one, so user data is not first created by the elevated installer.
Filename: "{app}\{#AppExeName}"; Flags: nowait skipifnotsilent runasoriginaluser; Check: ShouldLaunchAfterSilentInstall

[Code]
function ShouldLaunchAfterSilentInstall(): Boolean;
var
  I: Integer;
begin
  Result := True;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/KEYTUNE_NOLAUNCH') = 0 then
    begin
      Result := False;
      Exit;
    end;
end;

function GetInstallMode(Param: string): string;
begin
  if IsAdminInstallMode then
    Result := 'machine'
  else
    Result := 'user';
end;

{ The manual is shipped as Markdown by the Rust release; a rendered HTML next to it wins. }
function GetManualPath(Param: string): string;
var
  Suffix, Folder: string;
begin
  Folder := ExpandConstant('{app}\docs\');
  if ActiveLanguage = 'english' then
    Suffix := '.en'
  else if ActiveLanguage = 'spanish' then
    Suffix := '.es'
  else
    Suffix := '';

  Result := Folder + 'manual' + Suffix + '.html';
  if not FileExists(Result) then
    Result := Folder + 'manual.html';
  if not FileExists(Result) then
    Result := Folder + 'manual' + Suffix + '.md';
  if not FileExists(Result) then
    Result := Folder + 'manual.md';
end;

function ManualExists(): Boolean;
begin
  Result := FileExists(GetManualPath(''));
end;
