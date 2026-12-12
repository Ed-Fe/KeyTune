# Manual do KeyTune

O KeyTune é um player de mídia feito para ser usado pelo teclado, com a acessibilidade em primeiro lugar. Ele trabalha bem com playlists, com a navegação por pastas e com a volta ao ponto em que você parou na última vez.

Este projeto foi desenvolvido com assistência de IA, incluindo GitHub Copilot, Codex da OpenAI e Claude Code da Anthropic.

Aqui você encontra os recursos do aplicativo e o passo a passo das tarefas mais comuns. Se você só quer começar a ouvir, leia [Primeiros passos](#primeiros-passos) e [Como abrir mídia](#como-abrir-midia). O resto serve de consulta.

## O que o KeyTune oferece

- Reprodução de áudio e vídeo controlada pelo teclado
- Playlists em abas, com uma fila de reprodução independente
- Explorador de pastas ao lado das abas
- Busca na playlist ou na pasta atual, com navegação entre os resultados
- Biblioteca inteligente: busca global, favoritos, avaliações, histórico e retomada por arquivo
- Temporizador com durações prontas ou pausa ao fim da faixa
- Capítulos, marcadores e repetição A-B dentro da faixa, para audiolivros, podcasts, vídeos e estudo
- Equalizador para todas as abas ou só para uma, com predefinições e presets próprios
- Painel de letras com busca automática e letra sincronizada, que acompanha a música
- Aba KeyTube, com o YouTube Music e o YouTube (`Ctrl+Shift+Y`)
- Transmissões ao vivo do YouTube, com áudio e vídeo opcional
- Rádios online de todo o mundo (`Ctrl+Shift+N`)
- Podcasts, com busca no diretório da Apple, assinaturas e retomada (`Ctrl+Shift+P`)
- Download de músicas e vídeos do YouTube (`Ctrl+Shift+B`)
- Conversão de áudio e vídeo entre formatos (`Ctrl+Shift+K`)
- Editor de tags: título, artista, álbum, número da faixa e capa, de um arquivo ou de vários (`Ctrl+I`)
- ReplayGain, que toca cada faixa com o volume gravado nas tags
- AutoDJ, que mistura as faixas da playlist
- Plugins e marketplace
- Restauração do que estava aberto na última sessão
- Anúncios para leitores de tela

## Primeiros passos

1. Baixe o `KeyTune-Setup.exe` mais recente na página de [releases](https://github.com/ed-fe/KeyTune/releases).
2. Execute o instalador e siga as etapas. Na página de tarefas adicionais você pode criar um atalho na área de trabalho e escolher quais formatos de áudio, vídeo e playlist associar ao KeyTune. Tudo isso é opcional e vem desmarcado. Associar um formato oferece **Abrir no KeyTune** no Explorador. Para formatos de áudio e vídeo associados, **Adicionar à playlist do KeyTune** aparece mesmo que outro player seja o padrão. Para que ele abra esses arquivos sozinho, ainda é preciso defini-lo como padrão nas configurações do Windows.
3. Nas próximas vezes, se houver uma versão nova, o KeyTune mostra as novidades e pede confirmação antes de baixar e instalar (veja [Atualizações](#atualizacoes)).

O KeyTune toca mídia pelo runtime do MPV, e o instalador já o inclui. Se o player abrir mas não tocar nada, veja [Solução de problemas](#solucao-de-problemas).

Para usar sem instalador, veja [Versão portátil](#versao-portatil).

## Versão portátil

O `KeyTune-Portable.zip` é o KeyTune sem instalador. Extraia o zip numa pasta ou num pendrive e abra o `KeyTune.exe`. O arquivo `portable.ini` nessa mesma pasta, mesmo vazio, liga o modo portátil. Sem ele, o KeyTune guarda os dados no Windows, como a versão instalada.

Configurações, sessão, biblioteca, logs, plugins, conta do YouTube e recursos baixados ficam na pasta `data`, ao lado do executável. Apagar `data` recomeça do zero. Se você levar a pasta inteira para outro computador, esses dados vão junto.

Em uma pasta portátil somente leitura, o KeyTune avisa na abertura e usa `%APPDATA%\KeyTune` para guardar os dados no computador. Cada pasta portátil abre em uma instância própria, mesmo com a versão instalada aberta.

Para atualizar, use **Ajuda > Verificar atualizações**. O KeyTune verifica a integridade do `KeyTune-Portable.zip` e a presença do executável antes de fechar. O `KeyTuneUpdater.exe` troca os arquivos do programa, preserva `portable.ini` e `data`, e reabre o KeyTune. Se a troca falhar, ele tenta restaurar os arquivos anteriores e reabrir a versão antiga. Se algum arquivo não puder ser restaurado, o atualizador informa onde guardou o backup em `data`. O log fica em `data/portable-update.log`.

O modo portátil não registra o KeyTune como player padrão sozinho. Se você pedir isso em **Configurações > Preferências > Geral > Associação de arquivos**, em **Registrar como player padrão** ou **Desregistrar associações**, o KeyTune avisa que a opção grava no Windows deste computador. O registro da cópia portátil é separado do registro da versão instalada. Os atalhos globais e os controles de mídia do Windows continuam funcionando.

## Interface

Na primeira abertura, a janela mostra uma aba de playlist vazia. Ela tem estas áreas:

- **Barra de menus**, no topo: **Arquivo**, **Reprodução**, **Exibir**, **Biblioteca**, **Abas**, **Configurações** e **Ajuda**.
- **Área de abas**, que ocupa quase toda a janela. Cada aba é uma playlist (veja [Playlist, pastas e abas](#playlist-pastas-e-abas)) e se divide em duas partes lado a lado: à esquerda, o navegador de itens, que é a lista da playlist; à direita, a área do player. Para um vídeo, a área do player mostra o quadro de vídeo. Para áudio, ou sem nada carregado, mostra um texto de apoio em letra grande com os atalhos mais usados. `Alt+Enter`, ou **Exibir > Tela cheia do vídeo**, deixa só a área do player na tela inteira; `Alt+Enter` ou `Esc` voltam.
- **Explorador de pastas**, à esquerda das abas quando aberto com `Ctrl+E`. Mostra as pastas e os arquivos de mídia do computador (veja [Explorador de pastas](#explorador-de-pastas)).
- **Painel de tempo**, abaixo das abas: tempo decorrido, duração, barra de progresso e um resumo dos atalhos principais.
- **Barra de status**, na borda de baixo: o resultado da última ação.

`Tab` ou `Ctrl+B` alternam o foco entre o navegador de itens e o player (com o explorador aberto, `Tab` passa por ele também). `F1`, em qualquer momento, abre a ajuda rápida de atalhos.

Nas Preferências e nos diálogos, o rótulo de cada campo tem uma letra sublinhada: `Alt` com essa letra leva o foco direto ao campo, sem passar pelos outros com `Tab`.

## Como abrir mídia

Há três jeitos de pôr mídia no KeyTune: abrir, colar e usar o explorador de pastas. Os três funcionam igual: o que entra vai para a **playlist atual** e começa a tocar. A exceção é o `Enter` num arquivo do explorador de pastas, que toca o arquivo sem pôr na playlist, na aba **Fora da playlist** (veja [Explorador de pastas](#explorador-de-pastas)). O mesmo vale para um arquivo aberto pelo Explorador de Arquivos do Windows. Com `Shift`, entra **sem tocar**, no fim da lista, e o que estava tocando continua.

| Para | Tocando | Sem tocar |
| --- | --- | --- |
| Escolher arquivos | `Ctrl+O` (**Arquivo > Abrir...**) | `Ctrl+Shift+O` (**Arquivo > Abrir sem tocar...**) |
| Colar da área de transferência | `Ctrl+V` | `Ctrl+Shift+V` |
| Usar o explorador de pastas | `Enter` | `Shift+Enter` |

- Um arquivo `.m3u` ou `.m3u8` aberto com `Ctrl+O` vira uma playlist.
- `Ctrl+V` aceita links, caminhos em texto e arquivos ou pastas copiados no Explorador de Arquivos do Windows. De uma pasta entram todas as mídias, inclusive as das subpastas. Links de playlist do YouTube Music são reconhecidos pelo `list=` e abertos como a playlist completa.

Para começar uma lista separada, crie uma playlist nova com `Ctrl+T` e abra ou cole nela. Para abrir um link, copie-o e use `Ctrl+V`.

Formatos de mídia suportados diretamente:

- Áudio: `.mp3`, `.wav`, `.flac`, `.aac`, `.ogg`, `.oga`, `.m4a`, `.opus`, `.wma`, `.aiff`, `.aif`, `.ac3`, `.mka`, `.wv`, `.ape`.
- Vídeo: `.mp4`, `.m4v`, `.mkv`, `.avi`, `.mov`, `.webm`, `.flv`, `.wmv`, `.mpg`, `.mpeg`, `.3gp`, `.ts`, `.m2ts`, `.mts`, `.ogv`.

**Arquivo > Recentes** guarda, em listas separadas, os últimos arquivos, pastas e playlists que você usou.

### Ouvir um arquivo direto do Explorador de Arquivos do Windows

Com o KeyTune definido como player padrão, `Enter` num arquivo de áudio no Explorador de Arquivos abre o **player rápido**: uma janela pequena que toca o arquivo na hora, sem carregar abas, playlists nem a sessão anterior.

1. No Explorador de Arquivos, selecione o arquivo e pressione `Enter`.
2. Ouça. O leitor de tela anuncia o nome do arquivo no título da janela.
3. Pressione `Esc` ou `Alt+F4` para fechar.

`Enter` em outro arquivo, com o player rápido aberto, troca o que está tocando pelo arquivo novo, na mesma janela. O foco continua no Explorador de Arquivos, e o KeyTune não anuncia nada: você ouve o arquivo novo começar.

No menu de contexto de um arquivo de áudio ou vídeo associado (`Shift+F10` no Explorador), escolha **Adicionar à playlist do KeyTune**. A opção aparece mesmo que outro player seja o padrão. Com o KeyTune aberto, os arquivos selecionados entram no fim da playlist, do mesmo jeito que `Ctrl+Shift+V`: a música continua, a aba não muda e a janela não vem para a frente. Dá para selecionar vários de uma vez, e o leitor de tela diz quantos entraram. Se o KeyTune estiver fechado, os arquivos abrem como em **Abrir no KeyTune**.

| Ação | Atalho |
| --- | --- |
| Reproduzir ou pausar | `Espaço` |
| Voltar ou avançar | `Seta para a esquerda` / `Seta para a direita` |
| Voltar ou avançar 1 minuto | `Shift+Seta para a esquerda` / `Shift+Seta para a direita` |
| Volume | `Seta para cima` / `Seta para baixo` |
| Ir ao início ou ao fim | `Home` / `End` |
| Velocidade | `]` aumenta, `[` diminui, `\` volta ao normal |
| Ouvir o tempo, o volume ou o status | `T` / `V` / `S` |
| Continuar no KeyTune completo | `Ctrl+Enter` (ou o botão **Continuar no KeyTune completo**) |
| Fechar | `Esc` ou `Alt+F4` |

As teclas e os anúncios são os mesmos do player da janela principal: mudar o volume ou avançar não fala nada, e `V` e `T` dizem o volume e o tempo quando você quiser.

`Ctrl+Enter` abre a janela principal e leva a mídia para uma playlist nova. O som não é interrompido: a mídia segue tocando do ponto em que estava, com o mesmo volume e a mesma velocidade, enquanto as abas da última sessão voltam. Abrir o KeyTune pelo menu Iniciar com o player rápido aberto faz o mesmo.

O player rápido não grava nada: o arquivo não entra nos recentes, no histórico nem na sessão, e o volume mudado nele vale só até fechar ou até você continuar no KeyTune completo, que o mantém. Ele começa com o volume da última sessão, ou com o volume padrão se a sessão não é restaurada.

Abrem direto na janela principal, como antes: playlists `.m3u` e `.m3u8`, vídeos quando a saída de vídeo está ligada, e qualquer arquivo quando o KeyTune completo já está aberto. Com o KeyTune completo aberto, o arquivo toca na aba **Fora da playlist**, a mesma do `Enter` no explorador de pastas: ela é trocada a cada arquivo aberto, a reprodução para quando ele termina e as suas playlists ficam como estão. Para juntar arquivos numa playlist, use **Adicionar à playlist do KeyTune**. Para o arquivo entrar na playlist atual, como antes, desmarque **Tocar arquivos abertos sem pôr na playlist** em `Ctrl+,` > **Reprodução**. Para usar sempre a janela principal, desmarque **Usar o player rápido ao abrir arquivos pelo Windows** em `Ctrl+,` > **Geral**.

## Reproduzir

### Atalhos de reprodução

| Tecla | O que faz |
| --- | --- |
| `Espaço` | Reproduzir ou pausar |
| `Enter` | Com o foco no player, tocar a playlist da aba à vista, de onde ela parou |
| `Seta esquerda` / `Seta direita` | Voltar ou avançar na mídia (o passo está em **Preferências > Reprodução**) |
| `Shift+Seta esquerda` / `Shift+Seta direita` | Voltar ou avançar 1 minuto |
| `Home` / `End` | Ir ao início ou ao fim da mídia |
| `Page Up` / `Page Down` | Capítulo anterior ou próximo, quando a mídia tem capítulos |
| `Ctrl+Alt+P` | Lista de capítulos da mídia atual |
| `Ctrl+M` | Criar um marcador na posição atual |
| `Shift+Page Up` / `Shift+Page Down` | Marcador anterior ou próximo |
| `Ctrl+Alt+M` | Lista de marcadores da mídia atual |
| `L` | Repetição A-B: marcar o início do trecho, depois o fim, depois desligar |
| `Shift+L` | Repetir do marcador atual até o próximo |
| `Seta cima` / `Seta baixo` | Aumentar ou diminuir o volume da monitoração, quando ativa, ou da reprodução |
| Sem tecla padrão | **Aumentar volume da transmissão** / **Diminuir volume da transmissão**, quando a monitoração está ativa |
| `Ctrl+.` | Parar |
| `Ctrl+PageUp` / `Ctrl+PageDown` | Faixa anterior ou próxima |
| `Alt+Seta esquerda` / `Alt+Seta direita` | O mesmo, como alternativa |
| `Alt+Seta cima` / `Alt+Seta baixo` | Mover o item atual para cima ou para baixo na playlist |
| `Alt+Home` / `Alt+End` | Ir ao primeiro ou ao último item da playlist |
| `E` | Alternar o modo aleatório |
| `R` | Alternar o modo de repetição |
| `]` / `[` | Aumentar ou diminuir a velocidade |
| `\` | Voltar à velocidade normal |
| `Shift+]` / `Shift+[` | Aumentar ou diminuir o tom, em semitons |
| `Shift+\` | Voltar ao tom original |
| `Ctrl+Alt+S` | Salvar uma cópia da mídia atual com o tom, a velocidade e os efeitos ligados |
| `Alt+D` | Escolher a saída de áudio |
| `Ctrl+Alt+L` | Mostrar ou ocultar o painel de letras |
| `Ctrl+Alt+V` | Ativar ou desativar a saída de vídeo |
| `Ctrl+Alt+G` | Ler ou deixar de ler as legendas de um arquivo local |
| `Alt+Enter` | Tela cheia do vídeo (`Esc` também sai) |
| `Ctrl+Shift+F` | Pôr o item selecionado na fila |
| `Ctrl+Shift+Q` | Gerenciar a fila |
| `Ctrl+Shift+D` | Configurar o temporizador |
| `T`, `V`, `S` | Anunciar o tempo, o volume e o status |

Os atalhos do YouTube Music, de baixar, de converter e de editar tags estão em [KeyTube](#keytube-youtube-e-youtube-music), [Baixar da internet](#baixar-da-internet), [Converter mídia](#converter-midia) e [Editar tags](#editar-tags).

`Ctrl+W` fecha a aba ativa. `Ctrl+Shift+W` fecha, ou descarrega, só a mídia atual.

### Ouvir no fone enquanto transmite

No Windows, o KeyTune pode copiar o som da saída principal para outro dispositivo. A cópia inclui o áudio de outros programas que usam essa mesma saída do Windows e chega ao fone com um pequeno atraso. O recurso vem desligado e funciona na janela principal.

1. Pressione `Ctrl+,` (ou abra **Configurações > Preferências**) e vá à aba **Reprodução**.
2. Em **Dispositivo de áudio**, escolha a placa que alimenta o RadioBOSS.
3. No grupo **Saída de monitoração**, marque **Ativar monitoração**.
4. Em **Dispositivo da monitoração**, escolha o fone ou as caixas em outra saída do Windows.
5. Ajuste o **Volume da monitoração** e o **Volume da transmissão**. O volume da transmissão começa em 100%.
6. Pressione **Salvar**.

As setas de volume, inclusive os atalhos globais `Ctrl+Alt+Shift+Seta cima` e `Ctrl+Alt+Shift+Seta baixo`, passam a ajustar o fone. Os avisos de monitoração seguem a categoria **Reprodução** em **Avisos que falam**. `V` e `S` dizem os dois volumes. Para ajustar o nível que vai ao RadioBOSS pelo teclado, atribua teclas às ações **Aumentar volume da transmissão** e **Diminuir volume da transmissão** em [Personalizar o teclado](#personalizar-o-teclado).

Se o fone for desconectado, o KeyTune avisa e a transmissão continua. Para devolver as setas ao volume da saída principal, desmarque **Ativar monitoração** e salve. O KeyTune anuncia o nível que voltou para a saída.

### Fila de reprodução

A fila define o que toca depois da faixa atual, sem depender da ordem da playlist que você está vendo. Ela pertence sempre à playlist que está tocando.

`Ctrl+Shift+F` (ou **Reprodução > Fila de reprodução > Adicionar à Fila de Reprodução**) põe um item na fila ou o tira dela. `Ctrl+Shift+Q` (ou **Reprodução > Fila de reprodução > Gerenciar Fila de Reprodução**) mostra a fila e deixa remover, reordenar ou limpar.

### Temporizador

O temporizador pausa a reprodução depois de um tempo combinado, bom para ouvir algo antes de dormir. Ele **pausa** em vez de parar: a posição fica guardada e `Espaço` continua de onde parou.

Abra com `Ctrl+Shift+D` ou **Reprodução > Temporizador**. As opções:

- **Durações prontas**: 5, 10, 15, 30, 45, 60, 90 ou 120 minutos, direto no submenu.
- **Tempo personalizado**: de 1 a 720 minutos, na caixa de configuração.
- **Ao fim da faixa atual**: a reprodução termina quando a faixa acabar, sem avançar, sem repetir e sem puxar conteúdo relacionado. Não vale para transmissões ao vivo.
- **Não usar temporizador**: cancela o agendamento.

O submenu também tem **Tempo restante** e **Cancelar temporizador**. O player avisa quando faltam 5 minutos e quando falta 1.

### Letras

`Ctrl+Alt+L`, ou a caixa **Letras** no painel de tempo, mostra ou oculta o painel de letras. Ao trocar de faixa, o KeyTune procura a letra sozinho, primeiro no LRCLIB e depois no YouTube Music. No LRCLIB, a busca usa o artista, o título e a duração da faixa, o que ajuda a achar a versão certa da música; enfeites de título de vídeo, como *(Official Video)*, ficam de fora.

Quando o LRCLIB tem a letra sincronizada, o cabeçalho do painel diz *LRCLIB, sincronizada* e a letra acompanha a música:

- **Linha atual**, logo abaixo da letra, mostra o trecho que está tocando.
- Com o foco fora do campo da letra, o cursor vai sozinho para a linha que está tocando, e ao abrir o painel você cai direto nela. Enquanto você lê com as setas, o cursor fica onde você deixou.
- **Ler a linha atual** (`Alt+L`) faz o leitor de tela falar cada linha quando ela começa. A opção fica guardada e só fala com o painel aberto e os anúncios de acessibilidade ligados.

Sem letra sincronizada, o painel mostra a letra simples, do LRCLIB ou do YouTube Music, e **Linha atual** avisa que a letra não acompanha a música.

Sem internet, o painel avisa que não conseguiu buscar a letra. O KeyTune tenta de novo quando você reabre o painel com `Ctrl+Alt+L`.

No campo da letra, `Seta para baixo` na última linha leva a **Ler a linha atual** e dali ao botão **Copiar letra completa** (`Alt+C`), que leva o texto para a área de transferência; `Seta para cima` volta. `Esc` fecha o painel a partir de qualquer um deles.

### Capítulos

Audiolivros em M4B, podcasts em MP3 e vários vídeos dividem a mídia em capítulos. `Page Up` e `Page Down` (ou **Reprodução > Capítulos, marcadores e repetição A-B**) vão ao capítulo anterior ou ao próximo, e o KeyTune fala o nome do capítulo e a posição dele, como "Entrevista, capítulo 3 de 8". Depois de 3 segundos dentro de um capítulo, `Page Up` volta ao começo dele; apertado logo no início, vai ao de trás. Essas teclas valem com o foco no player; numa lista de itens, `Page Up` e `Page Down` continuam rolando a lista, e o mesmo vale para os marcadores com `Shift`.

`Ctrl+Alt+P` (ou **Ver capítulos da mídia atual...**) abre a lista com o nome e o início de cada capítulo, já no capítulo que está tocando. `Enter` vai direto ao escolhido.

Enquanto a mídia toca, o KeyTune fala o nome de cada capítulo que começa. Esse aviso tem a própria categoria em **Avisos que falam**, **Capítulo que começou durante a reprodução**, para desligar só ele.

Os capítulos vêm do próprio arquivo: M4B e M4A, MP3 com capítulos, MKV, OGG e o que mais o MPV lê. Nos vídeos do YouTube sem capítulos no arquivo, o KeyTune busca os da página do vídeo. Com o resolvedor YouTube.js ligado, essa busca é feita sozinha quando o vídeo começa; sem ele, só quando você pede, porque ela é mais lenta, e o KeyTune diz "Carregando os capítulos" até terminar. Transmissões ao vivo não têm capítulos.

### Marcadores

Um marcador guarda um ponto da faixa para você voltar a ele depois: a página do audiolivro onde parou, a pergunta da entrevista, o trecho para estudar.

- `Ctrl+M` (ou **Reprodução > Capítulos, marcadores e repetição A-B > Criar marcador na posição atual**) cria um marcador onde a mídia está. A menos de 1 segundo de um marcador que já existe, o KeyTune avisa e não cria outro.
- `Shift+Page Down` e `Shift+Page Up` vão ao próximo marcador e ao anterior, e o KeyTune fala o nome e o tempo dele.
- `Ctrl+Alt+M` (ou **Ver todos os marcadores...**) abre a lista de marcadores da mídia atual. Nela, `Enter` ou **Ir para o marcador** vai ao escolhido, **Novo marcador aqui** cria um na posição atual, **Renomear...** (ou `F2`) dá um nome e **Apagar** (ou `Delete`) remove.

Sem nome, o marcador se chama "Marcador 1", "Marcador 2" e assim por diante, pela ordem na faixa. Para voltar ao nome automático, renomeie com o campo vazio.

Os marcadores ficam gravados no arquivo `bookmarks.json`, na pasta de dados do KeyTune, e valem para cada arquivo ou link. Os de um vídeo do YouTube servem para qualquer link do mesmo vídeo, inclusive no YouTube Music. Um arquivo que mudar de pasta ou de nome perde os marcadores. Transmissões ao vivo não aceitam marcadores.

### Repetição A-B

A repetição A-B toca um trecho da faixa sem parar, até você desligar: o refrão para aprender a letra, o solo para tirar no instrumento, a frase de um curso de idiomas. A tecla é `L`, com o foco no player, e os mesmos comandos estão em **Reprodução > Capítulos, marcadores e repetição A-B**.

1. No começo do trecho, pressione `L`. O KeyTune fala a posição e pede o fim.
2. No fim do trecho, pressione `L` de novo. A mídia volta ao começo do trecho e passa a repeti-lo.
3. Para desligar, pressione `L` mais uma vez (ou **Desligar a repetição A-B**). A mídia segue tocando dali.

O trecho precisa ter pelo menos meio segundo. Se você marcar o fim antes do início, o KeyTune inverte os dois.

Com marcadores, `Shift+L` (ou **Repetir entre os marcadores**) repete do marcador em que a mídia está até o seguinte. Antes do primeiro marcador, repete do começo da faixa até ele. Veja [Marcadores](#marcadores).

- Enquanto o trecho repete, a faixa não chega ao fim: a próxima não começa, e nem o crossfade nem o AutoDJ entram.
- Trocar de faixa desliga a repetição e esquece o início marcado.
- `S` (anunciar status) diz o trecho que está repetindo, ou o início já marcado.
- Transmissões ao vivo não aceitam repetição A-B.

## Playlist, pastas e abas

Cada playlist fica numa aba, o que ajuda a separar contextos: uma lista para ouvir agora, uma coleção organizada, uma de testes. A aba à vista decide o que aparece no navegador de itens.

Trocar de aba não mexe no que está tocando: dá para passear pelas playlists, ou criar uma nova com `Ctrl+T`, sem interromper a música. Uma playlist só assume a reprodução quando você toca algo nela.

- `Enter` num item toca esse item, e a playlist dele passa a ser a que toca.
- Cada playlist guarda a faixa e a posição em que parou. `Enter` nessa faixa, numa playlist que não é a que toca, retoma daquele ponto em vez de recomeçar.
- `Espaço`, as setas de avanço e de volume, **Próxima** e **Anterior** valem sempre para o que está tocando, seja qual for a aba à vista. Se nada está carregado, `Espaço` retoma a playlist à vista.
- `Enter`, com o foco no player, passa a reprodução para a playlist à vista: ela volta a tocar de onde tinha parado, e a que tocava guarda a posição dela.
- Aleatório e repetição também valem para a playlist que está tocando. Se nada está carregado, valem para a playlist à vista. O modo de repetição tem quatro opções: desligada, repetir a faixa atual, repetir a playlist e **Tocar apenas esta faixa**, que toca a faixa ou o vídeo atual até o fim e para. Com a **Reprodução automática** desligada (Preferências, ou o menu Reprodução), o que você escolhe toca até o fim e para, sem tocar a seguinte.
- O título da janela e o status (`S`) dizem o que está tocando. O `S` também diz a aba à vista quando ela é outra.

### Atalhos de abas e itens

- `Ctrl+T`: nova aba de playlist
- `Ctrl+W`: fechar a aba atual
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: próxima aba ou aba anterior
- `Ctrl+Shift+E`: equalizador
- `Ctrl+Alt+.` e `Ctrl+Alt+,`: próximo preset e preset anterior do equalizador, como quem gira o dial
- `Ctrl+C`: copiar a seleção como texto e, no caso de arquivos do computador, também como arquivos. Dá para colar em outra playlist, num campo de texto ou no Explorador do Windows
- `Ctrl+Shift+C`: copiar o link ou o caminho da mídia atual (no explorador de pastas, o caminho da seleção)
- `Ctrl+Shift+S`: salvar a playlist atual
- `Ctrl+B`: alternar o foco entre o navegador de itens e o player
- `Ctrl+F`: localizar um item na playlist ou na pasta atual
- `Ctrl+G`: buscar na biblioteca inteira
- `Ctrl+D`: favoritar ou desfavoritar a seleção
- `Ctrl+0` a `Ctrl+5`: avaliar a seleção de zero a cinco estrelas
- `Ctrl+Shift+H`: histórico de reprodução
- `Ctrl+Shift+R`: continuar ouvindo o que ficou pela metade
- `F3` / `Shift+F3`: próximo ou anterior resultado da busca

### Navegador de itens

O navegador fica à esquerda de cada aba e lista os itens da playlist. O que está tocando leva `▶` no começo da linha.

- `Enter`: toca o item selecionado.
- `Delete`: tira o item da playlist.
- `Shift+F10`: abre o menu de contexto do item ou da seleção. Além de copiar, colar (tocando ou não) e remover, o menu traz as ações do YouTube quando a seleção tem itens dessa origem: **Curtir**, **Não gostei**, **Ver detalhes**, **Ver comentários** e **Adicionar à playlist do YouTube Music...**. Quando a aba é uma playlist sua do YouTube Music, também aparece **Remover da playlist do YouTube Music**. Veja [Gerenciar playlists do YouTube Music](#gerenciar-playlists-do-youtube-music).
- `Tab` ou `Esc`: devolve o foco ao player.

### Como as listas funcionam

O explorador de pastas, o KeyTube, as rádios online e os podcasts navegam do mesmo jeito: você entra nos itens, vê o que há dentro e volta. As teclas são as mesmas em todos.

- `Enter`: entra no item quando ele guarda outros itens (uma pasta, um canal, um artista, um país) e **toca** quando ele toca (um arquivo, uma faixa, um vídeo, uma rádio). Álbuns e playlists entram inteiros na playlist atual.
- `Shift+Enter`: adiciona à playlist atual **sem tocar**.
- `Seta para a direita`: mostra o que há dentro do item, na mesma lista, mesmo quando `Enter` tocaria.
- `Backspace`: volta à lista anterior, com a seleção no item que você tinha aberto. No KeyTube, nas rádios e nos podcasts, `Seta para a esquerda` e `Alt+Seta para a esquerda` também voltam.
- `Seta para baixo` ou `Page Down` no último item: carrega mais, no KeyTube, nas rádios e nos podcasts.
- Letras: pulam para o item que começa com elas.
- `Shift+F10`, a tecla Aplicativos ou o botão direito do mouse: abrem o menu de ações do item.
- Seleção múltipla: `Shift+Setas` selecionam um intervalo e `Ctrl+Setas` movem o foco sem mudar a seleção. `Ctrl+Espaço` marca ou desmarca o item em foco (no explorador, `Ctrl+Espaço` abre a classificação).

### Explorador de pastas

`Ctrl+E` (ou **Arquivo > Explorador de Pastas**) abre, à esquerda das abas, a lista de pastas e de arquivos de mídia do computador. Ele não ocupa uma aba: fica ao lado de qualquer playlist e serve para montá-la aos poucos, sem interromper o que toca. Com o foco nele, `Ctrl+E` fecha a lista; com o foco em outro lugar, leva o foco até ela.

Ele começa em **Este computador**, com as pastas Músicas, Vídeos, Downloads, Área de trabalho e Documentos e as unidades de disco. A pasta em que você parou e a classificação escolhida ficam guardadas para a próxima abertura, e as pastas de **Arquivo > Recentes > Pastas recentes** também abrem aqui.

Além das teclas de [Como as listas funcionam](#como-as-listas-funcionam):

- `Enter` entra na pasta ou toca o arquivo. O arquivo toca na aba **Fora da playlist**, sem entrar na playlist atual: a cada `Enter` essa aba é trocada pelo arquivo novo, então, quando ele termina, a reprodução para em vez de seguir pelos que você ouviu antes. A aba à vista e o foco continuam no explorador. Com a saída de vídeo ligada, um vídeo entra na playlist atual, como antes, para a imagem aparecer. `Ctrl+Shift+W` fecha o arquivo que toca em **Fora da playlist** sem mexer na playlist à vista. Se você mexer na aba **Fora da playlist** (adicionar, tirar ou carregar outra coisa nela), ela vira uma playlist comum e o próximo `Enter` cria outra.
- `Shift+Enter` põe o arquivo, ou todas as mídias de uma pasta, inclusive as das subpastas, no fim da playlist atual, sem tocar. Para montar uma playlist pelo explorador, use `Shift+Enter`. Quem prefere que o `Enter` ponha o arquivo na playlist atual e toque, como antes, desmarca **Tocar arquivos abertos sem pôr na playlist** em `Ctrl+,` > **Reprodução**.
- `Ctrl+Shift+F` adiciona a seleção à fila, `Ctrl+Shift+K` converte os arquivos selecionados (veja [Converter mídia](#converter-midia)) e `Ctrl+I` edita as tags deles (veja [Editar tags](#editar-tags)).
- `Backspace` sobe para a pasta de cima.
- `Ctrl+C` copia os arquivos ou pastas selecionados, para colar numa playlist ou no Explorador do Windows. `Ctrl+Shift+C` copia os caminhos como texto.
- `Ctrl+Espaço` abre o menu de classificação: por nome, data de modificação, data de criação, tipo ou tamanho, em ordem crescente ou decrescente.
- `F5` atualiza a pasta.
- `Shift+F10` abre o menu com todas as ações: **Tocar agora**, **Adicionar à playlist sem tocar**, **Adicionar à fila de reprodução**, **Abrir em nova playlist**, **Adicionar a pasta atual inteira à playlist**, **Converter...**, **Editar tags...**, **Indexar pasta na biblioteca**, **Copiar**, **Copiar caminho**, **Mostrar no Explorador de Arquivos do Windows**, a classificação, **Atualizar** e **Fechar explorador**.
- `Esc` devolve o foco para onde estava antes de você abrir o explorador.

### Localizar itens

**Digitação rápida.** Na playlist e no explorador, digitar letras ou números leva a seleção ao primeiro item cujo nome começa com o que você digitou. A busca ignora acentos e maiúsculas. Depois de um segundo sem digitar, a próxima letra começa uma busca nova.

**Busca completa.** Para listas grandes, use `Ctrl+F` (ou **Exibir > Localizar item**), que encontra o texto em **qualquer parte** do nome, e não só no começo.

- `Ctrl+F` abre a caixa **Localizar item**. Digite o texto e confirme com `Enter` ou com o botão **Localizar**.
- `F3` vai para o próximo resultado e `Shift+F3`, para o anterior. O menu **Exibir** tem os mesmos comandos.
- A busca percorre os itens da aba ativa: playlists, pastas e listas do KeyTube.
- `F3` repete a última busca sem abrir a caixa. Se ainda não houve busca, abre a caixa.

## Baixar e converter

### Baixar da internet

`Ctrl+Shift+B` baixa músicas e vídeos do YouTube, do YouTube Music e de outros sites que o KeyTune toca. Ele segue a mesma regra do `Ctrl+Shift+K` (converter): com o foco numa lista (a playlist ou os resultados do KeyTube), baixa a **seleção**; com o foco no player, baixa a **mídia atual**. Os mesmos comandos estão em **Arquivo > Baixar da internet**: **Baixar mídia atual**, **Baixar seleção** e **Baixar playlist inteira**. O download usa o `yt-dlp`, o mesmo que já toca essas mídias, e acontece em segundo plano: a reprodução continua normalmente.

1. Selecione o que quer baixar, ou deixe o foco no player para baixar a mídia atual.
2. Pressione `Ctrl+Shift+B`.
3. No diálogo, escolha **Áudio** ou **Vídeo**, a qualidade, a taxa de amostragem (só para áudio convertido) e a pasta. A última escolha vira o padrão das Preferências.
4. Confirme.

Detalhes que vale saber:

- **Sem diálogo.** Desmarque **Sempre mostrar este diálogo ao baixar** para que os próximos downloads comecem direto, com as opções da aba **Download** das Preferências.
- **Qualidade indisponível.** Se a qualidade escolhida não existir para aquela mídia, o KeyTune baixa na original e avisa.
- **Nome do arquivo.** No diálogo, marque **Numerar na ordem da playlist** para incluir a posição original no começo do nome, como `01 - Artista - Música.mp3`. A opção vem marcada ao baixar a playlist inteira. Para escolher outra ordem dos campos, marque **Personalizar nome do arquivo** e use **Inserir campo** ou digite um modelo, como `{número} - {título}`. Confira a **Prévia** antes de baixar. O KeyTune acrescenta a extensão de acordo com o formato final. Sem essas opções, o arquivo leva o mesmo nome que o KeyTune mostra para a faixa (`Artista — Título.mp3`). Um download nunca substitui um arquivo que já está na pasta: se o nome existir, o novo ganha " (2)", " (3)" e assim por diante.
- **Andamento.** Pressione `Ctrl+Shift+B` de novo durante um download para ouvir o andamento ou cancelar.
- **FFmpeg.** Converter o áudio (MP3, FLAC, M4A de um site que não o tenha pronto, ou outra taxa de amostragem) e baixar vídeo em alta resolução exigem o FFmpeg. Se ele não for encontrado, o KeyTune pergunta se pode baixá-lo (cerca de 90 MB). Se você recusar, o download segue na qualidade original, sem conversão. Um FFmpeg já instalado no sistema também é usado.

**Vários itens de uma vez.** **Baixar seleção** baixa os itens selecionados, e **Baixar playlist inteira** baixa todos os da aba numa subpasta com o nome da playlist. Os dois estão em **Arquivo > Baixar da internet** e no menu de contexto da lista. O KeyTune pede confirmação antes de começar.

Os itens são baixados três de cada vez, com as mesmas opções, e a barra de status mostra a posição na fila. No fim, o player resume quantos deram certo e quantos falharam, e `Ctrl+Shift+B` informa a posição e permite cancelar. Um item que falha não interrompe os outros, e o KeyTune oferece uma lista com cada falha e o motivo, com o botão **Copiar lista**.

**Outros sites.** Um endereço de outro site que o KeyTune toca também pode ser baixado, assim como o link direto de um arquivo de áudio ou vídeo. Rádios e transmissões ao vivo ficam de fora, porque não terminam. Se o endereço for de uma lista, só o primeiro item é baixado. A conta do YouTube não é usada em outros sites.

### Converter mídia

O KeyTune converte arquivos de áudio e de vídeo do computador sem sair do player. `Ctrl+Shift+K` segue a mesma regra do `Ctrl+Shift+B`: com o foco numa lista (a playlist ou o explorador de pastas), converte a **seleção**; com o foco no player, converte a **mídia atual**. Os mesmos comandos estão em **Arquivo > Converter** (**Converter mídia atual** e **Converter seleção**) e no menu de contexto das listas.

O KeyTune pergunta o que fazer e mostra só as opções que servem ao tipo do arquivo:

- **Áudio para vídeo**: gera um vídeo a partir do áudio, com uma imagem parada. Escolha MP4, MKV ou WebM e a resolução (480p, 720p ou 1080p). Se o áudio tiver capa de álbum embutida, ela vira a imagem; sem capa, o fundo é preto.
- **Vídeo para áudio**: extrai o som do vídeo para MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC ou WAV.
- **Áudio para outro formato de áudio**: converte entre MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC e WAV. A capa e as informações da faixa acompanham a conversão para MP3, M4A e FLAC.
- **Vídeo para outro formato de vídeo**: troca só o formato (MP4, MKV, WebM, AVI ou MOV). As faixas compatíveis com o novo formato são copiadas sem recodificar, o que é rápido e não perde qualidade; as incompatíveis são recodificadas. Legendas só são mantidas em MKV.

No diálogo, além do formato, você define:

- a qualidade dos formatos com perdas (128, 192, 256 ou 320 kbps);
- a taxa de amostragem (original, 44100 ou 48000 Hz; o Opus sempre usa 48000 Hz);
- onde salvar: **Mesma pasta do arquivo original** (o padrão) ou **Outra pasta**, que habilita o campo da pasta e o botão **Escolher pasta**.

O diálogo lembra as últimas escolhas. O arquivo original nunca é alterado nem sobrescrito: se já existir um arquivo com o mesmo nome, o novo ganha " (1)", " (2)" e assim por diante.

**Vários arquivos.** Selecione-os na playlist ou no explorador e pressione `Ctrl+Shift+K`. O KeyTune pergunta o modo e mostra quantos arquivos cada um atende. Só os do tipo certo são convertidos. As opções valem para todos. Com **Mesma pasta do arquivo original**, cada arquivo vai para a pasta do próprio original; com **Outra pasta**, todos vão para a pasta escolhida. Os arquivos são convertidos um por vez, com um resumo no fim. Um erro num arquivo não interrompe os demais, e a lista das falhas pode ser aberta e copiada, como nos downloads.

A conversão roda em segundo plano, e a reprodução continua. Pressione `Ctrl+Shift+K` durante uma conversão para ouvir o andamento ou cancelar; um arquivo incompleto nunca fica para trás.

A conversão usa o FFmpeg, o mesmo do download. Se ele não for encontrado, o KeyTune pergunta se pode baixá-lo, como descrito em [Baixar da internet](#baixar-da-internet). Só arquivos do computador são convertidos; para mídias da internet, use `Ctrl+Shift+B`.

### Salvar uma cópia com os efeitos

Achou o tom ou a velocidade certa para uma música? `Ctrl+Alt+S` (ou **Reprodução > Velocidade e tom > Salvar cópia com os efeitos atuais**) grava uma cópia do arquivo que está tocando com o som que você está ouvindo: tom, velocidade, equalizador da aba, efeito especial, normalização de volume, compressor e ReplayGain. Ficam de fora: crossfade, mistura do AutoDJ, pular silêncio, o volume do player e o locutor.

1. Toque o arquivo e ajuste o tom (`Shift+]` / `Shift+[`), a velocidade (`]` / `[`) ou os efeitos.
2. Pressione `Ctrl+Alt+S`. O diálogo **Salvar cópia** abre no grupo **Efeitos da cópia**. O primeiro campo é **Tom em semitons**, de -12 a +12, que começa no tom do player. Mude-o para salvar a cópia em outro tom sem mexer no player; 0 mantém o tom original. Abaixo dele vem uma caixa marcada para cada outro efeito ligado, como **Velocidade: 1,25x** ou **Equalizador: Rock**. Desmarque o que não quer na cópia; o player continua igual.
3. Em **Salvar em**, escolha **Mesma pasta da original** ou **Outra pasta...** e use **Escolher pasta...**.
4. Pressione **Salvar**. O KeyTune anuncia "Cópia salva" com o nome do arquivo.

A cópia fica no mesmo formato e na mesma qualidade da original: um FLAC continua sem perdas, e um MP3 mantém a taxa de bits. Um áudio sem perdas num formato que não dá para regravar assim, como WMA Lossless, vira FLAC. A capa e as tags vão junto, e o nome e o título ganham o que mudou, como `Música (tom +2, 1,25x).mp3`; outros efeitos aparecem como "efeitos". O original nunca é alterado nem substituído. Num vídeo, a imagem é copiada sem perda, a não ser que a velocidade mude: aí o vídeo é regravado no novo ritmo, o que demora mais, e as legendas ficam de fora. Só a primeira faixa de áudio entra na cópia.

O diálogo abre mesmo sem nenhum efeito ligado, para salvar só com outro tom. Pressione `Ctrl+Alt+S` de novo durante a cópia para ouvir o andamento ou cancelar. Só arquivos do computador podem ser copiados assim; para mídias da internet, baixe primeiro com `Ctrl+Shift+B`.

A cópia usa o FFmpeg, como a conversão. O FFmpeg que o KeyTune instala tem tudo o que ela precisa. Um FFmpeg do sistema sem o filtro rubberband não muda o tom nem a velocidade, e **Áudio 8D** e **Cinema imersivo** pedem o FFmpeg 7 ou mais novo; nesses casos o KeyTune explica o que falta.

## Editar tags

As tags são as informações gravadas dentro do arquivo de música: título, artista, álbum, número da faixa e capa. Outros players, o celular e o carro mostram a faixa por elas. O KeyTune edita essas cinco em arquivos MP3, FLAC, Ogg, Opus e M4A (também M4B e MP4).

`Ctrl+I` segue a mesma regra do `Ctrl+Shift+K`: com o foco numa lista (a playlist ou o explorador de pastas), edita a **seleção**; com o foco no player, edita a **mídia atual**. O comando também está em **Arquivo > Editar tags...** e no menu de contexto das listas.

1. Selecione um arquivo ou vários e pressione `Ctrl+I`.
2. Mude os campos **Título**, **Artista**, **Álbum** e **Número da faixa**. O número pode ser só a faixa, como `3`, ou a faixa e o total, como `3/12`.
3. Em **Capa**, deixe **Manter como está**, escolha **Remover a capa** ou use **Escolher imagem...** para pôr uma imagem JPEG ou PNG de até 10 MB.
4. Pressione **Salvar** (ou `Enter`). `Esc` cancela sem gravar nada.

Só o que você mudou é gravado. Deixar um campo vazio não muda a tag. Para apagá-la, marque **Limpar** ao lado do campo correspondente. Trocar ou remover a capa vale para todas as imagens gravadas no arquivo. As tags vão para o próprio arquivo, e não para uma cópia.

**Vários arquivos.** Cada campo mostra o valor que todos têm. Quando os valores diferem, o campo abre vazio e o leitor de tela avisa; deixado vazio, cada arquivo fica com o seu. Um valor digitado vale para todos. Em **Aplicar a**, escolha uma faixa pelo nome para editar só o arquivo dela. **Numerar as faixas na ordem da lista** dá a cada arquivo o número da posição dele na seleção: o primeiro vira a faixa 1, o segundo a 2, e assim por diante. O total que o arquivo já tinha, como o 12 de `3/12`, continua. Arquivos de outros formatos ficam de fora, e o KeyTune diz quantos. Se algum arquivo não puder ser gravado, os outros são gravados mesmo assim, e a lista das falhas pode ser aberta e copiada, como nas conversões.

**O arquivo que está tocando.** O KeyTune o solta antes de gravar e depois volta a tocá-lo do mesmo ponto, pausado se estava pausado. A playlist passa a mostrar o título e o artista novos.

Só arquivos do computador têm tags editáveis: links do YouTube, rádios e episódios de podcast ficam de fora. Um arquivo protegido contra gravação, ou aberto em outro programa, não é gravado, e o KeyTune diz o motivo.

## Biblioteca inteligente

Enquanto o `Ctrl+F` procura na lista que está aberta, a **biblioteca inteligente** lembra o que você já abriu e ouviu e deixa tudo pesquisável de uma vez. Ela guarda também favoritos, avaliações, o histórico de reprodução e o ponto em que cada mídia longa parou.

Tudo fica num banco local (`smart_library.db`), na mesma pasta de dados das preferências. Nada sai do seu computador, e o recurso inteiro pode ser desligado em `Ctrl+,` > **Biblioteca**. O menu **Biblioteca** reúne os comandos.

### O que entra no índice

- As mídias de qualquer playlist ou pasta que você abre entram no índice, em segundo plano.
- **Biblioteca > Indexar pasta na biblioteca...** varre uma pasta e as subpastas.
- **Biblioteca > Atualizar pastas indexadas** varre de novo as pastas já indexadas e descarta os arquivos que não existem mais.
- **Biblioteca > Resumo da biblioteca** anuncia quantas mídias, pastas, favoritos e reproduções estão guardados.
- **Biblioteca > Limpar biblioteca...** apaga tudo (índice, favoritos, avaliações, histórico e retomada), com confirmação.

Se você prefere que só as pastas escolhidas por você entrem no índice, desligue **Indexar automaticamente as pastas abertas no navegador** nas preferências. Navegar pelo explorador não indexa nada sozinho: entram no índice as pastas abertas pelos recentes e as que você indexar pelo menu de contexto do explorador.

### Busca global

`Ctrl+G` abre a caixa **Buscar na biblioteca**. Digite o texto e confirme com `Enter` ou com o botão **Procurar**.

- A busca ignora acentos e maiúsculas, e cada palavra digitada precisa aparecer em algum lugar do nome do item ou da pasta.
- O campo **Filtrar** limita a busca a **Tudo na biblioteca**, **Somente favoritos**, **Somente avaliados** ou **Somente já reproduzidos**. Os três últimos funcionam mesmo com o texto vazio.
- Os resultados vêm numa lista com colunas de item, avaliação e pasta.
- A busca é instantânea mesmo com dezenas de milhares de arquivos. Ela casa o começo de cada palavra ("estrad" encontra "Estrada") e, se nada aparece, procura também no meio da palavra ("onita" encontra "Bonita").
- `Enter` (ou o botão **Reproduzir**) abre **todos** os resultados numa nova playlist e começa pela faixa selecionada, de modo que uma busca vira uma lista utilizável.
- **Adicionar à fila** enfileira só o item selecionado, na playlist que está tocando.

### Favoritos e avaliações

Os comandos agem sobre o que estiver selecionado na lista; sem seleção, agem sobre a mídia que está tocando.

- `Ctrl+D`: favorita ou desfavorita.
- `Ctrl+0` a `Ctrl+5`: dá de zero a cinco estrelas.
- **Biblioteca > Anunciar marcadores da seleção**: lê favorito, avaliação e número de reproduções do item.
- **Biblioteca > Abrir favoritos em nova playlist**: monta uma playlist com tudo que você favoritou.

Os mesmos comandos estão no menu de contexto da lista (`Shift+F10`).

Favorito e avaliação aparecem ao lado do nome, na própria lista, por exemplo `Estrada — favorito, 5 estrelas`, tanto nas playlists quanto no explorador de pastas. Assim o leitor de tela fala o marcador junto com o item.

### Histórico de reprodução

O histórico mostra o que você ouviu e assistiu no KeyTune, do mais recente para o mais antigo, como o histórico do YouTube. Entram músicas e vídeos da biblioteca, o YouTube e o YouTube Music, os episódios de podcast e as rádios.

Pressione `Ctrl+Shift+H` (ou **Biblioteca > Histórico de reprodução...**). A caixa abre em **Recentes**, com o foco no item mais novo. O campo **Ver** escolhe entre três visões, e as colunas mudam junto:

- **Recentes**: uma linha por item. Ouvir de novo leva o item para o topo em vez de repetir a linha. As colunas são **Quando**, **Tipo** e **Reproduções**.
- **Todas as reproduções**: uma linha por vez que o item tocou, com **Quando**, **Parou em** e **Tipo**.
- **Mais tocadas**: uma linha por item, do mais tocado para o menos tocado, com as **Reproduções**, a **Última vez** e os **Marcadores**.

**Quando** diz o dia em palavras até uma semana atrás, por exemplo "hoje, 14:32", "ontem, 09:10" ou "segunda-feira, 20:15"; depois disso, a data. **Tipo** é arquivo local, vídeo do YouTube, YouTube Music, podcast, rádio ou link.

**Filtrar por texto** reduz a lista. `Enter` (ou **Reproduzir**) toca de novo, e **Adicionar à fila** enfileira. Em **Recentes** e **Mais tocadas**, **Remover do histórico** apaga todas as reproduções daquele item; em **Todas as reproduções**, o botão vira **Remover entrada** e tira só a reprodução selecionada. Nenhum dos dois apaga a mídia do índice. **Limpar histórico** apaga tudo, com confirmação.

Um item só entra no histórico depois de tocar o bastante para contar como ouvido (20 segundos ou um quarto da duração, o que vier antes), e as entradas mais antigas saem quando o histórico passa do limite das preferências.

Este histórico é local e não tem relação com **Salvar o que ouvi e assisti no histórico do YouTube**, que registra na sua conta do YouTube.

### Retrospectiva do ano

**Biblioteca > Retrospectiva do ano...** monta um resumo do ano a partir do histórico de reprodução: quantas reproduções, o tempo estimado de escuta, as 10 faixas e os 5 artistas mais ouvidos, o mês e o dia da semana com mais música e a primeira faixa do ano. Se houver histórico de outros anos, o KeyTune pergunta qual ano mostrar. O texto abre no leitor do KeyTune, em seções curtas. Os artistas vêm de títulos no formato "Artista - Faixa", e o tempo conta só as faixas com duração conhecida.

### Retomar de onde parou

Podcasts, audiolivros e vídeos longos voltam a tocar do ponto em que pararam. A regra é conservadora de propósito:

- vale só para arquivos locais e episódios de podcast, porque streams não têm uma linha do tempo estável entre sessões;
- vale só para mídias acima da **duração mínima** configurada (5 minutos, por padrão);
- parar dentro da **margem** configurada (30 segundos, por padrão) do começo ou do fim não cria ponto de retomada;
- chegar ao fim da faixa apaga a marca, e na próxima vez ela recomeça do início.

**Biblioteca > Continuar ouvindo** (`Ctrl+Shift+R`) abre uma playlist com tudo que ficou pela metade, do mais recente para o mais antigo, e cada item mostra onde parou. **Biblioteca > Apagar posições de retomada** limpa todas de uma vez.

### Playlists inteligentes

Uma playlist inteligente é uma regra salva, não uma lista fixa. Ela é montada toda vez que você a abre, então acompanha as mudanças de avaliação e de histórico: "cinco estrelas que não toco há 30 dias" continua certa um mês depois, sozinha.

**Biblioteca > Playlists inteligentes** lista as regras salvas, para abrir com um comando só, e **Gerenciar playlists inteligentes...** cria, edita e remove. No editor, tudo é campo de teclado, sem construtor visual:

- **Somente favoritos** e **Avaliação mínima** filtram pelos seus marcadores.
- **Sem tocar há pelo menos (dias)** acha o que anda esquecido, e **Incluir mídias nunca tocadas** decide se o que nunca tocou entra junto.
- **Reproduções mínimas** vai pelo outro lado: só o que você já ouviu bastante.
- **Limitar à pasta** restringe a uma pasta e a tudo que está abaixo dela.
- **Incluir mídias remotas** traz também links do YouTube Music e rádios, que por padrão ficam de fora.
- **Ordenar por** e **Número máximo de itens** definem o que sai e em que ordem.

Cada mudança atualiza o **Resumo da regra**, no fim da caixa, numa frase: a forma mais rápida de conferir o que a regra vai reunir antes de salvar.

## KeyTube: YouTube e YouTube Music

O KeyTube é a central do KeyTune para o YouTube Music e o YouTube comum. Nas versões até a 2.0.6 ela se chamava YouTube Music e cuidava só da música; hoje reúne também vídeos, canais, inscrições e comentários do YouTube. Abra com `Ctrl+Shift+Y` (ou **Exibir > KeyTube por aba**). Ela é uma aba separada, então você pode deixar a biblioteca local numa e o KeyTube em outra.

Para a aba funcionar, ative a integração em `Ctrl+,` > **Recursos adicionais** e conecte uma conta do YouTube. A mesma conta serve ao YouTube e ao YouTube Music.

A integração depende de como o site muda e de como o `yt-dlp` lê essas páginas. Por isso podem acontecer erros, falhas temporárias e paradas sem explicação aparente. Quando isso acontece, geralmente basta atualizar as dependências ou tentar mais tarde.

### Conta e biblioteca

A aba tem duas partes. Em cima, a seção **Conta e biblioteca**; embaixo, o campo de busca e **uma lista só**, por onde passa todo o resto: sua biblioteca, a busca e o que há dentro de cada item.

**Conta e biblioteca** mostra a conta conectada, o resumo da biblioteca carregada e a última mensagem de operação. Os botões:

- **Conectar conta...**: abre o diálogo para conectar uma conta ou renovar a autenticação salva.
- **Desconectar conta**: remove a autenticação salva nesta instalação.
- **Atualizar biblioteca**: busca de novo as playlists e mixes da conta e atualiza as avaliações de músicas visíveis na conta.
- **Nova playlist...**: cria uma playlist na sua conta. O player pede o nome e a privacidade (veja [Gerenciar playlists do YouTube Music](#gerenciar-playlists-do-youtube-music)).

**Curtir** e **Não gostei** são enviados à conta conectada, então aparecem também no YouTube Music do celular e de outros aparelhos. O KeyTune tira as faixas marcadas como não gostei das playlists e rádios da conta. Uma avaliação feita fora do KeyTune só é percebida quando a faixa volta a aparecer; **Atualizar biblioteca** força a verificação.

### A lista

A lista funciona como o explorador de pastas (veja [Como as listas funcionam](#como-as-listas-funcionam)) e começa no **Início**, com quatro itens: as pastas **YouTube** e **YouTube Music**, e **Em alta** e **Moods e gêneros**. **YouTube** reúne Recomendados do YouTube, Assistir mais tarde, Vídeos curtidos do YouTube, Histórico do YouTube, Vídeos das inscrições, Canais inscritos, Shorts e Notificações; sem a conta conectada, ela mostra só **Conectar conta do YouTube...**, que abre a conexão, e as pastas aparecem no lugar dessa linha assim que você conecta a conta. **YouTube Music** reúne Para você no YouTube Music, Suas playlists e mixes, Curtidas e Histórico do YouTube Music; sem a conta, as três da conta dão lugar à mesma linha **Conectar conta do YouTube...**. Cada um deles:

- **Suas playlists e mixes**: as da conta conectada. `Enter` abre a playlist numa aba própria, de onde dá para editá-la na conta; `Seta para a direita` mostra as faixas na própria lista. Exige conta conectada.
- **Curtidas**: as faixas curtidas (a playlist *Curtidas* da sua conta). Exige conta conectada.
- **Histórico do YouTube Music**: seu histórico de reprodução do YouTube Music. Exige conta conectada.
- **Histórico do YouTube**: os vídeos que você assistiu no YouTube, do mais recente para o mais antigo. Exige conta conectada e o YouTube.js ativado. Ao tocar com `Enter` um vídeo longo que você parou no meio, o KeyTune começa de onde a conta parou.
- **Recomendados do YouTube**: o que o YouTube sugere para você no início, como no site. Exige conta conectada e o YouTube.js ativado.
- **Para você no YouTube Music**: as fileiras do início do YouTube Music (*Escolhas rápidas*, mixes, lançamentos...). Cada fileira abre como uma pasta. Com a conta conectada, são personalizadas.
- **Assistir mais tarde**: a playlist *Assistir mais tarde* da conta. No menu **Ações...** de um vídeo, **Salvar em Assistir mais tarde** põe o vídeo nela, e **Tirar de Assistir mais tarde** o remove quando você está nesta lista. Exige conta conectada e o YouTube.js ativado.
- **Vídeos curtidos do YouTube**: os vídeos que você curtiu no YouTube. Exige conta conectada e o YouTube.js ativado.
- **Shorts**: `Enter` abre uma aba **Shorts** e toca o primeiro short da sequência que o YouTube sugere para a conta. Como no celular, cada short **repete até você passar**: a tecla de próximo item vai para o seguinte, e o KeyTune busca mais shorts quando a fila está acabando. O leitor de tela fala o título e o canal de cada um. Exige conta conectada e o YouTube.js ativado.
- **Vídeos das inscrições**: os vídeos novos dos canais em que você está inscrito, com duração, visualizações e data. Exige conta conectada e o YouTube.js ativado.
- **Canais inscritos**: os canais em que você está inscrito. Cada um abre como qualquer canal, para você escolher entre vídeos, Shorts, transmissões ao vivo, playlists e posts. Exige conta conectada e o YouTube.js ativado. Para se inscrever, cancelar ou mudar o que um canal avisa, veja [Inscrição e notificações de um canal](#inscricao-e-notificacoes-de-um-canal).
- **Notificações**: a caixa de notificações da sua conta do YouTube. Exige conta conectada e o YouTube.js ativado. Veja [Notificações do YouTube](#notificacoes-do-youtube).
- **Em alta**: *Global* e os continentes. Entre num continente, escolha o país, e as paradas e destaques em alta aparecem como playlists que você pode tocar, abrir ou salvar na biblioteca. Não exige conta.
- **Moods e gêneros**: as categorias de climas e gêneros do YouTube Music (*Foco*, *Treino*, *Pop*, *Rock*...). Entre numa categoria para ver as playlists dela. Não exige conta.

No KeyTube, vale ainda:

- `Backspace` volta um nível por vez, até o **Início**. Dá para encadear: de um artista para um álbum, de um canal para uma playlist dele.
- `Esc` fecha a aba. Ao abri-la de novo, a lista volta onde estava, no mesmo item. Uma busca não volta: ela é apagada, com o que foi aberto a partir dela, e o campo de busca fica vazio. Se o foco estava na lista quando você fechou, ele volta para a lista, e não para o campo de busca.
- Cada lista traz uma parte dos itens por vez (25, ou o que estiver em **Itens carregados por vez**, nas preferências). Ao chegar ao fim, descer mais traz a parte seguinte. **Carregar a lista inteira**, no menu **Ações...**, traz de uma vez o que falta; numa busca ou num canal, que não têm fim conhecido, para em 1000 itens por vez.
- O botão **Ações...** (ou `Shift+F10`) abre o menu do item, só com o que vale para ele, em blocos. Primeiro, o que `Enter` e as setas fazem: **Tocar** e **Adicionar sem tocar** num vídeo, numa faixa ou numa playlist; **Abrir** numa pasta, num canal ou num artista; **Ver conteúdo** numa playlist ou num álbum. Depois, o que mais dá para fazer com o item: **Ver comentários**, **Ver detalhes** e **Ir para o canal** (ou **Ir para o artista**, seguido do nome) num vídeo ou numa faixa; **Inscrição e notificações do canal...** e **Sobre o canal** num canal do YouTube; as ações de um comentário, de um post ou de uma notificação, descritas mais abaixo. Em seguida, para onde levar a seleção: **Adicionar seleção...** (numa nova playlist ou numa aberta), **Baixar seleção...**, **Salvar no YouTube Music** (playlists ou faixas compatíveis) e, numa playlist que você criou, **Excluir playlist do YouTube Music...**, com confirmação. Por último, o que vale para a lista na tela: **Escrever um comentário...** numa lista de comentários, **Carregar a lista inteira** quando ainda há itens a trazer e **Voltar à lista anterior**.
- `Shift+Enter` numa das suas playlists adiciona as faixas à playlist atual sem tocar.
- `Ctrl+Shift+B` (ou **Baixar seleção...**) baixa o que está selecionado. Com uma **playlist ou um álbum**, o KeyTune busca todas as faixas de dentro e baixa tudo. Você escolhe a pasta de destino; cada playlist ou álbum vira uma **subpasta com o nome dele**, e as faixas e vídeos avulsos ficam na própria pasta, inclusive numa seleção mista. Duas listas com o mesmo nome ganham pastas separadas (*Mix* e *Mix (2)*), e uma faixa que está em duas playlists é baixada nas duas, para cada pasta ficar completa.

Logo acima da lista, uma linha diz onde você está e quantos itens há (por exemplo, *Em alta — Europa: 24 itens*).

### Buscar e abrir links

- **Buscar ou colar link** (`Alt+U`): digite o que procura e pressione `Enter`. Os resultados entram por cima do **Início**, e `Backspace` volta para ele.
- **Colar um link**: um link de playlist, mix ou vídeo do YouTube Music ou do YouTube colado nesse campo é aberto com `Enter`, em vez de ser pesquisado.
- **Onde buscar** (`Alt+O`) e **Tipo** (`Alt+T`): duas caixas ao lado do campo. **Onde buscar** escolhe onde buscar (*YouTube Music* ou *YouTube*) e **Tipo**, o que buscar ali. Nas duas, a primeira letra pula para a opção.
    - No *YouTube Music*: *Músicas* (faixas do catálogo), *Vídeos* (videoclipes e vídeos do YouTube Music), *Álbuns* (álbuns, singles e EPs), *Artistas* e *Playlists* (do catálogo do YouTube Music).
    - No *YouTube*: *Vídeos* (em geral, sem exigir conta), *Canais* e *Playlists*.
- **Dentro de um canal ou artista**: ao entrar, a lista mostra primeiro o que há para ver. Num canal do YouTube: *Vídeos*, *Shorts*, *Ao vivo*, *Playlists* e *Posts*, seguidos de **Buscar neste canal...**, **Inscrição e notificações do canal...** e **Sobre o canal**. **Buscar neste canal...** pede um texto e lista os vídeos do canal que batem com ele. Num artista do YouTube Music: *Músicas*, *Álbuns*, *Singles e EPs*, *Vídeos* e *Artistas parecidos*. Entre no que quiser; `Backspace` volta para escolher outro.

### Abrir no KeyTune os links do YouTube clicados em outros programas

No Windows, o KeyTune pode abrir os links do YouTube e do YouTube Music que você clica no WhatsApp, no e-mail ou em qualquer outro programa: o vídeo começa a tocar no player, sem passar pelo navegador.

Saiba que isso é um contorno. O Windows não deixa um programa abrir só os links de um site: ou ele recebe todos os links `http` e `https`, ou nenhum. Então o KeyTune se registra como navegador. Quando ele é o navegador padrão, todo link passa por ele, e o KeyTune fica só com os do YouTube. Todos os outros links continuam indo normalmente para o navegador que você usava antes, ou para o que você escolher em **Navegador para os outros links**. A diferença que você pode notar é uma fração de segundo a mais para o navegador abrir.

O KeyTune toca links de vídeo (`watch`, `youtu.be`, Shorts, ao vivo) e de playlist (`playlist?list=`). Um vídeo aberto de dentro de uma playlist toca só o vídeo. Canais, buscas e a página inicial do YouTube abrem no navegador.

Para ativar:

1. Abra as preferências com `Ctrl+,` e fique na aba **Geral**.
2. Em **Links do YouTube**, escolha em **Navegador para os outros links** quem recebe o resto. **O navegador padrão anterior** é o que era o padrão antes do KeyTune.
3. Pressione **Definir o KeyTune como navegador padrão...** e confirme. As configurações de **Aplicativos padrão** do Windows abrem na página do KeyTune.
4. Escolha o KeyTune para **HTTP** e **HTTPS**.
5. Volte ao KeyTune e pressione **Salvar**.

No instalador, a opção **Oferecer o KeyTune como navegador** faz o registro na instalação; ela vem desmarcada. Mesmo com ela marcada, o KeyTune só vira o padrão quando você o escolhe no Windows.

Para desfazer, escolha outro navegador como padrão em **Configurações > Aplicativos > Aplicativos padrão** do Windows. Para tirar o KeyTune também da lista de navegadores, use **Parar de receber links** em **Preferências > Geral**.

Se nenhum navegador aceitar um link que não é do YouTube, o KeyTune avisa e pede para escolher outro navegador padrão.

### Detalhes de vídeos e músicas

**Ver detalhes**, no menu **Ações...** (ou no menu de contexto da playlist, para um item do YouTube), abre uma caixa de leitura com título, canal e inscritos, duração, visualizações, curtidas, data de publicação e a descrição inteira. Para a mídia que está tocando, use `Ctrl+Shift+I` (**Reprodução > YouTube > Ver detalhes da mídia atual**). O botão **Ir para o canal**, ou **Ir para o artista** numa faixa do YouTube Music, abre o canal ou o artista no KeyTube; o mesmo comando está no menu **Ações...**.

### Comentários

**Ver comentários**, no menu **Ações...** de um vídeo ou de uma música, abre os comentários na própria lista, por cima do que você via; `Backspace` volta. Para a mídia que está tocando, use `Ctrl+Shift+M` (**Reprodução > YouTube > Ver comentários da mídia atual**), que abre a aba já nos comentários.

- Cada linha traz o autor, o texto, a data, as curtidas e quantas respostas há. O comentário fixado pelo canal vem marcado como *fixado*.
- `Enter` abre o comentário inteiro numa caixa de leitura; `Esc` fecha.
- `Seta para a direita`, num comentário com respostas, abre as respostas.

Com o YouTube.js ativado (**Preferências > Recursos adicionais**), os comentários chegam em menos de um segundo, no idioma do conteúdo, com paginação e respostas. Sem ele, o KeyTune usa o yt-dlp, que é mais lento, traz só os 20 primeiros comentários, sem respostas, e com datas em inglês.

### Escrever, responder e avaliar comentários

Com a conta conectada e o YouTube.js ativado, os comentários chegam pela sua conta e o menu **Ações...** ganha o que dá para fazer com ela. O que você escreve é publicado no YouTube com o seu nome.

- **Escrever um comentário...**: é a primeira linha da lista de comentários. `Enter` abre uma caixa para o texto e publica no vídeo, na música ou no post de que a lista trata. O mesmo comando fica no fim do menu **Ações...**, para quando você já desceu na lista. A linha só aparece onde a sua conta pode comentar.
- **Responder...**: publica uma resposta ao comentário selecionado.
- **Curtir o comentário** e **Não gostei do comentário**: avaliam o comentário. Depois, a linha diz *você curtiu* ou *você não gostou*, e o menu passa a oferecer **Remover a curtida** ou **Remover o não gostei**.
- **Editar o meu comentário...** e **Apagar o meu comentário...**: aparecem só nos comentários que o YouTube reconhece como seus, marcados com *seu comentário*. Apagar pede confirmação e não pode ser desfeito.

Na caixa de texto, `Enter` quebra a linha; vá com `Tab` até **OK** para enviar, ou pressione `Esc` para desistir. Alguns comentários não aceitam resposta, e neles **Responder...** não aparece. Sem a conta, ou quando o YouTube recusa a conta, os comentários continuam aparecendo, só para leitura.

**Ordenar pelos mais recentes**, no fim do menu **Ações...** de uma lista de comentários, troca os comentários principais pelos mais recentes; **Ordenar pelos principais** volta. Só vale com o YouTube.js ativado.

### Notificações do YouTube

**Notificações**, no **Início** do KeyTube (ou **Exibir > Notificações do YouTube**), mostra a caixa de notificações da sua conta: vídeos novos dos canais com o sino ligado, respostas aos seus comentários e o que mais o YouTube avisar. Exige conta conectada e o YouTube.js ativado.

- Cada linha traz o texto da notificação, quando ela chegou e *não lida*, se for o caso.
- `Enter` toca o vídeo de que a notificação fala e a marca como lida. `Shift+Enter` adiciona o vídeo à playlist sem tocar.
- `Seta para a direita`, na notificação de um comentário ou de uma resposta, abre os comentários do vídeo começando pela conversa de que ela fala.
- No menu **Ações...**: **Marcar como lida**, **Ocultar esta notificação** (que a tira da sua caixa no YouTube), **Ver comentários** e **Ver detalhes**.

O KeyTune também avisa quando chega notificação nova: ele consulta a caixa a cada 15 minutos e fala o que chegou, por exemplo *Nova notificação do YouTube: Canal enviou o vídeo...*. O intervalo fica em **Preferências > KeyTube > Avisar das notificações novas**, onde também dá para desligar o aviso. O YouTube não entrega as notificações na hora para o KeyTune, então o aviso pode demorar até o intervalo escolhido. Na primeira consulta, ele só toma nota do que já estava na caixa, sem falar nada. Com o KeyTune minimizado, na bandeja ou atrás de outra janela, o aviso sai como notificação do Windows: fica na central de notificações, o leitor de tela o lê de lá, e ativá-lo abre a lista de notificações. Para ouvir sempre pelo KeyTune, desligue **Usar a notificação do Windows com o KeyTune em segundo plano**.

O comando **Notificações do YouTube** não tem atalho de fábrica; para dar um a ele, use **Configurações > Personalizar teclado**.

### Inscrição e notificações de um canal

**Inscrição e notificações do canal...** consulta a sua inscrição num canal do YouTube e deixa mudá-la. O comando é uma das linhas de dentro do canal, depois de **Posts**, e também está no menu **Ações...** do canal, numa busca ou em **Canais inscritos**. A partir de um vídeo, use **Ir para o canal** e escolha a linha. Exige conta conectada e o YouTube.js ativado.

- Se você não está inscrito, o KeyTune pergunta se quer se inscrever.
- Se já está, ele mostra o que o canal avisa e deixa escolher entre **Receber todas as notificações**, **Receber notificações personalizadas**, **Não receber notificações** e **Cancelar a inscrição**.

**Sobre o canal**, nos mesmos lugares, abre uma caixa de leitura com a descrição do canal, os inscritos, a quantidade de vídeos, as visualizações, o país, a data de entrada e os links.

### Posts dos canais

Dentro de um canal do YouTube, **Posts** lista o que o canal publicou na aba de posts (a antiga comunidade). Não exige conta, só o YouTube.js ativado.

- Cada linha traz o canal, o texto, a data, as curtidas e quantos comentários há. Um post com vídeo, enquete ou imagem diz isso na linha.
- `Enter` abre o post inteiro numa caixa de leitura, com os botões **Ver comentários** e, quando há vídeo, **Tocar o vídeo do post**.
- `Seta para a direita` abre os comentários do post, que funcionam como os de um vídeo.

Com a conta conectada, um post com enquete traz **Votar na enquete...**, no menu **Ações...** e na caixa de leitura do post: escolha a opção e confirme. Votar em outra opção troca o voto. As imagens dos posts não são mostradas.

### Capítulos e transcrição

No menu **Ações...** de um vídeo do YouTube, **Ver capítulos** abre a lista de capítulos dele, na própria lista; `Enter` num capítulo toca o vídeo a partir daquele ponto. **Ver transcrição** abre a legenda do vídeo como texto, com o tempo de cada fala, numa caixa de leitura. O KeyTune usa a legenda do autor no seu idioma e, sem ela, a gerada no idioma original do vídeo.

Para o vídeo que está tocando, `Ctrl+Alt+P` (ou **Reprodução > Capítulos, marcadores e repetição A-B > Ver capítulos da mídia atual...**) abre a lista de capítulos sem sair do player; veja [Capítulos](#capitulos). **Reprodução > YouTube > Ver transcrição da mídia atual** não tem atalho de fábrica; para dar um a ela, use **Configurações > Personalizar teclado**.

#### SponsorBlock

O SponsorBlock é uma base aberta onde a comunidade marca trechos dos vídeos do YouTube: patrocínios, pedidos de inscrição, aberturas, ganchos e trechos sem música em clipes. Com **Preferências > KeyTube > SponsorBlock** ligado, o KeyTune pula esses trechos (ou só tira o som, quando a comunidade marcou o trecho para silenciar), toca um som curto (o "Trecho do SponsorBlock pulado", em **Preferências > Acessibilidade > Sons de aviso**) e fala o que pulou. No mesmo grupo você escolhe as categorias e se o KeyTube pula sozinho ou só avisa. A opção vem desligada. Se o SponsorBlock não responder, o KeyTune tenta de novo algumas vezes enquanto o vídeo toca.

Os comandos ficam em **Reprodução > YouTube > SponsorBlock**: **Pular o trecho avisado** (`Ctrl+J`, no modo "Só avisar") e **Voltar ao último trecho pulado** (`Ctrl+Shift+J`), para quando o trecho estiver errado.

Para ajudar o SponsorBlock, ligue **Ajudar o SponsorBlock: enviar trechos novos e votar**. Aí você usa **Marcar início de um trecho** (`Ctrl+[`) e, no fim dele, **Marcar fim e enviar o trecho...** (`Ctrl+]`), que pede a categoria. **Votar: último trecho está certo** (`Ctrl+U`) e **está errado** (`Ctrl+Shift+U`) avaliam o último trecho que passou. O KeyTune cria um identificador anônimo para os seus envios. Para trocar esses atalhos, use **Configurações > Personalizar teclado**. Os dados são do SponsorBlock (sponsor.ajay.app), sob a licença CC BY-NC-SA 4.0.

Os vídeos longos do YouTube também voltam de onde você parou, como os podcasts: a posição é guardada entre as sessões, e **Continuar ouvindo** os lista. Um vídeo que a conta deixou no meio, em qualquer lista do YouTube, começa de onde ela parou e o KeyTune avisa a posição. Isso segue as regras de [Retomar de onde parou](#retomar-de-onde-parou): o vídeo precisa passar da duração mínima e a posição precisa estar fora da margem do começo e do fim, então uma música ouvida pela metade no navegador recomeça do início. Depois que o vídeo toca no KeyTune, vale a posição guardada aqui. Com a conta conectada, o YouTube.js ativado e **Salvar o que ouvi e assisti no histórico do YouTube** ligado, ele também informa ao YouTube até onde você assistiu, a cada meio minuto e quando o vídeo sai. Um vídeo que chegou à margem do fim conta como assistido até o fim. O celular, a TV e o site mostram o vídeo no mesmo ponto.

### Chat ao vivo

Numa transmissão que está no ar, **Ver o chat ao vivo**, no menu **Ações...**, abre o chat na própria lista. Para a transmissão que está tocando, use **Reprodução > YouTube > Ver chat ao vivo da mídia atual**. Exige o YouTube.js ativado.

- A lista traz as mensagens mais recentes e cresce sozinha: o KeyTune busca as novas a cada 4 segundos e as põe no fim, guardando as últimas 500.
- As mensagens que chegam são faladas, no máximo três por vez num chat movimentado. **Parar de falar as mensagens do chat**, no menu **Ações...**, desliga a fala; a lista continua crescendo.
- `Enter` abre a mensagem inteira numa caixa de leitura.
- **Enviar uma mensagem...**, a última linha da lista, depois das mensagens mais novas, envia uma mensagem com a sua conta. A lista abre nela: `Seta para cima` lê a mensagem mais recente, sem precisar descer até o fim. Só aparece com a conta conectada. Quando o chat não aceita mensagens da sua conta (só para inscritos ou só para membros, por exemplo), a linha diz **Você não pode escrever neste chat** e o motivo que o YouTube dá.
- `Backspace` sai do chat e para de acompanhá-lo. Quando a transmissão acaba, o KeyTune avisa.

O comando **Ver chat ao vivo da mídia atual** não tem atalho de fábrica; para dar um a ele, use **Configurações > Personalizar teclado**.

### Idioma do áudio

**Reprodução > Áudio e legendas > Escolher faixa de áudio...** troca o áudio sem voltar ao início. Em arquivos locais, a lista mostra título, idioma e canais quando disponíveis, como **Português · 2.0** ou **Inglês · 5.1**. No YouTube, a lista mostra o áudio original e as dublagens, e a escolha vale para aquele vídeo até você fechar o KeyTune. Para definir o idioma preferido para os vídeos, use **Áudio dos vídeos dublados** nas preferências.

### Transmissões ao vivo

Cole o link de uma transmissão ao vivo do YouTube no campo **Buscar ou colar link** (ou use `Ctrl+V`, como em qualquer link). O KeyTune reconhece a transmissão sozinho.

- Ela toca no momento atual, sem retomar de uma posição salva. A barra de tempo mostra um rótulo fixo no lugar da duração, e `T` informa há quanto tempo você está assistindo.
- Com a saída de vídeo ligada, a imagem aparece na área do player, limitada a 720p. Com **Desativar saída de vídeo** marcado, a transmissão toca só o áudio, na variante mais leve. `Ctrl+Alt+V` alterna a saída de vídeo e reinicia a transmissão no novo modo.
- Não dá para avançar, voltar nem ir ao início ou ao fim. Pausar e retomar continua de onde parou.
- Se a conexão cair, o player tenta reconectar até três vezes e avisa. Se a transmissão já tiver terminado, o player avisa em vez de tocar a gravação desde o começo.
- Uma transmissão agendada que ainda não começou avisa; tente de novo quando ela iniciar.
- Transmissões ao vivo ficam fora do AutoDJ e do crossfade, não têm letra e não geram ponto de retomada.

### Rádio a partir da faixa atual

Com uma música do YouTube Music tocando, pressione `Ctrl+R` (ou use **Reprodução > YouTube > Iniciar rádio desta faixa**). O KeyTune abre uma aba nova, mantém a posição da reprodução e põe a faixa atual como item 1, sem continuar a fila da rádio anterior. Num vídeo do YouTube comum, a rádio e a reprodução de relacionados usam os vídeos que o próprio YouTube sugere depois dele.

O KeyTune evita repetir faixas da playlist de origem e das últimas rádios que você abriu. Como quem escolhe os candidatos é o YouTube Music, não há garantia de músicas diferentes; se não houver novidades, a aba nova fica só com a faixa inicial.

Não confunda com as [rádios online](#radios-online), que são estações de rádio de verdade.

### Gerenciar playlists do YouTube Music

Além de abrir e salvar playlists, o KeyTune edita suas playlists direto na conta conectada. Tudo isto exige conta conectada e muda a playlist **na sua conta do YouTube Music**. Excluir não tem volta pelo player.

**Adicionar faixas.** Selecione uma ou mais faixas do YouTube Music (na playlist atual ou nos resultados da busca) e use **Adicionar à playlist do YouTube Music...** no menu de contexto (`Shift+F10`). Para adicionar a faixa que está tocando, pressione `Ctrl+Shift+A`. Aparece a lista das suas playlists editáveis; mixes e rádios personalizadas não entram porque não aceitam edição. No topo há **Criar nova playlist...**, que cria uma playlist já com a seleção.

**Remover faixas.** Com uma playlist sua aberta na aba atual, selecione as faixas e use **Remover da playlist do YouTube Music** no menu de contexto. O player pede confirmação. A remoção só é oferecida em playlists que você criou ou em que é colaborador.

**Criar uma playlist.** Use **Nova playlist...** (na seção *Playlists e mixes*) para criar uma vazia, ou **Criar nova playlist...** no diálogo de adicionar faixas para criar já com a seleção. Nos dois casos o player pede o **nome** e a **privacidade**: *Privada* (só você vê), *Não listada* (visível para quem tiver o link) ou *Pública* (aparece no seu perfil e pode surgir em buscas). O padrão é Privada.

**Excluir uma playlist.** Selecione a playlist em *Playlists e mixes* e use **Excluir playlist...**. Só dá para excluir playlists que você criou.

### Conectar a conta

Para usar a sua biblioteca (playlists salvas, histórico, curtidas e avaliações), conecte uma conta. O KeyTune não pede a sua senha: ele usa os cookies do navegador em que você entrou no YouTube.

Abra o KeyTube (`Ctrl+Shift+Y`) e, na seção **Conta e biblioteca**, ative **Conectar conta...**. O diálogo **Conectar ao YouTube** tem três modos:

1. **Informar manualmente (arquivo ou texto)**: o modo padrão e o que dura. Você exporta um `cookies.txt` de uma janela anônima e escolhe o arquivo.
2. **Entrar pelo navegador do KeyTune**: o KeyTune abre um navegador num perfil separado, você entra na conta e fecha a janela. Não precisa de extensão.
3. **Exportar do navegador instalado**: mais rápido, mas a conexão cai quando você volta a usar o YouTube nesse navegador.

O botão **Como exportar os cookies...** abre um resumo destas instruções numa caixa de leitura.

#### O que são cookies

Cookies são pequenos arquivos de texto que os navegadores guardam para lembrar preferências e logins. Quando você entra no YouTube Music, o navegador salva cookies com a sua autenticação. Ao conectar a conta no KeyTune, o aplicativo usa essa sessão para acessar a sua biblioteca.

#### Por que a conexão cai: a troca de cookies

Por segurança, o YouTube troca os cookies da conta com frequência enquanto você usa o site. Quando o navegador recebe os cookies novos, os que o KeyTune guardou deixam de valer, e a conta aparece como desconectada, mesmo que ontem estivesse funcionando. Não é defeito do KeyTune nem da sua conta.

A troca só acontece numa sessão que continua sendo usada. Por isso o caminho que dura é exportar os cookies de uma sessão que o navegador nunca mais vai abrir: uma janela anônima, fechada logo depois da exportação.

Quando os cookies deixam de valer, o KeyTune avisa que o YouTube não os aceita mais. Conecte de novo com um arquivo novo; o antigo não volta a funcionar.

#### Conectar com um cookies.txt (recomendado)

**Antes de começar**, instale no navegador a extensão [Get cookies.txt LOCALLY](https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc).

**1. Ativar a extensão em janelas anônimas.**

1. Pressione `Ctrl+L` para focar a barra de endereços.
2. Pressione `Escape` para sair da caixa de edição da barra de endereços.
3. Pressione `Alt+F` para abrir o menu do navegador.
4. Com as setas, vá até **Extensões**, abra o submenu com `Enter` e escolha **Gerenciar extensões**.
5. Ache **Get cookies.txt LOCALLY** e clique em **Detalhes** (ou "Saiba mais").
6. Na página de detalhes, ative **Permitir em abas privadas** (ou **Permitir em navegação anônima**).
7. Feche a página e volte ao navegador.

**2. Entrar e exportar os cookies.**

1. Abra uma janela anônima (`Ctrl+Shift+N` ou `Ctrl+Shift+P`). Ela deve ser a única janela anônima aberta.
2. Vá para [music.youtube.com](https://music.youtube.com/) e entre com a sua conta Google.
3. Abra a extensão **Get cookies.txt LOCALLY** e clique em **Exportar** (ou **Download**) para salvar o `cookies.txt`.
4. Feche a janela anônima sem abrir mais nada nela.

Isso costuma bastar. Se a conta cair mesmo assim, repita a exportação com um passo a mais, recomendado pelo `yt-dlp`: depois de entrar na conta e antes de exportar, pressione `Ctrl+L`, digite `youtube.com/robots.txt` e pressione `Enter`. Abre uma página só de texto; não precisa fazer nada nela. Exporte os cookies com essa página aberta e feche a janela.

**3. Importar no KeyTune.**

1. No diálogo **Conectar ao YouTube**, deixe **Informar manualmente (arquivo ou texto)** escolhido.
2. Em **Arquivo de conexão**, escolha o `cookies.txt` baixado e ative **Conectar**.

No lugar do arquivo, você também pode colar em **Dados copiados do navegador** o conteúdo do `cookies.txt`, os cabeçalhos HTTP de um pedido do YouTube Music ou só o valor do cabeçalho `Cookie`.

#### Entrar pelo navegador do KeyTune (Windows)

Use este modo se não quiser instalar a extensão, principalmente se você só tem Chrome, Edge ou Brave: nesses navegadores a exportação direta costuma falhar pela proteção dos cookies. Você entra na conta numa janela que o próprio KeyTune abre, e ele lê os cookies dali.

1. No diálogo **Conectar ao YouTube**, escolha **Entrar pelo navegador do KeyTune** e ative **Conectar**.
2. O KeyTune abre o Chrome ou o Brave, ou o Edge se não houver nenhum dos dois, num perfil novo e separado, já em **music.youtube.com**. Entre na sua conta.
3. Feche a janela do navegador para concluir, com `Alt+F4`, por exemplo.

O KeyTune então lê os cookies desse perfil, sem abrir outra janela, guarda só os do YouTube, apaga o perfil e volta para a frente com a conta conectada. Se o Windows não deixar a janela voltar, o botão do KeyTune pisca na barra de tarefas. O KeyTune espera até 10 minutos pelo login, e fechar a janela sem entrar na conta cancela a conexão.

Como nenhum navegador volta a usar essa sessão, a conexão dura como a do `cookies.txt` de uma janela anônima. Ela ainda pode cair quando o YouTube trocar os cookies, como em [Por que a conexão cai](#por-que-a-conexao-cai-a-troca-de-cookies). Se o KeyTune avisar que não conseguiu abrir o navegador, feche todas as janelas desse navegador e tente de novo.

#### Conectar pelo navegador instalado

Use este modo se não quiser instalar a extensão. Ele copia a sessão normal do navegador pelo `yt-dlp`, então vale o que está em [Por que a conexão cai](#por-que-a-conexao-cai-a-troca-de-cookies): a conexão dura enquanto você não usar o YouTube nesse navegador. Funciona melhor com um navegador em que você não assiste YouTube.

1. Entre na sua conta no [YouTube Music](https://music.youtube.com/) nesse navegador e feche-o por completo.
2. No diálogo **Conectar ao YouTube**, escolha **Exportar do navegador instalado**.
3. Escolha o navegador na lista e ative **Conectar**.

Entre os navegadores instalados, o Firefox é o que funciona melhor. No Windows, Chrome, Edge e Brave protegem os cookies de um jeito que o `yt-dlp` não consegue abrir, e a exportação costuma falhar; nesse caso use o Firefox ou [Entrar pelo navegador do KeyTune](#entrar-pelo-navegador-do-keytune-windows).

#### Mais de uma conta Google

Se a sessão tiver mais de uma conta Google, o KeyTune pergunta qual usar logo depois de conectar. A biblioteca e as inscrições passam a ser dessa conta. Para trocar depois, ative **Atualizar acesso...** e conecte de novo.

#### Segurança

O `cookies.txt` guarda a autenticação da sua conta. Por isso:

- use o arquivo só no seu computador;
- não o compartilhe com ninguém;
- apague-o depois de importar, se quiser: a cópia interna do KeyTune tem só os cookies do YouTube necessários para a conexão;
- ao desconectar a conta no KeyTune, os cookies guardados são removidos.

### Atalhos do KeyTube

- `Ctrl+Shift+Y`: abrir o KeyTube
- `Ctrl+R`: iniciar uma rádio a partir da faixa atual
- `Ctrl+Shift+A`: adicionar a mídia atual a uma playlist do YouTube Music
- `Ctrl+Shift+I`: ver os detalhes da mídia atual
- `Ctrl+Shift+M`: ver os comentários da mídia atual
- `Ctrl+L`: curtir a mídia atual
- `Ctrl+Shift+L`: marcar a mídia atual como não gostei (e pular para a próxima faixa)
- `A`: ligar ou desligar o conteúdo relacionado ao fim da playlist
- `Ctrl+J`: pular o trecho do SponsorBlock avisado; `Ctrl+Shift+J`: voltar ao último trecho pulado
- `Ctrl+[` e `Ctrl+]`: marcar o início e o fim de um trecho para enviar ao SponsorBlock
- `Ctrl+U` e `Ctrl+Shift+U`: votar que o último trecho do SponsorBlock está certo ou errado
- `Enter` no campo de busca: pesquisar; com resultados, o foco vai para a lista
- `Esc`: fechar a aba, quando ela estiver em foco

## Rádios online

`Ctrl+Shift+N` (ou **Exibir > Rádios online por aba**) abre uma aba para ouvir rádios de todo o mundo. As estações vêm do [Radio Browser](https://www.radio-browser.info/), um diretório aberto mantido pela comunidade. Não é preciso conta nem ativar nada em **Recursos adicionais**: as rádios tocam direto, sem passar pelo `yt-dlp`.

A aba tem um campo de busca e, embaixo, uma lista só, que funciona como o explorador de pastas e como a lista do KeyTube: você entra nos itens e volta.

### O início

A lista começa no **Início**, com estes itens:

- **Rádios favoritas**: as que você marcou com `Ctrl+D`.
- **Ouvidas recentemente**: as últimas rádios que você tocou.
- **Rádios do seu país**: as do país que o KeyTune usa como o seu. Por padrão é o do Windows; você pode escolher outro em **Preferências > Rádios e podcasts**, em **País das rádios**, ou no menu de ações do país, dentro da aba (**Definir ... como o meu país**).
- **Mais ouvidas no mundo**.
- **Países**: escolha um país e veja as **Mais ouvidas**, **Todas, em ordem alfabética** ou **Por estado ou região**.
- **Gêneros**: escolha um gênero para ver as rádios dele.
- **Idiomas**: escolha um idioma para ver todas as rádios dele numa lista só, das mais ouvidas para as menos. O diretório escreve o mesmo idioma de vários jeitos ("portuguese", "brazilian portuguese", "português", "pt-br"); o KeyTune junta todos num item só, com o nome no idioma da interface, então o **Português** reúne as rádios do Brasil, de Portugal e de outros países. Um idioma que o KeyTune não reconhece aparece como o diretório o escreveu.

### Teclas e ações

Além das teclas de [Como as listas funcionam](#como-as-listas-funcionam):

- `Ctrl+D`: adiciona a rádio às favoritas ou a tira delas. É o mesmo favorito das playlists, e a lista marca a rádio como "favorita".
- `Ctrl+C`: copia o endereço do stream da rádio selecionada.
- `Esc`: fecha a aba. Ao abri-la de novo, a lista volta onde estava, no mesmo item. Se o foco estava na lista quando você fechou, ele volta para a lista, e não para o campo de busca.
- O botão **Ações...** abre o menu com **Tocar**, **Adicionar sem tocar**, **Ver conteúdo**, **Voltar à lista anterior**, **Adicionar rádio manualmente...**, **Adicionar rádio ao diretório...**, **Adicionar às favoritas** (ou **Remover das favoritas**), **Ver detalhes da rádio**, **Abrir o site da rádio no navegador**, **Copiar o endereço do stream** e **Votar nesta rádio no diretório**. Com uma rádio tocando, o menu também deixa favoritá-la mesmo que ela não esteja selecionada.

**Ver detalhes da rádio** abre uma caixa de leitura com nome, país, estado ou região, idioma, gêneros, qualidade (codec e taxa de bits), votos, ouvintes nas últimas 24 horas, site e endereço do stream, com um botão para abrir o site. **Votar nesta rádio no diretório** registra o seu voto no Radio Browser.

### Buscar e colar endereços

Digite o nome de uma rádio no campo **Buscar rádio ou colar endereço** (`Alt+U`) e pressione `Enter`. A caixa **Onde buscar** (`Alt+O`) escolhe onde procurar: **Todo o mundo** ou só o seu país. Se você colar no campo o endereço de um stream, ele toca direto, sem busca, mas sem ir para as favoritas.

### Adicionar rádio manualmente

Quando uma rádio não estiver no diretório do Radio Browser, o botão **Adicionar rádio manualmente...** (alcançável com `Tab`, logo após o campo de busca, ou pelo menu **Ações...**) abre uma caixa com dois campos: o **nome** da rádio e o **endereço do stream ou de um arquivo M3U**. Ao confirmar com **OK**, a rádio é cadastrada e vai direto para as **Rádios favoritas**, e o KeyTune avisa com um anúncio de status. Ela fica só nas suas favoritas: o diretório público não recebe esse cadastro.

### Publicar uma rádio no diretório

Dá para cadastrar uma rádio no diretório público do Radio Browser, para outras pessoas a encontrarem. O cadastro fica público, e o KeyTune não consegue desfazê-lo nem editá-lo.

1. Na aba **Rádios online**, escolha **Adicionar rádio ao diretório...** (o botão ao lado de **Adicionar rádio manualmente...**, ou o mesmo item no menu **Ações...**).
2. Preencha o **nome** (até 400 caracteres) e o **endereço do stream**, que começa com `http://` ou `https://`.
3. Confira o **código do país**: ele já vem com o seu país, pode ficar em branco ou ter duas letras.
4. Se quiser, preencha **códigos de idioma**, **gêneros**, **site** e **endereço do ícone**. Site e ícone, se preenchidos, também começam com `http://` ou `https://`.
5. Confirme com **OK**. O KeyTune abre **Dados do cadastro**: o que será enviado, um por linha, para reler e copiar, e o aviso de que o cadastro é público. A pergunta **Publicar no diretório?** fica com **Não** marcado. Enter nesse texto não publica. Escolha **Sim** para enviar. **Não** ou Esc volta ao formulário com os campos como você deixou.

O KeyTune anuncia que está enviando. Se aquele endereço já estiver no diretório, ele fala o nome da rádio existente e não envia. Se o diretório recusar, a verificação falhar ou a resposta não chegar depois do envio, ele mostra o que aconteceu e pergunta **Voltar ao formulário?**, com **Não** marcado. Só se você escolher **Sim** a caixa abre de novo, com os campos como você deixou. Quando a resposta não chega, não dá para saber se a rádio foi gravada: procure por ela antes de tentar de novo.

Quando só uma rádio está selecionada e ela ainda não tem cadastro no diretório, o nome e o endereço já vêm preenchidos.

### Como a rádio toca

A rádio entra na playlist atual com o nome da estação. Ela toca como uma transmissão ao vivo só de áudio: não dá para avançar nem voltar, e ela fica fora do AutoDJ e do crossfade.

A música que a estação anuncia aparece na barra de status, no formato *Estação: título*, e entra no anúncio de status (`S`). As recentes saem do histórico de reprodução.

## Podcasts

`Ctrl+Shift+P` (ou **Exibir > Podcasts por aba**) abre uma aba para buscar, assinar e ouvir podcasts. A busca usa o diretório gratuito de podcasts da Apple, e os episódios vêm direto do feed de cada podcast. Não é preciso conta nem ativar nada em **Recursos adicionais**.

A aba segue o modelo das rádios online: um campo de busca e, embaixo, uma lista só, em que você entra nos itens e volta.

### O início

A lista começa no **Início**, com estes itens:

- **Minhas assinaturas**: os podcasts que você assinou com `Ctrl+D`, com o número deles.
- **Episódios novos das assinaturas**: os episódios mais novos de todas as assinaturas juntos, do mais recente para o mais antigo. Se um feed não responder, os outros aparecem mesmo assim.
- **Continuar ouvindo**: os episódios que ficaram pela metade, com o número deles.
- **Ouvidos recentemente**: os últimos episódios que você tocou.
- **Mais populares em**: os podcasts mais ouvidos no país selecionado em **Preferências > Rádios e podcasts > País dos podcasts**.

Abra **Países** no início da aba e pressione `Enter` no país desejado para ver os mais populares de lá. Enquanto estiver nessa lista ou em uma tela aberta a partir dela, a busca usa o catálogo desse país. Use `Backspace` para voltar. O país padrão fica salvo nas preferências.

Ao entrar num podcast, a lista mostra os episódios dele, do mais novo para o mais antigo. Cada episódio diz a data e a duração, e a lista avisa quando ele parou no meio ("parou em 12:30") ou já foi ouvido. Um podcast que você assina aparece como "assinado".

### Teclas e ações

Além das teclas de [Como as listas funcionam](#como-as-listas-funcionam):

- `Enter` num episódio: toca. `Shift+Enter` adiciona à playlist atual sem tocar. Num podcast, `Enter` mostra os episódios.
- `Ctrl+D`: assina o podcast selecionado ou cancela a assinatura. Num episódio, vale para o podcast dele.
- `Ctrl+C`: copia o endereço do feed, num podcast, ou o do arquivo, num episódio.
- `F5`: atualiza a lista, lendo o feed de novo. Sem isso, um feed lido há menos de 15 minutos não é baixado outra vez.
- `Ctrl+Shift+B`: baixa os episódios selecionados.
- `Esc`: fecha a aba. Ao abri-la de novo, a lista volta onde estava, no mesmo item, e o foco volta para a lista se estava nela quando você fechou.
- O botão **Ações...** (ou `Shift+F10` na lista) abre o menu com **Tocar**, **Adicionar sem tocar**, **Ver conteúdo**, **Voltar à lista anterior**, **Atualizar a lista**, **Assinar** (ou **Cancelar a assinatura**), **Ver detalhes**, **Copiar o endereço**, **Baixar os episódios selecionados**, **Recomeçar do início os episódios selecionados**, **Importar assinaturas (OPML)...**, **Exportar assinaturas (OPML)...** e, com um episódio tocando, **Abrir o podcast do episódio que está tocando**.

**Ver detalhes** abre uma caixa de leitura. Num podcast, ela mostra nome, autor, gênero, número de episódios, site, endereço do feed e a descrição, com um botão para abrir o site. Num episódio, mostra o podcast, a data, a duração, se é áudio ou vídeo, o tamanho, a página do episódio, o endereço do arquivo e a descrição, com um botão para abrir a página.

### Buscar e colar o endereço de um feed

Digite o nome de um podcast no campo de busca (`Alt+U`) e pressione `Enter`. A caixa **Buscar por** (`Alt+P`) escolhe o que procurar: **Podcasts** ou **Episódios**. A busca usa o **País dos podcasts**. A opção **Seguir as rádios online** usa o país configurado em **Preferências > Rádios e podcasts**.

Um podcast que não está no diretório da Apple também funciona: cole no campo o endereço do feed (começa com `http://` ou `https://`) e pressione `Enter`. A lista abre os episódios dele, e você pode assiná-lo com `Ctrl+D`.

### Importar e exportar assinaturas

OPML é o formato que os aplicativos de podcast usam para levar as assinaturas de um para o outro.

- **Importar assinaturas (OPML)...** (o botão logo depois do campo **Buscar por**, ou o mesmo item no menu **Ações...**) lê um arquivo `.opml` ou `.xml` e assina os podcasts dele. O KeyTune diz quantos foram assinados e quantos você já assinava.
- **Exportar assinaturas (OPML)...** grava todas as suas assinaturas num arquivo, por padrão `keytune-podcasts.opml`.

As assinaturas ficam na biblioteca do KeyTune, junto com os favoritos e o histórico. Com a biblioteca desligada em **Preferências > Biblioteca**, não dá para assinar.

### Como o episódio toca

O episódio entra na playlist atual com o nome dele e o do podcast. Ele toca direto do endereço que o feed informa, como um arquivo: dá para avançar e voltar. Um episódio em vídeo mostra a imagem.

O episódio volta do ponto em que parou, com as mesmas regras de [Retomar de onde parou](#retomar-de-onde-parou), e aparece também em **Biblioteca > Continuar ouvindo**. **Recomeçar do início os episódios selecionados** apaga esse ponto.

O download salva o arquivo do episódio na pasta de downloads, dentro de uma pasta com o nome do podcast.

## Equalizador

`Ctrl+Shift+E` (ou **Exibir > Equalizador**) abre o equalizador. O ajuste vale para tudo o que o KeyTune toca: todas as abas, as que você abrir depois e o player rápido.

### Como usar

A caixa **Ativar equalizador** liga ou desliga o efeito.

O campo **Preset** (`Alt+T`) lista todos os presets. Os embutidos levam o sufixo *(embutido)*. Ao escolher um, **Descrição do preset** (`Alt+I`) mostra uma nota sobre o perfil sonoro e **Resumo do preset** traz a pré-amplificação e o valor de cada banda, para você conferir antes de aplicar.

#### Botões de gerenciamento

- **Novo...**: cria um preset personalizado do zero. O editor pede o nome, a pré-amplificação e o ganho de cada banda. Use quando quiser uma curva que não existe entre os embutidos.
- **Editar...**: edita um preset personalizado. Só aparece assim quando o selecionado é personalizado.
- **Salvar cópia...**: quando o selecionado é embutido, é este o botão que aparece. Cria uma versão editável baseada nele, o caminho certo para partir de um preset pronto e ajustar.
- **Duplicar...**: copia um preset personalizado com outro nome, sem mexer no original. Não vale para os embutidos.
- **Excluir**: remove de vez o preset personalizado selecionado. Não vale para os embutidos.

#### Equalizador só para uma aba

Uma playlist pode soar diferente das outras: audiolivros com a voz realçada, por exemplo. Com ela tocando, abra o equalizador e marque **Usar um equalizador só para esta aba**. O campo **Aba alvo** mostra de qual playlist se trata.

- Marcada, a aba começa com o ajuste que já estava valendo, e o que você mudar fica só nela.
- Desmarcada, a aba volta a seguir o equalizador de todas as abas.

#### Editor de preset

O editor tem o campo do nome, a **Pré-amplificação** (`Alt+P`) e um controle por banda de frequência. Cada banda vai de -12,0 dB a +12,0 dB: valores positivos reforçam a frequência e negativos atenuam. A pré-amplificação ajusta o ganho geral antes de todas as bandas.

### Presets embutidos

O KeyTune traz 25 presets:

| Preset | Perfil |
|---|---|
| Padrão | Curva neutra, mantém o som original |
| Clássico | Realça definição e brilho sem exagerar nos graves |
| Club | Graves e agudos mais animados |
| Dance | Mais impacto no grave e brilho no topo |
| Graves profundos | Prioriza subgraves e graves, para dar peso à batida |
| Graves e agudos | Curva em V, com graves fortes e agudos brilhantes |
| Agudos realçados | Destaca detalhes, vozes e brilho geral |
| Fones de ouvido | Equilíbrio pensado para fones, com sensação de clareza |
| Sala ampla | Cria uma sensação mais aberta e ampla |
| Ao vivo | Presença de palco e ambiência |
| Festa | Curva para volumes casuais e músicas animadas |
| Pop | Voz, brilho e graves limpos |
| Reggae | Mais corpo nos graves, com médios relaxados |
| Rock | Ataque de guitarras, caixa e presença geral |
| Ska | Baixo firme, com médios e agudos vivos |
| Suave | Escuta tranquila, reduz a agressividade |
| Rock suave | Equilíbrio com leve presença de voz e brilho |
| Techno | Batida, subgrave e brilho eletrônico |
| Rádio FM | Som de rádio FM: corta o extremo dos graves e dos agudos e comprime a música para soar alta e constante |
| Rádio FM encorpado | Rádio FM mais suave, com compressão leve que preserva a batida e mais corpo nos graves |
| Rádio AM | Rádio AM antiga: som mono, fino e abafado, só com os médios |
| Telefone | Como se a música tocasse do outro lado da linha |
| Vinil antigo | Som quente de disco antigo, com graves cheios e sem o brilho do topo |
| Festa no vizinho | A música abafada atrás da parede |
| Som automotivo | Grave exagerado de carro de som, com a música comprimida |

Os presets de rádio e os ambientes (do Rádio FM ao Som automotivo) também limitam a faixa de frequências, comprimem ou misturam o som em mono. **Salvar cópia...** guarda só a curva e a pré-amplificação, então a cópia soa sem essa compressão.

### Dial de presets

`Ctrl+Alt+.` passa ao próximo preset e `Ctrl+Alt+,` volta ao anterior, de qualquer lugar da janela, com o nome do preset falado. Com o equalizador desligado, o primeiro giro só o liga. Os atalhos podem ser trocados em **Configurações > Personalizar teclado**.

### Efeito especial

No grupo **Efeitos**, **Efeito especial** põe um efeito por cima de tudo. Ele vale para todas as abas e funciona com o equalizador desligado.

- **Nenhum**: sem efeito.
- **Áudio 8D**: a música dá uma volta na cabeça a cada 12 segundos: frente, direita, trás e esquerda. O atraso entre os ouvidos e a sombra da cabeça dão o lado; atrás, o som fica mais escuro. A música ecoa numa sala, mais forte quando está atrás. O grave não gira, para não perder força. É para fone de ouvido; em caixas de som o efeito se perde. A sensação de frente e trás muda de pessoa para pessoa.
- **Salão de show**: eco de salão grande, como num show ao vivo.
- **Cinema imersivo**: simula uma sala de cinema nos fones. Em trilhas 5.1 e 7.1, o diálogo fica à frente e os canais surround simulam caixas fixas ao redor. Em estéreo, o efeito cria a sensação de sala mantendo o diálogo à frente.

Para o estilo *slowed + reverb*, use **Salão de show** com a velocidade e o tom mais baixos.

### Compressor

**Compressor**, no mesmo grupo, deixa a diferença entre as partes baixas e altas menor. Ele vale para todas as abas e funciona com o equalizador desligado.

- **Desligado**: o som fica com a dinâmica original.
- **Leve**: segura os picos e deixa o volume mais uniforme, sem achatar a música.
- **Forte**: som denso e alto, como o de uma rádio.
- **Modo noturno**: para ouvir baixo. As partes quietas sobem e as mais altas não estouram, bom para filmes de madrugada.

Os presets de rádio FM já trazem a compressão deles. Com o compressor ligado junto, o som fica ainda mais comprimido.

### Normalizar volume

**Normalizar volume**, no grupo **Efeitos**, deixa mídias gravadas baixo e alto com volume parecido, para você não precisar mexer no volume a cada faixa ou episódio. Vale para todas as abas, inclusive o player rápido, e funciona com o equalizador desligado.

O ajuste é feito aos poucos, olhando alguns segundos à frente, então a música não "respira" a cada batida. Por isso, em rádios e outras mídias tocadas pela internet, o som pode demorar até cerca de 2 segundos a mais para começar, enquanto esse trecho chega, e o mesmo acontece depois de cada salto. Em gravações com muito chiado de fundo, o chiado também sobe um pouco nas partes quietas.

A normalização vem antes do compressor: se os dois estiverem ligados, o compressor trabalha sobre um volume que já está uniforme.

### ReplayGain

Muitos programas de música, como o foobar2000, o MusicBrainz Picard e o rsgain, medem o volume de cada faixa uma vez e gravam o ajuste nas tags do arquivo: é o ReplayGain. **ReplayGain**, no grupo **Efeitos**, toca cada arquivo com esse ajuste. Só o volume da faixa inteira muda; a dinâmica fica como foi gravada.

- **Desligado** (o padrão): o ajuste gravado é ignorado.
- **Por faixa**: cada faixa toca no volume medido para ela, bom para playlists misturadas.
- **Por álbum**: o álbum inteiro sobe ou desce junto, sem mudar a diferença entre a faixa calma e a alta do mesmo disco. Um arquivo sem o ajuste do álbum usa o da faixa.

Vale para todas as abas, inclusive o player rápido, e funciona com o equalizador desligado. Não tem atalho de fábrica; **Trocar o modo do ReplayGain** pode ganhar um em **Configurações > Personalizar teclado**.

O ReplayGain e a normalização nunca agem juntos sobre o mesmo arquivo, para o volume não ser ajustado duas vezes. Com os dois ligados, um arquivo que tem o ReplayGain toca só com ele, e um arquivo sem ReplayGain, como uma rádio ou um vídeo do YouTube, continua com a normalização.

### Pular silêncio

**Pular silêncio**, no mesmo grupo, faz as pausas longas passarem rápido. É bom para podcasts, aulas e audiolivros. Pausas de mais de meio segundo, mais baixas que um chiado fraco, tocam a 4 vezes a velocidade e, quando o som volta, a velocidade volta à que você escolheu. A posição da mídia e o ponto de retomada continuam certos, porque nenhum trecho é cortado.

- Rádios e transmissões ao vivo, e outras mídias pela internet sem duração, tocam normal: não dá para adiantar o que ainda não foi transmitido.
- Vídeos também tocam normal, para a imagem não andar a 4 vezes a velocidade. A capa de um álbum não conta como vídeo.
- Durante um crossfade ou uma mistura do AutoDJ, e no fim de uma faixa que vai ter um deles, o silêncio não é pulado, para a transição começar na hora certa.
- Logo depois de voltar para trás, a pausa daquele ponto pode tocar normal uma vez.
- No começo da fala depois de uma pausa, um pedaço muito curto pode sair acelerado.
- Uma pausa com chiado de fundo alto, ou com o chiado levantado pela normalização ou pelo compressor, pode não ser pulada.

As duas opções não têm atalho de fábrica. Para dar um a elas, atribua teclas às ações **Ligar ou desligar a normalização de volume** e **Ligar ou desligar pular silêncio** em **Configurações > Personalizar teclado**. Ao ligar ou desligar, o KeyTune fala o novo estado.

Com a normalização ligada, o AutoDJ não ajusta mais o volume da próxima faixa na mistura, porque as duas já tocam com volume parecido.

### Dicas

- Reduza a pré-amplificação se o som começar a distorcer.
- Para ajustar uma curva pronta, use **Salvar cópia...** sobre o preset embutido. Para experimentar sem perder a versão atual, use **Duplicar...**.

## AutoDJ

O AutoDJ mistura as faixas da playlist como um DJ faria, em vez de cortar de uma para outra. Ele não faz parte do instalador: o KeyTune baixa as bibliotecas de análise (`librosa`, NumPy, SciPy, Numba e PyAV) depois que você confirma, em **Preferências > Recursos adicionais**. Depois de instalado, **Reprodução > AutoDJ > Ativar AutoDJ** liga e desliga.

Ele analisa a faixa atual e as próximas opções em segundo plano e escolhe a seguinte pela energia, pela tonalidade, pelo volume e pelo andamento, evitando repetir artistas recentes. Quando o ritmo é confiável, alinha as batidas das duas faixas durante a sobreposição. A fila manual sempre tem prioridade. Se a análise atrasar, falhar ou não tiver confiança, o player usa o crossfade comum ou segue para a próxima faixa normalmente.

**Reproduzir playlist com AutoDJ** cria uma aba separada, sem mexer na playlist original. A faixa atual começa na hora, e o KeyTune mantém até cinco músicas preparadas à frente. A aba tem um campo de leitura com a origem, quantas faixas estão preparadas, a atividade da análise e a próxima transição: BPM, ajuste de andamento e, quando é preciso uma transição comum, o motivo. Cada item aparece como tocado, tocando, próximo ou preparado.

Os controles da sessão trocam a próxima faixa, recalculam a sequência, adicionam arquivos, pausam ou retomam a preparação e encerram a sessão mantendo o trecho já preparado. As mesmas ações estão em `Shift+F10`, sobre a lista. A sessão é restaurada junto com o player.

### AutoDJ de uma playlist só

Cada playlist pode ter o próprio AutoDJ e o próprio crossfade. Com a playlist aberta, use **Reprodução > AutoDJ > AutoDJ desta playlist...** ou o mesmo item em `Shift+F10`, sobre a lista. O diálogo tem cinco campos: **AutoDJ**, **Perfil**, **Duração da transição**, **Efeitos de DJ** e **Crossfade**. Cada um começa em **Seguir as preferências**, que diz o valor usado agora; só o que você mudar fica guardado na playlist. **Perfil**, **Duração da transição** e **Efeitos de DJ** ficam indisponíveis quando o AutoDJ dessa playlist está desligado. O crossfade vale mesmo sem AutoDJ.

Assim dá para ter, por exemplo, uma playlist de festa com AutoDJ ligado e uma de audiolivros com ele desligado, sem mexer nas preferências. Ao trocar para uma aba que tem configuração própria, o leitor de tela fala o que ela usa, como "AutoDJ desta playlist: desligado". **Reprodução > AutoDJ > Ativar AutoDJ** continua mudando o padrão; se a playlist aberta tiver a própria escolha, o KeyTune avisa que ela continua como está. A configuração é restaurada com o player e vai junto quando você salva a playlist com `Ctrl+Shift+S`. Outros players ignoram essa linha do arquivo.

Perfil, transições e efeitos ficam em **Preferências > Reprodução > AutoDJ**; a instalação fica em **Recursos adicionais**. Veja [Configurações](#configuracoes).

## Personalizar o teclado

**Configurações > Personalizar teclado** lista cada ação do player com o atalho em vigor. A tela tem duas abas: **Atalhos do player**, que valem com a janela do KeyTune em foco, e **Atalhos globais**, que valem de qualquer lugar do Windows.

Em cada aba:

- **Filtrar ações** procura pelo nome da ação, pela categoria ou pelo próprio atalho. Digitar "volume" ou "Ctrl+Shift" já reduz a lista.
- `Enter` na lista (ou **Alterar atalho**) abre um campo que captura a combinação que você pressionar. `Tab` sai do campo, `Enter` confirma e `Esc` cancela.
- `Delete` na lista (ou **Remover atalho**) deixa a ação sem atalho.
- **Restaurar padrão** devolve o atalho original da ação; **Restaurar todos** faz isso com a aba inteira.
- Nada muda até você escolher **Salvar**.

Se o atalho escolhido já pertence a outra ação, o KeyTune diz qual e pergunta se pode passá-lo para a nova; a antiga fica sem atalho. Assim nunca há duas ações no mesmo atalho.

Algumas teclas não podem ser usadas, porque servem para navegar e editar: `Tab`, `Shift+Tab`, `Ctrl+Tab`, `Esc`, `Enter`, `Alt+F4`, `Shift+F10`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`, `Ctrl+X` e `Ctrl+Z`.

Um atalho sem `Ctrl` nem `Alt` (como `Espaço`, `P` ou `Shift+Seta direita`) se comporta como os padrão: só age com o foco no player. Na lista de itens e nos campos de texto a tecla continua sendo do controle. Atalhos com `Ctrl` ou `Alt` agem em qualquer ponto da janela, menos dentro de um campo de texto.

Os menus passam a mostrar o atalho novo, e `F1` lista no fim da ajuda o que você mudou.

### Atalhos globais

Funcionam com o KeyTune minimizado, na bandeja do sistema ou com outro programa em primeiro plano. Ficam desligados até você marcar **Ativar atalhos globais**, na aba **Atalhos globais**. Disponível só no Windows.

| Atalho padrão | Ação |
| --- | --- |
| `Ctrl+Alt+Shift+P` | Reproduzir ou pausar |
| `Ctrl+Alt+Shift+Seta direita` / `Seta esquerda` | Próxima faixa / faixa anterior |
| `Ctrl+Alt+Shift+X` | Parar |
| `Ctrl+Alt+Shift+Seta acima` / `Seta abaixo` | Aumentar / diminuir o volume (o volume novo é falado) |
| `Ctrl+Alt+Shift+I` | Anunciar status |
| `Ctrl+Alt+Shift+T` | Anunciar tempo |
| `Ctrl+Alt+Shift+K` | Mostrar ou ocultar o KeyTune na bandeja do sistema |
| `Ctrl+Alt+Shift+M` | Minimizar ou restaurar a janela |

Avançar, voltar, embaralhar, modo de repetição, anunciar volume e trazer o KeyTune para a frente vêm sem atalho; dá para definir um na mesma tela. Atalhos globais precisam de `Ctrl`, `Alt` ou da tecla `Windows`, senão a tecla deixaria de funcionar nos outros programas. Se outro programa já usa a combinação, o KeyTune avisa ao salvar e aquele atalho fica sem efeito até você escolher outro.

### Bandeja do sistema

**Arquivo > Ocultar na bandeja do sistema** (ou `Ctrl+Alt+Shift+K`, com os atalhos globais ligados) esconde a janela e deixa um ícone perto do relógio, e a música continua. Para chegar ao ícone pelo teclado, use `Windows+B` e as setas. `Enter` no ícone mostra a janela de novo; o menu de contexto (`Shift+F10` ou a tecla de aplicativos) tem **Mostrar KeyTune**, **Reproduzir ou pausar**, **Faixa anterior**, **Próxima faixa**, **Parar**, **Anunciar status** e **Sair do KeyTune**. Ao voltar, o foco fica onde estava.

Em **Preferências > Geral > Bandeja do sistema**, **Ao minimizar, ocultar na bandeja do sistema** faz o mesmo ao minimizar, e **Ao fechar, ocultar na bandeja do sistema** faz fechar a janela só escondê-la. Com essa opção ligada, para sair use **Arquivo > Sair** ou **Sair do KeyTune** no menu do ícone. `Win+D` e `Win+M`, com o foco em outro programa, só minimizam o KeyTune; ele só vai para a bandeja quando você o minimiza com o foco nele.

## Configurações

As preferências abrem com `Ctrl+,` e se dividem em oito abas: **Geral**, **Reprodução**, **Acessibilidade**, **Biblioteca**, **Download**, **KeyTube**, **Rádios e podcasts** e **Recursos adicionais**.

### Geral

**Restaurar sessão ao iniciar**, **Abrir o KeyTube ao iniciar** (vem desmarcado e só fica disponível com a integração com o YouTube ativada em **Recursos adicionais**; abre a aba KeyTube junto com o app), **Lembrar tamanho da janela**, **Lembrar última pasta usada** e **Confirmar ao sair** fazem o que o nome diz. **Usar o player rápido ao abrir arquivos pelo Windows** vem marcado e decide se um arquivo de áudio aberto pelo Explorador de Arquivos toca na janela pequena ou na janela principal (veja [Ouvir um arquivo direto do Explorador de Arquivos do Windows](#ouvir-um-arquivo-direto-do-explorador-de-arquivos-do-windows)).

A seção **Bandeja do sistema** tem **Ao minimizar, ocultar na bandeja do sistema** e **Ao fechar, ocultar na bandeja do sistema**; veja [Bandeja do sistema](#bandeja-do-sistema).

A seção **Associação de arquivos** (Windows) tem o botão **Registrar como player padrão**, que põe o KeyTune no menu de contexto do Explorador para formatos de áudio, vídeo e playlists. **Abrir no KeyTune** troca o que está tocando. **Adicionar à playlist do KeyTune** acrescenta os arquivos de áudio e vídeo selecionados sem interromper a música, mesmo que outro player seja o padrão. Depois de registrar, defina o app como padrão nas configurações do Windows, se quiser que esses arquivos abram direto nele. **Desregistrar associações** desfaz o registro, inclusive as duas opções do menu.

A seção **Links do YouTube** (Windows) faz o KeyTune abrir os links do YouTube clicados em outros programas. Como o Windows não permite pegar só esses links, o KeyTune entra como navegador e repassa todos os outros. **Navegador para os outros links** escolhe para onde eles vão; **O navegador padrão anterior** é o que era o padrão antes do KeyTune. **Definir o KeyTune como navegador padrão...** abre os **Aplicativos padrão** do Windows, e **Parar de receber links** tira o KeyTune da lista de navegadores. Veja [Abrir no KeyTune os links do YouTube clicados em outros programas](#abrir-no-keytune-os-links-do-youtube-clicados-em-outros-programas).

A seção **Atualizações** tem **Canal de atualização**. **Estável**, o padrão, recebe só as versões normais. **Alfa (versões de teste)** recebe também as versões de teste, que podem ter erros; veja [Receber versões de teste (canal alfa)](#receber-versoes-de-teste-canal-alfa).

### Reprodução

- **Tocar efeitos de DJ**, **Perfil do AutoDJ** e **Duração da transição** são aplicados quando o AutoDJ está ligado.

- **Crossfade (segundos)**: a sobreposição de áudio entre faixas na troca automática (0 a 12 s). Use 0 para desligar. Só vale entre arquivos de áudio.
- **Aplicar crossfade ao trocar de faixa manualmente**: com a opção ligada, o crossfade vale também ao avançar ou voltar com os controles; por padrão, só no fim natural da faixa. Quando há uma transição do AutoDJ pronta, avançar usa esse plano mesmo com a opção desligada.
- **Dispositivo de áudio**: a saída de som. *Padrão do sistema* segue o dispositivo principal do Windows.
- **Desativar saída de vídeo (tocar só o áudio)**: toca só o áudio, inclusive de arquivos de vídeo e transmissões ao vivo. Evita janelas externas de vídeo. `Ctrl+Alt+V` alterna a opção a qualquer momento.
- Grupo **Locutor**: com **Modo locutor: anunciar cada música por cima do começo** marcado, uma voz fala o nome da faixa como numa rádio ("Você está ouvindo..., na KeyTune FM"). A música entra, abaixa aos poucos, e volta aos poucos quando a voz acaba. Com crossfade ou AutoDJ, a voz espera a transição entre as faixas acabar. Num arquivo local com nome "Artista - Faixa", o locutor fala os dois. **Motor de fala** escolhe entre as vozes do Windows 10 e 11 (OneCore) e as SAPI 5, que incluem as de outros programas em 64 bits. **Voz do locutor** lista as vozes do motor; **Automática** segue o idioma do KeyTune. **Velocidade da fala**, **Volume da fala** e **Ouvir um exemplo agora** completam o ajuste. A voz sai pelo dispositivo de áudio escolhido no KeyTune. O aviso de troca de faixa continua: para não ouvir o nome duas vezes, desmarque-o em **Avisos que falam**. Vem desligado.
- **Ler legendas**: fala cada fala da legenda de um arquivo local no momento em que ela aparece. Vem ligada. `Ctrl+Alt+G` alterna durante a reprodução, e o item **Reprodução > Áudio e legendas > Ler legendas** faz o mesmo. O KeyTune carrega a legenda com o mesmo nome do vídeo, também no formato `nome.pt-BR.srt`, e a legenda embutida, como a de um MKV. **Reprodução > Áudio e legendas > Carregar arquivo de legenda...** abre um SRT, ASS, SSA ou VTT, e **Reprodução > Áudio e legendas > Escolher legenda...** lista as faixas, com idioma e título, inclusive **Nenhuma**. Cada fala é dita uma vez, sem as marcas de formatação. Pausar e retomar não repete; um salto fala a legenda do ponto novo. Uma legenda de imagem, como PGS ou VobSub, não tem texto: o KeyTune avisa. YouTube, rádio e o player rápido ficam de fora.
- **Uma fala nova interrompe a anterior**: vem ligada, então a fala nova entra no lugar da que ainda está saindo. Desligada, ela espera a anterior terminar. Não mexe na opção geral **Interromper a fala do leitor de tela**. Com **Ativar anúncios de acessibilidade** desligado, as legendas também ficam mudas; as categorias de aviso não as afetam.

O **volume padrão**, os passos de **volume** e de **busca** (o quanto cada seta muda), a **repetição padrão** e o **embaralhamento** das playlists novas também fazem o que o nome diz. No grupo **Arquivos abertos**, **Tocar arquivos abertos sem pôr na playlist** vem marcado e decide se o `Enter` num arquivo do explorador de pastas e o arquivo aberto pelo Windows tocam numa aba à parte, **Fora da playlist**, ou entram na playlist atual (veja [Explorador de pastas](#explorador-de-pastas) e [Ouvir um arquivo direto do Explorador de Arquivos do Windows](#ouvir-um-arquivo-direto-do-explorador-de-arquivos-do-windows)).

Com o AutoDJ instalado, há duas opções a mais: **Perfil do AutoDJ** (*Suave* faz uma mistura longa e equilibrada; *Festa* concentra a troca de graves no centro e eleva a energia aos poucos; *Eletrônica* usa cortes mais fortes e uma troca mais rápida, pensada para batidas marcadas) e **Duração da transição do AutoDJ** (8, 16 ou 32 batidas, independente do crossfade comum).

### Acessibilidade

A primeira opção é **Ativar anúncios de acessibilidade**. É o interruptor geral: desligada, o player não fala nada sozinho; ligada, vale a escolha de cada aviso na lista **Avisos que falam**. Veja [Acessibilidade](#recursos-de-acessibilidade).

**Interromper a fala do leitor de tela** vem desligada: o anúncio espera o leitor terminar o que está dizendo, em vez de cortá-lo. Ligada, o anúncio fala na hora, por cima. **Falar os avisos de eventos com o KeyTune ativo** decide se os avisos que chegam sozinhos falam enquanto você está na janela do KeyTune; desligada, eles só falam com o KeyTune em segundo plano (os sons continuam tocando). A lista **Avisos que falam** liga e desliga cada tipo de aviso à parte: reprodução (pausa, retomada, início e fim do arquivo, dispositivo de áudio); troca de faixa e SponsorBlock (a faixa que começou e os trechos pulados ou silenciados); velocidade e tom ao mudar; modos ligados ou desligados (aleatório, repetição, equalizador, AutoDJ); navegação (abas, início e fim de listas, abertura de itens); progresso (carregando, pesquisando, iniciando); confirmações (copiado, salvo, adicionado, removido); erros e ações indisponíveis; capítulo que começou durante a reprodução; mensagens novas do chat ao vivo; mensagem enviada ou chat encerrado; notificações novas do YouTube; download concluído; e avisos do temporizador. Só os seis últimos, que chegam sozinhos, obedecem à opção de falar com o KeyTune ativo. Todas vêm ligadas. Os anúncios pedidos com `T` (tempo), `V` (volume) e `S` (status) seguem só o interruptor geral. Com a monitoração ativa, os avisos ao mudar o volume seguem a categoria **Reprodução**. Os avisos que os próprios diálogos dão (por exemplo, ao ligar uma opção em Preferências) seguem só o interruptor geral.

O grupo **Sons de aviso** tem **Tocar sons de aviso**, que liga ou desliga todos de uma vez, **Volume dos sons de aviso** e a lista **Sons que tocam**, com uma caixa por som: `Espaço` liga ou desliga o som do item e, ao ligar, ele toca para você saber qual é. Abaixo da lista, **Ouvir o som** (`Alt+O`) toca o do item selecionado, **Escolher um arquivo para o som...** (`Alt+A`) põe um áudio do seu computador no lugar dele e **Voltar ao som original** (`Alt+V`) desfaz a troca. O arquivo escolhido é copiado para os dados do KeyTune e cortado em 5 segundos; com o FFmpeg instalado serve qualquer formato de áudio, sem ele só WAV de 16 bits. São sons curtos, cada um para um acontecimento:

- **Chat ao vivo**: mensagem nova, mensagem paga, mensagem de outra pessoa que cita o seu nome, mensagem enviada e chat encerrado. Quando chegam várias mensagens juntas, toca um som só, o da mais importante: a que cita o seu nome, depois a paga.
- **Conta do YouTube**: notificação nova, curtir, remover a curtida ou marcar não gostei, e ação que deu certo ou falhou (comentar, inscrever-se, votar, marcar notificação como lida).
- **Listas**: seta para cima no primeiro item ou para baixo no último, pasta ou lista aberta, volta à anterior e mais itens sendo carregados.
- **Tela de boas-vindas**: na primeira vez que o KeyTune abre, o som dela toca inteiro e só depois a tela aparece.
- **Player**: KeyTune aberto e KeyTune fechado (ao fechar, a janela some na hora e o programa termina quando o som acaba, em cerca de 1 segundo), tela de boas-vindas, atualização nova do KeyTune, aba aberta ou fechada, item posto na fila de reprodução ou tirado dela, download concluído, aviso do temporizador de que falta pouco e pergunta de confirmação feita pela janela principal.

O volume deles não depende do volume da mídia, e eles tocam mesmo com a janela em segundo plano; a notificação do Windows chega sem som extra para não brigar com o som do KeyTune.

### Biblioteca

Controla a [biblioteca inteligente](#biblioteca-inteligente). Desligar **Ativar a biblioteca inteligente** desativa o recurso inteiro e desabilita as outras opções.

- **Indexar automaticamente as pastas abertas no navegador**: ao abrir uma pasta, as mídias dela entram no índice em segundo plano.
- **Guardar um histórico local de reprodução** e **Reproduções guardadas no histórico** (50 a 20000): passando do limite, as mais antigas saem.
- **Lembrar a posição de mídias longas**, **Duração mínima para lembrar a posição** (1 a 240 minutos) e **Margem ignorada no início e no fim** (5 a 300 segundos): veja [Retomar de onde parou](#retomar-de-onde-parou).
- **Entradas guardadas no cache** (100 a 100000): quantos metadados e análises de áudio ficam guardados.

### Download

Define os padrões do `Ctrl+Shift+B`:

- **Tipo de download padrão**: **Áudio** ou **Vídeo**.
- **Qualidade do áudio**: **Original (sem conversão)** mantém o áudio como o YouTube entrega; **M4A (AAC)** pega o áudio que o YouTube já tem em M4A, sem conversão e sem precisar do FFmpeg, com qualidade um pouco abaixo do Original (o Opus do YouTube costuma ter taxa maior); de um site sem M4A, o áudio é convertido com o FFmpeg; **MP3** (128, 192, 256 ou 320 kbps) e **FLAC (sem perdas)** convertem o áudio e exigem o FFmpeg.
- **Taxa de amostragem do áudio**: **Original**, 44100 Hz ou 48000 Hz. Só vale quando o áudio é convertido. O YouTube entrega 44,1 ou 48 kHz, então taxas maiores não trariam ganho de qualidade.
- **Qualidade do vídeo**: **Melhor disponível** ou uma altura máxima de 2160p a 144p. Se a altura escolhida não existir, o vídeo é baixado na melhor qualidade disponível.
- **Pasta de download**: onde os arquivos são salvos. O padrão é **Downloads\KeyTune**, na pasta do seu usuário.
- **Sempre mostrar o diálogo ao baixar**: ligado (o padrão), cada download abre o diálogo de confirmação; desligado, o download começa direto com as opções desta aba.

### KeyTube

Reúne as opções do YouTube e do YouTube Music. Elas só têm efeito com a integração ativada em **Recursos adicionais**.

**Biblioteca**

- **Itens carregados por vez**: quantos itens cada lista da aba traz a cada carregamento (5 a 200). Vale para as playlists da biblioteca, os resultados de busca, as faixas de uma playlist e os comentários. Valores menores abrem mais rápido; ao chegar ao fim da lista, o player carrega mais.
- **Mixes personalizadas para descobrir**: o máximo de itens varridos no início do YouTube Music para achar mixes personalizadas (5 a 200). Valores menores deixam a sincronização mais rápida.

**Reprodução**

- **Tocar faixas relacionadas ao fim da playlist**: quando a última faixa do YouTube Music acaba, ou quando você pede a próxima estando na última, o player busca faixas relacionadas (a rádio do YouTube Music) e segue tocando, sem pausa entre uma e outra. A tecla `A` liga e desliga durante a reprodução. Faixas que já estão na playlist não entram de novo.
- **Salvar o que ouvi e assisti no histórico do YouTube**: ligada por padrão. Ao ouvir uma faixa do YouTube Music ou assistir a um vídeo do YouTube por tempo suficiente (cerca de 30% da duração, entre 15 e 30 segundos), o player o marca no histórico da sua conta. Os vídeos do YouTube comum precisam do YouTube.js ativado. Desligue para tocar sem registrar nada.

**Conta do YouTube**

- **Avisar das notificações novas**: de quanto em quanto tempo o KeyTune consulta as notificações da sua conta do YouTube e fala as que chegaram: a cada 5, 15 (o padrão), 30 ou 60 minutos, ou **Nunca**. Exige conta conectada e o YouTube.js ativado. Veja [Notificações do YouTube](#notificacoes-do-youtube).
- **Usar a notificação do Windows com o KeyTune em segundo plano**: ligada por padrão. Com a janela minimizada, na bandeja ou atrás de outra, o aviso de notificação nova vai para a central de notificações do Windows em vez de ser falado pelo KeyTune.

**Idioma e região**

- **Idioma do conteúdo**: o idioma pedido ao YouTube nas buscas e nos textos que ele devolve (contagens, datas). O padrão é **O mesmo do KeyTune**. Com **O mesmo do KeyTune**, trocar o **Idioma da interface** já muda o idioma do conteúdo, antes mesmo de o player reabrir. Vale para as buscas e as listas do YouTube, incluindo os títulos que o canal traduziu; as buscas do YouTube Music usam só a região. Uma lista já aberta continua como veio: abra-a de novo para vê-la no idioma novo.
- **Região do conteúdo**: o país usado nas buscas do YouTube e do YouTube Music. Em **Automática**, o YouTube decide pela sua conexão.
- **Áudio dos vídeos dublados**: alguns vídeos trazem o áudio original e dublagens. Aqui você escolhe o que toca: **A que o YouTube entregar** (o padrão), **Original do vídeo** ou a dublagem num idioma. Vídeos sem a faixa pedida tocam normalmente. Uma faixa que não é a padrão passa pelo yt-dlp e leva alguns segundos a mais para começar.

### Rádios e podcasts

- **País das rádios**: o país que abre o início da aba **Rádios online** e que aparece como opção de busca. Em **Automático (seguir o sistema)**, vale o país configurado no Windows. Um país que não está na lista pode ser definido na própria aba, no menu de ações do país.
- **País dos podcasts**: **Seguir as rádios online** usa o mesmo país das rádios para busca e populares. Você também pode escolher outro.

### Recursos adicionais

Reúne as integrações e as bibliotecas opcionais do YouTube e do AutoDJ. Antes do primeiro download, o KeyTune mostra um diálogo com todos os componentes que serão instalados.

**Componentes do YouTube**

- **Ativar a integração com YouTube e YouTube Music**: baixa e mantém o executável `yt-dlp`, os pacotes Python necessários e, se não houver um compatível, um Node.js portátil para o resolvedor EJS. Sem isso, o KeyTube não funciona. Na primeira vez o download pode levar alguns minutos e exige internet. Ao desativar, os arquivos já baixados ficam no lugar.
- **Atualizar os componentes automaticamente**: verifica e aplica atualizações no intervalo definido abaixo. Só fica disponível com a integração ativada.
- **Usar versão nightly do yt-dlp (recomendado)**: baixa as builds nightly do `yt-dlp`. O YouTube muda seus mecanismos de extração com frequência, e a nightly costuma receber as correções antes do canal estável.
- **Usar YouTube.js (recomendado)**: melhora a resolução e a reprodução. Instala o YouTube.js e usa o mesmo Node.js 24 ou superior preparado para o `yt-dlp`, que continua como alternativa. O pacote entra na verificação periódica de atualizações.
- **Intervalo de atualização (horas)**: de quanto em quanto tempo o player tenta atualizar as dependências quando o KeyTube é aberto (1 a 720 h). Só fica disponível com a atualização automática ligada.

**AutoDJ**

- **Baixar recursos e ativar AutoDJ**: baixa à parte `librosa`, NumPy, SciPy, Numba e PyAV, que não vêm no instalador. Ao desativar, os arquivos baixados ficam no lugar.

## Recursos de acessibilidade

O KeyTune foi pensado para leitores de tela e para uso só pelo teclado:

- o foco evita saltos desnecessários para a área nativa de vídeo;
- estados e navegação são anunciados quando o suporte de acessibilidade está disponível;
- campos, botões, listas e grupos têm nomes e descrições legíveis por leitores de tela.

Se você usa leitor de tela, `T`, `V` e `S` (veja [Atalhos de reprodução](#atalhos-de-reproducao)) e a ajuda rápida `F1` ajudam a se localizar sem depender dos anúncios automáticos. Esses anúncios, como troca de faixa, mudança de aba e mudança de volume, podem ser ligados ou desligados em `Ctrl+,` > **Acessibilidade**.

Favoritos e avaliações são falados junto com o item, e detalhes, comentários e permissões de plugins aparecem em campos de leitura com rótulo. O leitor de tela também anuncia o nome do grupo quando o foco entra nele.

## Atualizações

Ao iniciar, o KeyTune pode verificar atualizações sozinho. Para verificar a qualquer hora, use **Ajuda > Verificar atualizações**.

Quando há versão nova, o aplicativo mostra as notas da release, o nome do arquivo e o tamanho do download antes de pedir confirmação. Se você aceitar, ele baixa o pacote, mostra o andamento e pede permissão para instalar quando o arquivo estiver pronto. As notas vêm no idioma da interface.

Na versão portátil, o arquivo baixado é o `KeyTune-Portable.zip`. O `KeyTuneUpdater.exe` troca os arquivos da pasta depois que o player fecha e não usa o instalador. Se a troca falhar, o atualizador tenta restaurar e reabrir a versão anterior. Veja [Versão portátil](#versao-portatil).

Para ler o que mudou em cada versão, inclusive nas anteriores, use **Ajuda > Histórico de mudanças**: escolha a versão na árvore, expanda com a seta direita e escolha um tópico. Tab ou Enter leva ao texto, à direita. A caixa de atualização usa a mesma árvore.

### Receber versões de teste (canal alfa)

O KeyTune tem dois canais de atualização. No **Estável**, o padrão, ele só oferece as versões normais. No **Alfa (versões de teste)**, oferece também as versões de teste, publicadas a cada mudança no código, antes de virarem uma versão estável. Elas trazem as novidades primeiro, mas podem ter erros.

1. Pressione `Ctrl+,` e fique na aba **Geral**.
2. No grupo **Atualizações**, escolha **Alfa (versões de teste)** em **Canal de atualização**.
3. Ative **Salvar**. O KeyTune avisa que as versões de teste podem ter erros e pergunta se você quer mudar. Responda **Sim**.

A partir daí, a verificação de atualizações oferece a versão mais nova entre a estável e a alfa. Uma versão alfa tem um número como `2.7.0-alpha.12`, e a janela da atualização avisa que é uma versão de testes. Se você instalar uma alfa baixada direto do GitHub, o KeyTune já começa no canal alfa.

Para voltar, escolha **Estável**. O KeyTune não instala uma versão mais antiga do que a que você tem: você fica na alfa instalada até sair uma versão estável mais nova que ela, e a partir dela recebe só as estáveis.

## Solução de problemas

**Comece pelo diagnóstico.** **Ajuda > Diagnóstico > Executar diagnóstico...** testa o que o KeyTune precisa para tocar: a biblioteca do MPV e as dependências dela no Windows, o início do player, os dispositivos de áudio, o `yt-dlp`, o Node.js, o YouTube.js, o FFmpeg, a conta do YouTube e, resolvendo um vídeo público de verdade, se o YouTube responde ao YouTube.js e ao `yt-dlp`. O relatório abre numa caixa de leitura, com os problemas primeiro e, em cada um, o que fazer. **Copiar relatório** leva o texto para a área de transferência, para anexar a um relato de bug. O diagnóstico só lê e testa; ele não instala nem altera nada.

Em **Ajuda > Diagnóstico > Configurar logs...**, ajuste o registro de logs para investigar problemas. **Registrar logs de diagnóstico** grava um arquivo de log, em inglês, na pasta de dados, útil para anexar a um relato de bug. **Nível de detalhe** vai de *Apenas erros*, o mais silencioso, a *Depuração*, que gera arquivos grandes. **Abrir pasta de logs** leva até eles.

Se o player não conseguir iniciar ao abrir o KeyTune, o mesmo diagnóstico roda sozinho, mostra o motivo e o aplicativo fecha em seguida.

**O aplicativo não abre direito.** Veja se a instalação terminou sem erros (reinstalar com o instalador mais recente resolve a maioria dos casos) e se o sistema tem permissão para acessar os arquivos ou pastas que você tentou abrir.

**O player não acha o runtime do MPV.** Confira se ele está num destes lugares: uma pasta `mpv/` ao lado do executável, `MPV_HOME`, `MPV_DLL_DIR`, o cache salvo da execução anterior ou uma instalação compatível do Chocolatey.

**A associação de arquivos não funciona como esperado.** São dois passos separados. Primeiro, o KeyTune precisa estar registrado como opção (na instalação, ou depois em **Configurações > Preferências > Geral > Registrar como player padrão**). Segundo, ele precisa estar escolhido como aplicativo padrão para esses formatos nas configurações de apps padrão do Windows. Só registrar não o torna o padrão. O mesmo registro inclui **Adicionar à playlist do KeyTune** no menu de contexto. Se essa opção não aparecer, registre de novo.

**O KeyTube não carrega ou mostra erros de dependência.** Abra `Ctrl+,` > **Recursos adicionais** e confirme que **Ativar a integração com YouTube e YouTube Music** está marcada. O download inicial pode levar alguns minutos e exige internet. Se as dependências já estão instaladas mas a busca ou o carregamento falham, use a versão nightly do `yt-dlp`, nas mesmas preferências: ela costuma receber correções antes do canal estável.

**Uma conversão falhou.** Confirme que o arquivo abre normalmente no player e que a pasta de destino aceita gravação. A mensagem do FFmpeg é mostrada e anunciada; arquivos corrompidos ou em formatos incomuns podem não ser convertidos.

**Um download ou uma transmissão ao vivo não funciona.** Confirme que os **Recursos adicionais** estão ativados e atualizados (o `yt-dlp` muda com frequência para acompanhar o YouTube). Num download, confirme também que a pasta existe e aceita gravação. O erro 429 indica um bloqueio temporário do YouTube por excesso de pedidos: espere alguns minutos e tente de novo.

**Uma rádio online não toca ou a lista não abre.** O diretório do Radio Browser e as próprias estações às vezes ficam fora do ar. Tente outra rádio da lista, ou volte à lista e abra-a de novo.

**A conta do YouTube aparece desconectada, ou o player pede para conectar de novo.** O navegador trocou os cookies que o KeyTune tinha guardado; veja [Por que a conexão cai](#por-que-a-conexao-cai-a-troca-de-cookies). Exporte um `cookies.txt` novo de uma janela anônima, como em [Conectar com um cookies.txt](#conectar-com-um-cookies-txt-recomendado), e conecte de novo. Se a biblioteca vier vazia ou de outra pessoa, a sessão tem mais de uma conta Google: conecte de novo e escolha a conta certa.

**Um vídeo do YouTube não toca e o KeyTune fala em restrição de idade.** O YouTube só libera esses vídeos para uma conta com a idade confirmada. Conecte a conta na aba KeyTube (`Ctrl+Shift+Y`), em **Conta e biblioteca** > **Conectar conta...**, usando uma conta que já tenha confirmado a idade no YouTube. Eles tocam com imagem em qualidade média.

**Outros problemas.** Ative o registro de logs em **Ajuda > Diagnóstico > Configurar logs...**. Com **Registrar logs de diagnóstico** ligado e o nível em *Depuração*, o player grava informações detalhadas em `keytune.log`, na pasta de dados. **Abrir pasta de logs** leva até o arquivo. Se for relatar o problema, anexe o log à issue.

## Plugins e marketplace

Abra **Plugins > Gerenciar plugins** para instalar um arquivo `.ktplugin` ou escolher **Abrir marketplace**. Selecione um plugin, confira autor, versão, origem, permissões e isolamento e confirme com **Instalar e ativar**. O gerenciador também ativa, desativa e desinstala plugins.

As ações que os plugins adicionam ficam em **Plugins > Ações de plugins**. Plugins também podem oferecer abas e telas. Instale só código de autores em quem você confia: rodar em processo separado não é uma sandbox de segurança. O selo de verificação indica revisão de procedência, não garantia de segurança.

O [guia de desenvolvimento e API 3.0](plugins.md) traz manifesto, permissões, métodos, eventos e publicação. Ele acompanha o player e pode ser lido offline; links externos exigem internet.

## Para desenvolvedores

O KeyTune é um projeto de código aberto. O repositório, as issues, os pull requests e as releases estão em [github.com/ed-fe/KeyTune](https://github.com/ed-fe/KeyTune). O fonte deste manual está em [docs/manual.md](https://github.com/ed-fe/KeyTune/blob/main/docs/manual.md).

Para rodar o projeto a partir do código, instale as dependências com `uv sync` e abra o player com `uv run keytune`. As regras de escrita de manual, changelog e commits estão em `.github/instructions/writing.instructions.md`.
