# Plugins do KeyTune 2

Idiomas: [Português](plugins.md) · [English](plugins.en.md) · [Español](plugins.es.md). Veja também o [manual do usuário](manual.md). Estes guias são incluídos em HTML na pasta `docs` do player.

O KeyTune 2 possui uma API pública baseada em capacidades, descoberta por manifesto, gerenciamento acessível, pacotes verificáveis e um marketplace que pode ser mantido inteiramente por pull requests no GitHub.


## Plugins portáteis no Windows e no Android

No Windows, abra o **Gerenciador de plugins**, escolha **Abrir marketplace** e instale o pacote. De volta à lista de instalados, selecione a versão portátil e use **Abrir plugin**. Os plugins Python legados permanecem separados no Windows.

No Android, toque na aba **Plugins** para abrir um plugin instalado. Use **Gerenciar plugins** nessa mesma aba para entrar no catálogo ou instalar um pacote.

No Windows, o instalador e o ZIP portátil já trazem o runtime. Para rodar pelo código-fonte, instale CMake e as ferramentas C++ x64 do Visual Studio (MSVC). Na raiz do repositório, rode `uv sync` e depois `uv run python scripts/build_portable_plugin_runtime.py develop`. Abra normalmente com `uv run keytune`. Refaça o runtime quando o código nativo ou a versão do QuickJS mudarem; não precisa empacotar o aplicativo.

Os dois apps aceitam o mesmo pacote JavaScript que declara `ui.view` para abrir uma tela nativa. Opcionalmente, o plugin pode pedir `playback.read`: você decide ao abrir a tela se deseja compartilhar título, artista e estado da reprodução. Não há acesso à rede, a arquivos ou ao controle do player nesse formato. Instalar um pacote não executa seu código.

## Criando um plugin

Um pacote `.ktplugin` é um ZIP com `keytune-plugin.json` na raiz:

```json
{
  "id": "org.exemplo.meu-plugin",
  "name": "Meu plugin",
  "version": "1.0.0",
  "api_version": "3.0",
  "minimum_keytune_version": "2.0.0",
  "entrypoint": "plugin:Plugin",
  "author": "Exemplo",
  "description": "Uma integração de exemplo.",
  "license": "MIT",
  "isolation": "process",
  "permissions": ["playback.read", "notifications", "ui.menu"]
}
```

O objeto indicado por `entrypoint` recebe a API no construtor. Pode implementar `on_start()`, `on_event(nome, dados)` e `on_stop()`. A API estável 2.x fornece estado/controle de reprodução, acesso às playlists já carregadas, biblioteca inteligente, YouTube Music, resolução pelo yt-dlp, análise AutoDJ, rede, armazenamento de configurações, notificações e contribuições de menu, aba e tela. Cada chamada exige a permissão correspondente.

Um exemplo instalável e mantido junto ao player está em `examples/plugins/now-playing`. Ele demonstra menus, duas telas, leitura do estado de reprodução, biblioteca e configurações privadas. Gere o pacote com `python scripts/package_example_plugin.py`; o resultado é `examples/plugins/now-playing/now-playing-example-2.0.0.ktplugin`.

```python
class Plugin:
    def __init__(self, api):
        self.api = api

    def on_start(self):
        self.api.ui.add_menu_action("announce", "Anunciar faixa", self.announce)

    def announce(self):
        state = self.api.playback.state()
        self.api.notifications.show(state.get("media_path") or "Nada em reprodução")
```

No modo `process`, `ui.add_menu_action` aceita o mesmo callback da API normal; o host guarda apenas o id e envia `ui.action` ao worker, que executa o callback dentro do processo isolado. Sem callback, o plugin pode tratar `on_event("ui.action", {"id": ...})`. Fábricas wxPython de abas/telas são exclusivas do modo `in_process`; o exemplo usa esse modo justamente para demonstrá-las.

Plugins com telas ricas podem optar por `in_process`; só esse modo recebe fábricas wxPython para abas e telas. Ele executa dentro do KeyTune e deve ser reservado a código plenamente confiável. No modo padrão `process`, uma falha comum fica separada do player, variáveis de ambiente sensíveis não são herdadas e a comunicação com recursos internos usa a API versionada. O plugin continua sendo Python normal: pode usar arquivos, rede, subprocessos e bibliotecas diretamente. Portanto, o processo separado **não é uma sandbox de segurança contra código não confiável**.

## Permissões

