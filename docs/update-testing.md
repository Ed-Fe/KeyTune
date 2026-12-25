# Testando o sistema de atualização

Este documento descreve um fluxo prático para validar a atualização automática no Windows sem depender do repositório principal.

## Objetivo do teste

Na preparação de uma release, confirme a versão e a data de publicação em `docs/changelog/<versão>.md` e em suas traduções `.en.md` e `.es.md`. O workflow usa o arquivo em português como corpo da release e publica as traduções como `release-notes.en.md` e `release-notes.es.md`.

Antes de distribuir o instalador, confirme em `dist/KeyTune/docs` a presença de `plugins.html`, `plugins.en.html` e `plugins.es.html`, além dos manuais. Abra cada manual e siga o link para a API sem conexão; confira também os links entre idiomas e o destino do rodapé. O instalador deve preservar esses arquivos na pasta `docs` da instalação.

Validar que a aplicação empacotada:

1. verifica uma release remota mais nova ao iniciar;
2. mostra as notas da release antes do download;
3. baixa o arquivo `KeyTune-Setup.exe` com barra de progresso;
4. executa o instalador em modo silencioso (`/VERYSILENT`), que fecha a aplicação, troca os arquivos e reinicia com a nova versão.

> Instalações per-machine (Arquivos de Programas) exigem elevação: o app dispara o instalador via UAC nesse caso. Instalações per-user atualizam sem prompt.

## Estratégia recomendada

Use um repositório de teste no GitHub, por exemplo `Ed-Fe/KeyTune-update-test`, para publicar releases sem interferir na release estável do projeto principal.

A build do app pode apontar para esse repositório por meio das variáveis de ambiente:

- `MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER`
- `MEDIA_PLAYER_UPDATE_REPOSITORY_NAME`

Se essas variáveis não estiverem definidas, o app continua usando `Ed-Fe/KeyTune`.

## Preparando uma build local

1. Confirme que Python 3.14 e `7-Zip` estão disponíveis na máquina, porque o build usa o Python 3.14 e o helper compartilhado do MPV descompacta o runtime.
2. Confirme que o ambiente virtual tem `PyInstaller` disponível e que Node.js 24 com npm está no `PATH`.
3. Gere a release local com o script:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_release.ps1
```

Por padrão, o build script baixa e descompacta o runtime do MPV, baixa o `yt-dlp.exe` oficial e gera separadamente os pacotes opcionais de Node.js, dependências Python do YouTube, YouTube.js e AutoDJ. Esses quatro pacotes não entram no instalador principal; a release os publica com checksums para download sob demanda. O build falha se NumPy, librosa, SciPy, Numba, llvmlite ou PyAV aparecerem em `dist/KeyTune/_internal`.

O build também exige Node.js com npm no PATH. Os manifestos dos pacotes devem usar a mesma versão de `APP_VERSION` em `src/player/constants.py` e da tag publicada.

Antes de publicar, valide em uma pasta de dados limpa: ativação e confirmação pelo teclado em Recursos adicionais, download dos quatro pacotes com seus checksums, reprodução pelo YouTube.js e análise de uma faixa pelo processo isolado do AutoDJ, que reutiliza o runtime Python do KeyTune. Repita a atualização de dependências: pacotes válidos com a mesma `resource_revision` não devem ser baixados novamente após atualizar somente o player; em especial, preserve o Node.js gerenciado já instalado. O yt-dlp continua consultando o canal selecionado. Confira também os anúncios de progresso com leitor de tela.

Se quiser fixar o runtime do MPV a uma pasta local ou a um arquivo `.7z`, passe `-MpvSource` ou `-MpvRuntimeArchive` para o build script. Para testar uma release local já com o canal nightly do yt-dlp, use:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_release.ps1 -YtDlpChannel nightly
```

Ao final, você terá (o instalador exige `ISCC.exe` do Inno Setup 6; instale por usuário com `winget install --id JRSoftware.InnoSetup --exact --scope user` ou por máquina com `choco install innosetup`):

- `dist\KeyTune-Setup.exe`
- `dist\KeyTune-Setup.exe.sha256`
- `dist\KeyTune-Portable.zip`
- `dist\KeyTune-Portable.zip.sha256`
- `dist\optional-resources\KeyTune-NodeJS-win-x64.zip` + `.sha256`
- `dist\optional-resources\KeyTune-YouTubePython-win-x64.zip` + `.sha256`
- `dist\optional-resources\KeyTune-YouTubeJS-win-x64.zip` + `.sha256`
- `dist\optional-resources\KeyTune-AutoDJ-win-x64.zip` + `.sha256`
- `KeyTune-windows.zip` + `.sha256` (build em pasta, usado para gerar o instalador)