As permissões disponíveis são `playback.read`, `playback.control`, `library.read`, `library.write`, `youtube_music.read`, `youtube_music.write`, `yt_dlp`, `autodj.analyze`, `network`, `filesystem.read`, `filesystem.write`, `clipboard`, `notifications`, `ui.menu`, `ui.tab`, `ui.view` e `settings`. Antes de instalar ou atualizar, o KeyTune mostra os dados do manifesto, as permissões e o modo de isolamento. A confirmação instala e ativa o plugin com as permissões apresentadas.

## Referência da API 3.0

| Método | Permissão | Resultado |
| --- | --- | --- |
| `playback.state()` | `playback.read` | mídia, posição, volume, velocidade, pitch e estado |
| `playback.control(action)` | `playback.control` | executa `play_pause`, `stop`, `next` ou `previous` |
| `library.playlists()` / `library.active_playlist()` | `library.read` | abas carregadas, itens, rótulos e seleção atual |
| `library.search(query, limit)` | `library.read` | registros da biblioteca inteligente |
| `library.add_to_playlist(paths, playlist_index=...)` | `library.write` | quantidade adicionada |
| `youtube_music.account()` | `youtube_music.read` | conexão e nome da conta, nunca cookies |
| `youtube_music.search(query, scope=...)` | `youtube_music.read` | resultados normalizados do serviço do player |
| `youtube_music.playlists(limit=...)` | `youtube_music.read` | playlists da conta conectada |
| `youtube_music.playlist(id)` | `youtube_music.read` | conteúdo normalizado de uma playlist |
| `youtube_music.rate`, `youtube_music.create_playlist`, `youtube_music.add_tracks` | `youtube_music.write` | alterações explícitas na conta conectada |
| `media.resolve(path, use_account_auth=False)` | `yt_dlp` | URL reproduzível e metadados; cabeçalhos/cookies não são expostos |
| `media.info(path, ...)` | `yt_dlp` | metadados, formatos ou entradas de playlist extraídos pelo yt-dlp gerenciado |
| `media.download(path, destino, ...)` | `yt_dlp` + `filesystem.write` | caminhos finais dos arquivos baixados |
| `media.analyze(path, use_account_auth=False)` | `autodj.analyze` | BPM, grade de batidas, confiança, energia e tonalidade |
| `http.request(...)` | `network` | resposta HTTP limitada a 2 MB |
| `files.read_text(path, ...)` | `filesystem.read` | texto externo limitado a 2 MB |
| `files.write_text(path, text, ...)` | `filesystem.write` | gravação de texto externo limitada a 2 MB |
| `clipboard.read_text()` / `clipboard.write_text(text)` | `clipboard` | leitura ou escrita de texto na área de transferência |
| `storage.get` / `storage.set` | `settings` | JSON privado e atômico por plugin |
| `notifications.show(message)` | `notifications` | anúncio pelo mecanismo acessível do KeyTune |
| `ui.add_menu_action`, `ui.add_tab`, `ui.add_view` | `ui.*` | contribuição de interface |

Chamadas são síncronas. Plugins `in_process` não devem executar rede, yt-dlp ou análise na thread da interface; use uma thread de trabalho e devolva atualizações de UI pela integração do wxPython. Plugins isolados já fazem RPC a partir do processo separado. `api.storage.directory`, `files.read_text()`, `files.write_text()` e `http.request()` são conveniências estáveis, não obrigações: o plugin pode usar `pathlib`, `requests`, sockets e outras bibliotecas Python normalmente. Valores retornados pela API são objetos JSON e não expõem instâncias internas mutáveis do player.

Eventos estáveis iniciais são `playback.media_changed` (caminho, título, artista e índice da playlist), `tab.changed` (índice) e `ui.action` (id de uma ação registrada por plugin isolado). O `on_start()` ocorre depois da restauração da sessão, portanto as playlists consultadas nesse ponto já correspondem à interface carregada.

### Biblioteca carregada e YouTube Music

`library.playlists()` consulta exatamente as playlists e pastas abertas no momento, inclusive itens e rótulos visíveis. `library.search()` usa o banco da Biblioteca inteligente e devolve uma lista vazia quando ela está desativada. A API de YouTube Music reutiliza a sessão e os serviços do KeyTune: o plugin nunca recebe cookies, arquivos de autenticação ou cabeçalhos sensíveis. Avaliar mídia, criar playlists e adicionar faixas exigem a permissão de escrita separada `youtube_music.write`.

### yt-dlp e AutoDJ online

O KeyTune distribui e gerencia o **executável oficial do yt-dlp**, não mantém necessariamente o pacote Python `yt_dlp` importado dentro do processo. Por isso a API não entrega o objeto interno `YoutubeDL`: isso acoplaria plugins a uma dependência opcional e permitiria contornar a validação de opções. Em vez disso, `media.info()` e `media.download()` são fachadas estáveis sobre o mesmo executável e os runtimes JavaScript já usados pelo player. O padrão é anônimo; `use_account_auth=True` reutiliza internamente a autenticação protegida e exige também `youtube_music.read`, sem expor cookies ao plugin.

Um plugin downloader pode, portanto, reutilizar o yt-dlp nativo do KeyTune sem empacotar outra cópia:

```python
info = api.media.info("https://www.youtube.com/watch?v=...")
files = api.media.download(
    "https://www.youtube.com/watch?v=...",
    r"C:\Users\usuario\Videos",
    format_selector="best[ext=mp4]/best",
)
```

Downloads exigem simultaneamente `yt_dlp` e `filesystem.write`. A API aceita seletor de formato, modelo de nome sem componentes de pasta, playlist e limite de itens; argumentos de linha de comando arbitrários não são aceitos. O seletor padrão prefere um MP4 progressivo para não depender de um `ffmpeg.exe` externo. Seletores que combinam vídeo e áudio separados só funcionarão quando um executável FFmpeg compatível estiver disponível.

`media.resolve()` continua sendo a opção apropriada quando o plugin só precisa de uma URL reproduzível. `media.analyze()` aceita arquivo local, URL ou referência do YouTube Music e também é anônimo por padrão; conteúdo privado exige `use_account_auth=True` e `youtube_music.read`. Para conteúdo online, o KeyTune resolve a mídia, encaminha internamente somente os cabeçalhos necessários, baixa no máximo 120 MB para uma pasta temporária, decodifica os formatos do YouTube com os codecs FFmpeg empacotados pelo **PyAV** e analisa com **librosa 0.11**. O resultado remoto fica sete dias no cache; o arquivo temporário é removido imediatamente. A análise é limitada aos primeiros 15 minutos para manter uso previsível de memória e CPU.

O librosa fornece rastreamento de batidas, envelope de ataques, RMS e cromagrama. PyAV evita depender de um `ffmpeg.exe` externo e oferece wheels para o build do Windows. Se um formato ainda não puder ser decodificado, a análise falha de modo isolado e a reprodução comum continua funcionando.

## Marketplace no GitHub

O repositório comunitário `keytune-plugins` mantém `catalog.json` com `schema_version: 1` e uma lista `plugins`. Cada entrada contém `id`, `name`, `version`, `description`, `author`, `homepage`, `download_url` HTTPS, `sha256` e `verified`. Autores:

1. publicam o `.ktplugin` em uma GitHub Release;
2. calculam SHA-256 do arquivo final;
3. abrem uma pull request adicionando/atualizando uma entrada;
4. passam pela validação automática de schema, ids únicos, HTTPS, checksum, manifesto e compatibilidade;
5. recebem o selo `verified` somente após revisão humana da procedência.

O cliente baixa o catálogo fora da thread da interface, limita seu tamanho, exige HTTPS inclusive após redirecionamentos, limita pacotes e arquivos extraídos, bloqueia *zip slip* e nomes perigosos no Windows, confere SHA-256, id e versão e instala transacionalmente. Depois de validar o pacote, mostra os dados e permissões reais do manifesto antes de permitir a instalação e ativação. O selo `verified` aparece nessa confirmação.

## Compatibilidade

O SDK novo usa `api_version: "3.0"`. O primeiro número de `api_version` é a fronteira incompatível. Novos métodos e eventos em versões menores serão aditivos. APIs só serão removidas em uma versão principal, após aviso de depreciação. Plugins devem ignorar eventos e campos desconhecidos. Dados privados ficam em uma pasta por id e nunca devem depender da estrutura interna do player.

## Diagnóstico e distribuição

Falhas são registradas separadamente em `plugin-logs/<id>.log`. O pacote instalado fica em `plugins/<id>` e o estado/consentimento em `plugins/registry.json`. Não inclua segredos no manifesto ou pacote. Releases devem ser imutáveis: publique uma nova versão em vez de substituir um arquivo já catalogado.