Para fixar a versão exibida no instalador e em "Aplicativos e recursos", passe `-AppVersion`:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_release.ps1 -AppVersion 0.2.0
```

## Cenário recomendado de teste ponta a ponta

### Etapa A — preparar a versão antiga

1. Defina `APP_VERSION` para uma versão antiga, por exemplo `0.1.0`.
2. Gere a build local e extraia o conteúdo do ZIP em uma pasta limpa.
3. Essa será a instalação que vai procurar atualização.

### Etapa B — preparar a versão nova no repositório de teste

1. Faça bump de `APP_VERSION` para uma versão mais nova, por exemplo `0.2.0`.
2. Gere novamente a release local.
3. Crie uma release publicada no repositório de teste com tag `v0.2.0`.
4. Anexe os arquivos:
  - `KeyTune-Setup.exe`
  - `KeyTune-Setup.exe.sha256`
  - `KeyTune-Portable.zip`
  - `KeyTune-Portable.zip.sha256`
  - `release-notes.en.md` e `release-notes.es.md` (opcionais; sem eles o diálogo mostra o corpo da release, em português)
5. Escreva no corpo da release as notas/changelog que devem aparecer no diálogo antes do download.

### Etapa C — apontar a build antiga para o repositório de teste

Na máquina que vai executar a versão antiga, defina:

```powershell
  $env:MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER = "Ed-Fe"
  $env:MEDIA_PLAYER_UPDATE_REPOSITORY_NAME = "KeyTune-update-test"
```

Depois inicie `KeyTune.exe` a partir da pasta extraída da versão antiga.

## O que validar durante o teste

- Ao iniciar, a aplicação detecta a nova versão automaticamente.
- O diálogo mostra:
  - versão atual e nova versão;
  - nome do arquivo;
  - tamanho do download;
  - notas da release.
- Ao confirmar:
  - abre o diálogo de download;
  - a barra avança durante o download;
  - cancelar interrompe o processo sem corromper a instalação.
- Ao concluir:
  - o instalador silencioso fecha o player, troca os arquivos e reinicia;
  - a nova versão passa a ser a instalada;
  - a versão em "Aplicativos e recursos" reflete a nova release.

A versão portátil publica `KeyTune-Portable.zip` e `KeyTune-Portable.zip.sha256` junto do instalador. O zip traz o `KeyTuneUpdater.exe`. O instalador não leva esse executável.

Para testar a atualização portátil, use o mesmo repositório de teste e as mesmas variáveis:

```powershell
$env:MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER = "Ed-Fe"
$env:MEDIA_PLAYER_UPDATE_REPOSITORY_NAME = "KeyTune-update-test"
```

Extraia o `KeyTune-Portable.zip` da versão antiga (ele já vem com `portable.ini`) numa pasta vazia. Não use o setup. Coloque uma frase em `portable.ini` e um arquivo em `data`, para reconhecer os dois depois. Abra o `KeyTune.exe` dessa pasta e confirme em **Ajuda > Verificar atualizações**.

O que conferir:

- o download é o `KeyTune-Portable.zip`, e o `KeyTune-Setup.exe` não abre;
- a janela do atualizador aparece durante a troca e o leitor de tela anuncia o resultado;
- `portable.ini` e a pasta `data` continuam com o que você tinha colocado;
- o KeyTune abre de novo já na versão nova;
- `data/portable-update.log` descreve a troca.

Use uma cópia de teste para simular falhas.

- Publique um ZIP sem `KeyTune.exe`, com `Data` na raiz ou com nomes que só diferem nas maiúsculas. Gere o checksum de cada ZIP. O KeyTune deve rejeitar cada pacote com o player ainda aberto.
- Simule uma falha na extração depois que o player fecha. O atualizador deve tentar reabrir a versão antiga e registrar o erro em `data/portable-update.log`.
- Simule uma falha na troca seguida de um arquivo bloqueado durante a restauração. Confira se o atualizador ainda restaura os demais arquivos e se o erro e o log informam o caminho do backup em `data/portable-update-backup-*`. Use `Tab` para chegar a **Fechar** ou `Esc` para sair depois do erro.
- Abra a cópia portátil com a versão instalada em execução. Envie um arquivo com `--enqueue` para cada executável e confira se a mídia entra na instância correspondente. Repita com a pasta `data` sem permissão de escrita. Na abertura da cópia portátil, confira o aviso e o uso de `%APPDATA%\KeyTune`.
- Com outro player como padrão, confira **Adicionar à playlist do KeyTune** no menu de contexto de cada formato de áudio ou vídeo escolhido na instalação. Os registros por extensão se limitam aos formatos selecionados. Repita o teste após registrar e desregistrar pela seção **Associação de arquivos** nas Preferências da cópia portátil. O desregistro da cópia portátil deve preservar as associações da versão instalada.

## Versão em Rust

A versão em Rust (pasta `rust/`) tem o mesmo contrato de atualização do Python: o app baixa `KeyTune-Setup.exe` (instalado) ou `KeyTune-Portable.zip` (cópia com `portable.ini`), confere o `.sha256` e troca os arquivos. Não existe atualização sem checksum: uma release sem o `.sha256` do arquivo é ignorada. As variáveis `MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER` e `MEDIA_PLAYER_UPDATE_REPOSITORY_NAME` valem igual.

### A marca `KeyTune-Rust.txt`

Python e Rust publicam os mesmos nomes de arquivo, então o app em Rust só considera uma release que traga também o arquivo `KeyTune-Rust.txt`. Sem ele, a release é do Python e o KeyTune em Rust a ignora: assim ele nunca se troca por uma versão em Python. O app em Python não olha esse arquivo, e por isso consegue atualizar para a versão em Rust. O `release-rust.yml` e o `build_rust_release.ps1` já geram a marca; ao montar uma release de teste à mão, anexe-a.

### Gerar a release local

Precisa de Rust, Python 3.14, Node.js 24 com npm e, para o instalador, do `ISCC.exe` do Inno Setup 6 (o mesmo do Python).

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_rust_release.ps1
```

O script lê a versão de `rust/Cargo.toml` (`-AppVersion` só confere: o programa leva a versão compilada). Passe `-SkipInstaller` para parar no zip portátil, ou `-MpvSource`, `-MpvRuntimeArchive` e `-YtDlpChannel` como no build do Python. Os arquivos saem em `dist\rust`, para não pisar numa build do Python em `dist`:

- `dist\rust\KeyTune-Setup.exe` e `.sha256`
- `dist\rust\KeyTune-Portable.zip` e `.sha256`
- `dist\rust\KeyTune-Rust.txt`

A pasta de onde saem o instalador e o zip é `dist\KeyTune-Rust` (KeyTune.exe, mpv, locale, yt-dlp, Node.js, `youtubejs`, `docs`). O instalador é o `installer\keytune-rust.iss`: tem o mesmo `AppId` do Python, então instalar por cima de um KeyTune em Python atualiza no lugar, mantém as associações de arquivo e o registro de aplicativo padrão e remove o `_internal` antigo. Os dados (`%APPDATA%\KeyTune`) não são tocados; na primeira execução o KeyTune em Rust guarda uma cópia em `backup-python` dentro dessa pasta.

### O que o CI já confere sozinho

O fluxo `rust.yml` (a cada envio para `ft/migrarust`) compila o `installer\keytune-rust.iss` e roda `scripts\check_rust_installer.ps1` com as ações Install, Update (por cima do programa aberto), Uninstall e Portable: confere o registro de "Abrir com" e das associações, a troca dos arquivos, a pasta de dados intacta e o zip portátil (`cargo test -p keytune-update --test packaged_zip -- --ignored`). Ele também abre o programa e passa o teste de teclado e leitor de tela (`rust\tools\smoke_windows.py`). O que ele não faz é a atualização de um KeyTune em Python instalado para o Rust, pelo próprio app (passo 6 abaixo), nem ouvir com o NVDA.

### Testar a atualização

Use o repositório de teste, nunca o de verdade, e uma pasta de dados de teste (cópia portátil). Não rode o instalador na máquina de uso diário sem querer trocar o KeyTune de lá.

1. Compile duas versões (por exemplo `3.0.0` e `3.0.1`) e publique a nova no repositório de teste com os cinco arquivos: `KeyTune-Setup.exe`, `KeyTune-Portable.zip`, os dois `.sha256` e `KeyTune-Rust.txt`. Anexe `release-notes.en.md` e `release-notes.es.md` para ver as notas no idioma ativo.
2. Com as variáveis de ambiente apontando para o repositório de teste, abra a versão antiga. Cerca de dois segundos depois da abertura, o KeyTune procura sozinho; ou use **Ajuda > Verificar atualizações**. A janela mostra o resumo e as notas por tópicos: a árvore **Conteúdo** e o campo **Texto**.
3. Confirme com **Baixar e instalar**. A janela de download anuncia o progresso; `Esc` ou o botão de cancelar pede para parar, e o app responde "Cancelando..." até o download parar de fato.
4. Instalada: o instalador fecha o KeyTune, troca os arquivos e abre a versão nova. Portátil: aparece a janela "Atualizando KeyTune", que lê o andamento e o resultado, fecha sozinha ao terminar com sucesso e, em caso de erro, fica aberta até **Fechar**. O log é `data/portable-update.log`.
5. Falhas para simular: checksum errado (nada é instalado), release sem `.sha256` ou sem `KeyTune-Rust.txt` (não é oferecida), sem internet (mensagem de erro, o programa segue funcionando) e um zip portátil sem `KeyTune.exe` (rejeitado antes de fechar o player).
6. De Python para Rust: com um KeyTune em Python 2.x apontado para o repositório de teste, atualize para a release em Rust. Instalado, o `KeyTune-Setup.exe` assume a instalação; portátil, o atualizador do Python troca os arquivos e, no primeiro uso, o KeyTune em Rust apaga o `_internal` que sobrou. Em ambos os casos confira que as preferências, a sessão, as listas e a biblioteca continuam como estavam.

### Instância única e links

- Abrir um arquivo pelo Explorador com o KeyTune já aberto toca o arquivo na janela existente, sem puxar o foco para ela (a janela só pisca na barra de tarefas).
- **Adicionar à playlist do KeyTune** (o verbo `--enqueue` do menu de contexto) acrescenta ao fim da playlist, sem tocar, sem foco e sem trocar de aba.
- Abrir o `KeyTune.exe` de novo, sem arquivo, traz a janela que já existe de volta (da bandeja ou minimizada).
- Com o KeyTune listado como navegador, um link do YouTube toca no KeyTune e qualquer outro link segue para o navegador de antes, sem abrir o KeyTune. Se nenhum navegador aceitar o link, uma caixa de aviso explica.

## Canal alfa

Como publicar uma alfa ou uma estável está em [Publicar uma versão](releases.md). No repositório de teste, publique uma release normal e uma pré-release com número maior (por exemplo `v2.7.0` e `v2.7.1-alpha.1`), as duas com os mesmos arquivos, e confira:

- No canal **Estável**, o app oferece a `2.7.0` e nunca a pré-release, mesmo que ela seja a mais nova.
- Depois de escolher **Alfa (versões de teste)** em **Preferências > Geral > Atualizações**, o app avisa que as versões de teste podem ter erros; com **Não**, as preferências continuam abertas e o canal não muda.
- No canal alfa, o app oferece a `2.7.1-alpha.1`, e a janela da atualização diz que é uma versão alfa. Depois de instalar, **Ajuda > Sobre o KeyTune** mostra `2.7.1-alpha.1` e o aviso de atualização incompleta não aparece.
- Publique uma estável maior (`v2.7.1`): a alfa instalada recebe a estável.
- Volte ao canal **Estável** com uma alfa instalada: o app não oferece a estável mais antiga e diz que você está na versão mais recente.
- Instale do zero uma alfa: as preferências já abrem com o canal alfa.
- Os recursos adicionais (YouTube, AutoDJ) instalados numa alfa vêm da própria pré-release.

## Verificações extras úteis

- Testar com release sem notas para validar a mensagem padrão.
- Testar checksum inválido para confirmar bloqueio da instalação.
- Testar uma instalação per-machine para confirmar o prompt de UAC durante a atualização.
- Validar o registro de "Apps padrão": após instalar, abrir Configurações > Aplicativos > Aplicativos padrão e confirmar que o KeyTune aparece e pode ser associado às extensões.
- Conferir o log do Inno Setup (caminho mostrado quando `SetupLogging=yes`, normalmente em `%TEMP%`) caso a atualização falhe.
