# Manual do KeyTune para Android

Este manual descreve o que o KeyTune para Android faz e onde fica cada coisa. A
instalação e os primeiros passos estão no [README](../README.pt-BR.md).

## Recursos

- **Biblioteca:** o usuário escolhe uma pasta (o Android pede a permissão só dela) e
  navega por pastas e arquivos, as pastas primeiro. **Classificar por** (nome, data de
  modificação, tipo ou tamanho) e **Ordem** (crescente ou decrescente), nas ações da
  tela, valem também para a busca e ficam guardados, como no explorador do Windows; a
  data de criação do Windows não existe no Android. Toca a pasta, com ou sem subpastas,
  adiciona à fila e busca pelo nome do arquivo ou da pasta em toda a biblioteca escolhida.
  Pode digitar os termos em qualquer ordem e sem acentos. Nas **Ações**, o **Filtro da busca**
  permite mostrar só as favoritas, as mídias avaliadas ou as que estão no histórico local,
  mesmo sem digitar nada. Playlists M3U da pasta tocam
  direto ou são importadas; caminhos do Windows (`D:\Música\faixa.mp3`) são procurados
  entre os arquivos da pasta escolhida. **Adicionar a uma playlist** e **Criar playlist
  com esta pasta**, nas ações da tela e nas de cada pasta, põem as mídias da pasta numa
  playlist, como o explorador do Windows; nas ações da tela, quando a pasta tem
  subpastas, o app pergunta se elas entram, e nas de uma pasta da lista elas sempre
  entram.
- **Segundo plano:** serviço de mídia do Media3 com notificação, tela de bloqueio, fones,
  relógio e carro. Continua tocando com a tela desligada e fora do app.
- **Playlists:** a aba tem três grupos: **Minhas playlists**, **Playlists inteligentes** e
  **Biblioteca inteligente**. Em todos, o toque abre a lista, e as ações vêm na mesma
  ordem: **Tocar**, **Tocar em ordem aleatória**, **Adicionar à fila**, as ações próprias
  da lista e **Apagar** por último. Numa playlist salva, como em cada aba do Windows,
  **Tocar** retoma a faixa e a posição em que ela parou (o toque na faixa em que ela parou
  também), e **Recomeçar do início**, logo depois de **Tocar**, toca do primeiro item;
  quando a playlist toca até o fim, o próximo **Tocar** começa do início. Uma playlist pode ser criada, renomeada e apagada (na
  aba ou na tela dela, onde **Apagar** também é a última ação e volta para a aba com o
  foco na playlist vizinha), e dentro dela os itens mudam de lugar e saem. São gravadas
  em M3U8, como no Windows. **Exportar em M3U8** salva uma playlist numa pasta do
  aparelho (o seletor do Android pede o nome), e **Exportar todas em M3U8**, nas ações da
  tela Playlists, salva todas numa pasta escolhida; um nome que já existe na pasta ganha
  um número em vez de apagar o arquivo antigo. Os arquivos vão com o caminho relativo à
  pasta da playlist (`../Rock/faixa.mp3`), como o **Salvar playlist** do Windows, então a
  playlist abre no Windows copiada junto com as músicas.
- **Player:** abre pelo mini player (e pela notificação). Tem só o que está tocando, num
  bloco que é o título da tela e tem tocar, pausar, trocar de faixa, voltar, avançar e
  novo marcador no menu de ações do TalkBack; a barra de posição; anterior, tocar/pausar
  e próxima; os atalhos do YouTube; a fila; e **Mais opções**, em duas partes.
  Logo abaixo dos controles de reprodução, as músicas e os vídeos do YouTube têm
  **Curtir** (com a conta conectada), **Comentários**, **Descrição** e **Compartilhar**.
  A descrição abre na caixa de leitura sem parar a mídia. **Reprodução** tem velocidade
  (de 0,25x a 3x, de 0,25 em 0,25, como no Windows), tom (de -12 a +12 semitons, com
  voltar ao tom original), **Salvar cópia com os efeitos atuais**, modo de repetição, aleatório, reprodução automática, pular
  silêncio, temporizador, equalizador e AutoDJ. **Mídia atual** tem marcadores,
  repetição A-B, capítulos (quando a mídia tem), adicionar a uma playlist, **Favorito**,
  **Avaliação**, nas mídias do YouTube **Iniciar rádio desta faixa** e, com a conta,
  **Curtir no YouTube Music** e **Outras avaliações no YouTube Music** (marcar Não gostei passa para a próxima faixa,
  como no Windows) e **Adicionar à playlist do YouTube Music**, **Baixar** (KeyTube e
  episódios), **Copiar link** e **Compartilhar** (o que tem endereço na internet),
  comentários, letra (menos nas rádios e transmissões ao vivo), editar tags e
  informações. Cada linha tem o nome e, abaixo, o valor de agora (por exemplo,
  **Temporizador**, "Faltam 5 minutos", que se atualiza a cada minuto).
- **Modo de repetição:** os quatro do Windows, na mesma ordem da tecla R: **Repetição
  desligada**, **Repetir faixa atual**, **Repetir playlist** e **Tocar apenas esta faixa**,
  que para ao fim da faixa e avisa "Faixa finalizada.". Com **Reprodução automática**
  desligada (em **Mais opções** e em **Preferências**, **Reprodução**), o que você escolhe
  também toca até o fim e para, menos quando a faixa atual repete. Como a repetição, o
  **Tocar apenas esta faixa** é de cada playlist, como em cada aba do Windows. Na sessão
  AutoDJ, que toca sem repetição, o modo escolhido vale quando ela acabar.
- **Listas novas:** como as "Playlists novas" do Windows, uma lista que não é playlist
  salva (pasta, álbum, busca, podcast, lista do KeyTube ou arquivo aberto) começa com a
  **Ordem aleatória em listas novas** e a **Repetição em listas novas**, em
  **Preferências**, **Reprodução**, no grupo **Listas novas** (as duas desligadas de
  início), e não com os modos da lista anterior. As playlists salvas têm os seus.
- **Ações da faixa:** a fila, as playlists, a biblioteca, o KeyTube e os episódios
  oferecem as mesmas: tocar, tocar em seguida, adicionar à fila, adicionar a uma playlist,
  editar tags (nos arquivos da biblioteca), **Copiar link** e **Compartilhar** e
  informações. O link é o `music.youtube.com/watch?v=` dos vídeos do YouTube (o mesmo das
  playlists M3U), o endereço do episódio ou o do stream da rádio; **Compartilhar** abre a
  janela de compartilhar do Android. Arquivos do aparelho não têm link. Nas rádios, o
  copiar continua sendo **Copiar o endereço do stream**, como no Windows.
- **Downloads:** em **Baixar** ou **Baixar tudo**, escolha áudio ou vídeo, a qualidade e o destino.
  Para áudio: original, M4A (AAC), MP3 de 128 a 320 kbps ou FLAC, com taxa original, 44.100
  ou 48.000 Hz quando a opção pede conversão. Para vídeo no KeyTube: melhor disponível
  ou uma resolução de 144p a 2160p. O app avisa quando usa outra resolução.
  Episódios de podcast são oferecidos só como áudio. A pasta padrão é `Music/KeyTune`
  para áudio e `Download/KeyTune` para vídeo; no Android 8 e 9, os arquivos ficam na
  pasta do app. Você pode escolher outro destino no seletor do Android, sem mudar a
  pasta da Biblioteca. **Baixar tudo** põe os arquivos numa subpasta com o nome da lista.
  No mesmo diálogo, **Numerar na ordem da playlist** inclui a posição original no nome do
  arquivo e vem marcada ao baixar a playlist inteira. Com **Personalizar nome do arquivo**,
  use **Inserir campo** ou digite um modelo como `{número} - {título}`. Confira a **Prévia**
  antes de baixar. A extensão é escolhida pelo formato final.
  Volte à ação de um item na fila para saber o andamento ou cancelar. Na Biblioteca,
  **Abrir downloads** lista os arquivos concluídos. Autorizar notificações mostra o
  andamento com um botão de cancelar; sem essa autorização, o download ainda funciona.
  Em **Abrir downloads > Ações > Opções de download**, mude os padrões ou escolha se
  quer abrir o diálogo sempre que baixa uma faixa. Lotes continuam pedindo confirmação.
- **Letras:** como no Windows. **Letra** abre a letra da faixa que está tocando, buscada no
  LRCLIB (primeiro a sincronizada) e, se não achar, no YouTube Music. A letra
  sincronizada acompanha a música: a linha atual fica marcada, tocar numa linha vai para
  aquele ponto e **Ler a linha atual** faz o TalkBack falar cada linha quando ela começa.
  As ações têm **Copiar letra completa** e **Buscar a letra de novo**; a letra muda
  sozinha quando a faixa muda.
- **Editar tags:** como o Ctrl+I do Windows, para MP3, FLAC, Ogg e M4A da biblioteca:
  título, artista, álbum, número da faixa (3 ou 3/12) e capa (manter, remover ou escolher
  uma imagem JPEG ou PNG de até 10 MB). Abre pelas ações de uma faixa, por **Mais
  opções** no player, por **Editar tags desta pasta** na biblioteca e por **Editar tags
  da playlist**. Com vários arquivos, um campo com valores diferentes fica vazio e
  mantém o de cada um, e **Numerar as faixas na ordem da lista** numera pela ordem. O
  arquivo é copiado para o app, editado, conferido e devolvido por cima do original; se a
  volta falhar, o original é gravado de novo. Se a pasta da biblioteca foi escolhida
  antes desta versão (só leitura), o app pede para escolher a mesma pasta de novo uma
  vez, para liberar a gravação. A faixa que está tocando é reaberta no mesmo ponto.
- **Temporizador:** pausa depois de 5, 10, 15, 30, 45, 60, 90 ou 120 minutos, de um
  tempo digitado (1 a 720) ou ao fim da faixa atual, e avisa quando faltam 5 minutos e
  quando falta 1. Pausa em vez de parar, como no Windows.
- **Equalizador:** os presets do Windows, com as mesmas curvas e filtros (rádios FM e AM,
  telefone, vinil, festa no vizinho e som automotivo incluídos), e presets próprios. O
  que se faz com os presets fica no botão **Ações**, ao lado de **Preset ativo**, na ordem
  dos botões do Windows: **Novo…**, **Editar…**, **Duplicar…** e **Excluir**. **Editar…**
  abre uma tela só do preset com o nome, a pré-amplificação e as 10 bandas do Windows, que
  andam meio decibel por gesto. **Novo…**, **Duplicar…** e **Salvar cópia…** abrem o
  editor direto, com nome e bandas juntos. O novo preset só é criado ao tocar em
  **Salvar preset**; **Cancelar** ou **Voltar** não salvam nada. Os embutidos não
  mudam: com um deles ativo, o menu tem só **Novo…** e **Salvar cópia…**. O equalizador abre pelo botão
  **Equalizador** da barra do alto, à direita, antes do KeyTube e das Preferências, em toda
  aba, dentro das pastas também. O canto esquerdo da barra é só do **Voltar**, que aparece
  quando há para onde voltar. Como a aba do Windows, cada
  playlist pode ter um equalizador só dela (**Usar um equalizador só para esta playlist**,
  na tela do equalizador aberta enquanto ela toca ou por **Equalizador desta playlist**),
  que vale enquanto toca um item dela; desligado, ela segue o equalizador geral. Aberta
  por **Equalizador desta playlist**, a tela se chama "Equalizador:" e o nome da playlist
  e, enquanto a playlist segue o geral, mostra só essa chave, que diz qual preset do geral
  vale (ou que ele está desligado): ligar, preset, bandas e efeitos só aparecem com a
  chave ligada, para nada ali mudar o equalizador geral sem querer. Fica
  guardado no aparelho, como no Windows, e não no arquivo M3U8. A ordem aleatória e a
  repetição também são de cada playlist, como as de cada aba do Windows: mudadas enquanto
  ela toca, valem para ela, e fora dela vale o grupo **Listas novas**. No grupo
  **Efeitos** ficam o **Compressor** (desligado, leve, forte, noturno) e o
  **ReplayGain** (por faixa ou por álbum, com as tags da faixa), além de pular silêncio.
  No Android 9 ou mais novo, o processador de dinâmica do sistema segue a curva do
  Windows em 30 bandas, com o compressor e um limitador no fim; antes do Android 9 sobra
  o equalizador do aparelho (em geral 5 bandas), sem compressor nem ReplayGain. Também
  estão lá o **Efeito especial** (Áudio 8D, Salão de show e Cinema imersivo) e
  **Normalizar volume**, e os presets que no Windows somam o som em mono ou põem eco
  (rádio AM, telefone, festa no vizinho) fazem o mesmo aqui. Esses efeitos rodam no
  próprio KeyTune, em qualquer versão do Android, e o som sai sempre em estéreo. A
  normalização fica de fora quando a faixa tem ReplayGain, como no Windows. Só o preset
  8-bit não existe no Android.
- **Marcadores e repetição A-B:** criar, ir para o anterior e o próximo, renomear e apagar;
  repetição A-B marcando início e fim, ou entre os marcadores.
- **Retomada:** mídias longas voltam de onde pararam. Em **Preferências**, **Biblioteca**,
  no grupo **Retomar de onde parou**, ficam a duração mínima (padrão 5 minutos) e a
  margem do começo e do fim (padrão 30 segundos), que só aparecem com a retomada ligada,
  e **Apagar as posições de retomada**, como no Windows; no grupo **Histórico**, as
  **Reproduções guardadas no histórico** só aparecem com o histórico ligado. Em
  **Preferências**, **Geral**, **Restaurar sessão ao iniciar** (ligado) traz de
  volta a última fila, pausada na mesma faixa e no mesmo ponto, quando o app abre de novo,
  e anuncia "Sessão restaurada", com a faixa e o ponto em que ela ficou pausada (aviso da
  categoria Confirmações); arquivos que sumiram do aparelho ficam de fora.
- **Ler legendas:** como no Windows, fala cada fala da legenda de um vídeo da biblioteca,
  a que vem dentro do arquivo ou um `.srt`, `.vtt` ou `.ass` com o mesmo nome ao lado
  dele. Fica em **Preferências**, **Reprodução** (ligado), e Ctrl+Alt+G alterna.
- **Teclado físico:** as teclas do Windows, listadas em **Preferências**, **Teclado
  físico**. Para a mídia atual: Ctrl+L e Ctrl+Shift+L curtem e marcam não gostei no
  YouTube (com a conta; senão a tecla diz por quê), Ctrl+Shift+A adiciona a uma playlist
  do YouTube Music, Ctrl+Shift+M abre os comentários, Ctrl+Alt+L mostra ou esconde a
  letra, Ctrl+I edita as tags (arquivos da biblioteca) e Ctrl+Shift+C copia o link
  ("Link da mídia atual copiado."). Ctrl+Alt+ponto e Ctrl+Alt+vírgula passam ao próximo
  preset do equalizador e ao anterior, dizendo o nome e a posição, Ctrl+G abre a busca da
  biblioteca, Ctrl+Alt+V liga ou desliga **Mostrar o vídeo** e Ctrl+Alt+S salva uma cópia
  com os efeitos atuais. Como no Windows, as setas
  andam na mídia e mudam o volume sem falar nada; T fala o tempo e V, o volume.
- **Abrir com o KeyTune:** áudio, vídeo e playlists M3U abertos pelo gerenciador de
  arquivos ou por outro app tocam direto; da playlist toca o que estiver na biblioteca
  ou na internet. Com algo já na fila, o KeyTune pergunta uma vez o que fazer, com o
  foco em **Tocar agora** (troca a fila), **Tocar em seguida** ou **Adicionar à fila**.
  Uma lista `.m3u8` de HLS (de uma transmissão, por exemplo) toca
  como uma mídia só. Links do YouTube tocados ou compartilhados em outro app também abrem
  no KeyTube: o vídeo toca, a playlist e o canal abrem na lista.
- **Abrir link de mídia:** no menu da barra superior, cole um link direto de áudio, vídeo,
  transmissão HLS ou lista M3U. Também dá para usar **Compartilhar > KeyTune**. Páginas de
  sites compatíveis usam o yt-dlp para descobrir o stream. No YouTube, o KeyTune tenta o
  caminho nativo primeiro e só usa o yt-dlp como alternativa em falhas de rede ou de formato.
  Nas ações de um item compatível, **Baixar** usa as mesmas opções de áudio, vídeo e pasta
  do YouTube. Downloads exigem streams diretos compatíveis; listas HLS ou DASH não são salvas
  como se fossem arquivos de mídia. Conteúdo protegido ou que exige conta não é contornado.
- **Playlists inteligentes:** no grupo de mesmo nome da aba Playlists, as regras do Windows
  (favoritas, nota mínima, pasta, não tocadas há N dias, tocadas pelo menos N vezes,
  nunca tocadas, sem as da internet, ordem e limite), com criar, editar, apagar, tocar
  e tocar em ordem aleatória. As regras ficam guardadas e a lista se refaz ao abrir.
- **Histórico de reprodução:** o que você ouviu e assistiu, do mais recente para o mais
  antigo, como o histórico do YouTube: músicas e vídeos da biblioteca, o KeyTube,
  episódios de podcast e rádios. Abre pelo botão **Histórico** da barra do alto, entre o
  KeyTube e as Preferências, em toda aba; também pela linha **Histórico de reprodução**
  do grupo **Biblioteca inteligente**, na aba Playlists, e por `Ctrl+Shift+H` no teclado
  físico. Abre em **Recentes**, com uma linha por item: ouvir de novo leva o item para o
  topo em vez de repetir a linha. Cada dia tem um título (**Hoje**, **Ontem**, o dia da
  semana até uma semana atrás e depois a data), então dá para pular de um dia para outro
  navegando por títulos no TalkBack. O detalhe da linha diz o artista, o tipo (arquivo
  local, vídeo do YouTube, YouTube Music, podcast, rádio ou link), a hora e, quando tocou
  mais de uma vez, quantas vezes. **Ver**, nas ações da tela, troca para **Todas as
  reproduções** (uma linha por vez que tocou, também separada por dia) ou **Mais
  tocadas**. O toque toca a lista dali em diante. No menu da linha, **Remover do
  histórico** apaga todas as reproduções do item, e em **Todas as reproduções**
  **Remover entrada** tira só aquela. As ações da tela têm também a **Retrospectiva do
  ano** e **Apagar o histórico**. Um item entra depois de tocar 20 segundos ou um quarto
  da duração, o que vier antes; uma rádio, depois de 20 segundos tocando.
- **Acessibilidade:** como a guia do Windows, em três telas. **Avisos falados** tem
  **Ativar anúncios de acessibilidade** e, com ele ligado, cada categoria (reprodução,
  troca de faixa, velocidade, modos, progresso, confirmações,
  erros, capítulos, chat, notificações, downloads e temporizador). **Sons de aviso**
  tocam os mesmos sons do Windows (KeyTune aberto, mensagem e fim do chat, notificação,
  curtir, sucesso, falha, mais itens carregando numa lista, fila, trecho pulado, download,
  temporizador, pergunta de confirmação e atualização nova), com volume e cada som à
  parte.
  Nas ações de cada som, **Escolher um arquivo para o som…** põe um áudio do celular, de
  até 5 segundos, no lugar dele, e **Voltar ao som original** desfaz.
  O **Locutor** (**Modo locutor: anunciar cada música por cima do começo**) fala o nome
  da faixa no começo dela ("Você está ouvindo..., na
  KeyTune FM"), com a voz, a velocidade e o volume escolhidos, baixando a música
  enquanto fala. A voz sai onde a música sai (o fone Bluetooth, a caixa de som), e no
  crossfade ela espera a transição acabar.
- **Crossfade e fade ao pausar:** como no Windows. Em **Preferências**, **Reprodução**, no
  grupo **Avanço e transição entre faixas**, ficam o **Passo de busca** (de 1 a 120
  segundos, padrão 5), o **Crossfade**, de 0 a 12 segundos (padrão 0, que desliga), e
  **Aplicar crossfade ao trocar de faixa manualmente** (padrão desligado). A curva é
  a do Windows: no primeiro terço quase não se ouve a faixa que entra, no último a que sai
  já sumiu, e no meio as duas ficam em cerca de -9 dB. Cada faixa toca num só player do
  começo ao fim, e as músicas do KeyTube ficam guardadas no aparelho, em até 128 MB que o
  Android pode limpar, para cada uma ser baixada uma vez só. O crossfade não vale
  para transmissões ao vivo, rádios, repetição de uma faixa, repetição A-B nem o
  temporizador ao fim da faixa. Pausar e parar sempre baixam o volume em 180 ms antes;
  retomar não tem fade, igual ao Windows. No meio de um crossfade, as duas faixas descem
  juntas, sem cortar a que está saindo, e o crossfade espera: ao retomar, as duas seguem
  juntas de onde pararam.
- **AutoDJ:** como no Windows. Analisa as músicas da fila (batidas, frases, tom, energia e
  volume), escolhe a próxima entre as seis seguintes e faz a transição no ritmo: a que
  entra começa numa frase dela, no andamento da que sai e acertando o compasso, com 8, 16
  ou 32 batidas e as curvas dos perfis **Suave**, **Festa** e **Eletrônica**, e um efeito
  curto de DJ no começo, se ligado. Fica em **Preferências**, **AutoDJ** (o perfil, as
  batidas e os efeitos de DJ só aparecem com ele ligado), e cada playlist
  pode mudar tudo isso (e o crossfade) em **AutoDJ desta playlist**, na mesma linha
  `#KEYTUNE-AUTODJ` do arquivo M3U8 do Windows. Diferenças: não há detecção de voz; a
  análise fica guardada no aparelho; músicas da internet e do KeyTube só são analisadas
  fora da rede móvel; e no modo aleatório o AutoDJ não muda a ordem, só faz a transição.
  **Tocar com AutoDJ**, numa playlist, abre uma sessão como a do Windows: a playlist fica
  como está e a fila recebe a próxima escolhida pelo AutoDJ. Em **Mais opções**, **Sessão
  AutoDJ** mostra o que está sendo analisado, a próxima transição (batidas, andamentos,
  voz protegida e ajuste de volume) e cada faixa preparada, com **Trocar a próxima**,
  **Recalcular a sequência**, pausar ou retomar a preparação e **Encerrar a sessão**.
- **Telas de lista:** todas seguem a ordem do KeyTune para Windows: a busca no alto
  (quando a tela tem), o nome da lista atual como cabeçalho do TalkBack, com o botão de
  ações da tela ao lado (o nome da ação, quando é uma só, ou **Ações**, que abre um
  menu), e a lista. Pastas e resultados de busca abrem na mesma lista, e o gesto de
  voltar volta à lista anterior. As telas sem busca (uma playlist, a fila, os episódios,
  as listas do KeyTube, as playlists inteligentes e as pastas da biblioteca) têm
  **Localizar…** nas ações, antes de **Apagar**, e com o teclado Ctrl+F, como no Windows:
  o foco vai, a partir do item atual, para o primeiro cujo nome ou detalhe tem o texto,
  sem diferença entre maiúsculas e acentos, e, se nenhum tem, o app diz "Nenhum item
  corresponde a …".
  Depois de uma busca, **Localizar o próximo** (e F3) vai para o seguinte e Shift+F3
  para o anterior, voltando ao começo no fim da lista. Nos arquivos da biblioteca, nos
  itens de uma playlist, na fila e nas playlists inteligentes, o detalhe da linha diz
  "Tocando" na mídia que está tocando e os marcadores dela ("Tocando. Favorito, 5
  estrelas. MP3"), e muda no lugar, sem tirar o foco, quando a faixa ou os marcadores
  mudam.
- **Rádios:** as pastas do Windows: favoritas, recentes, mais ouvidas do país e do
  mundo, países (com o top, os estados e a lista em ordem alfabética), gêneros e
  idiomas. Busca com **Onde buscar**, endereço de stream colado na busca, rádios
  cadastradas à mão e o envio de uma rádio ao diretório. O país é o **Meu país** de
  **Preferências**, **Rádios e podcasts** (de início, o do aparelho), que também muda
  nas ações de um país da pasta **Países**. Quando a rádio diz o que está
  tocando, a música aparece ao lado do nome da estação na notificação e é anunciada como
  "Estação: música" (aviso da categoria Troca de faixa, ou pelo locutor, se ele estiver
  ligado); o status (S) diz "Tocando na rádio:" e a música. Se a conexão de uma rádio ou
  de uma live do YouTube cai, o KeyTune avisa "A conexão com a transmissão ao vivo foi
  perdida. Reconectando." e tenta de novo três vezes, depois de 2, 5 e 10 segundos, como
  no Windows; só então avisa o erro.
- **Podcasts:** as pastas do Windows: assinaturas, episódios novos, continuar ouvindo,
  ouvidos recentemente, os mais ouvidos do país e **Países**, com os mais ouvidos de
  cada país da lista do Windows. Busca por podcast ou episódio, endereço de feed
  colado, e importar e exportar OPML. O país da busca e dos mais ouvidos é o **País do
  catálogo**, em **Preferências**, **Rádios e podcasts**; o padrão, **Seguir as rádios
  online**, usa o país das rádios.
- **Atualizações:** como no Windows. Em **Preferências**, **Geral**, no grupo **Atualizações**, ficam o
  **Canal de atualização** (Estável ou Alfa, com confirmação; sem escolha, uma versão
  alfa fica no Alfa e as outras no Estável, como no Windows) e **Verificar
  atualizações**. O app também verifica sozinho 2 segundos depois de abrir e só fala
  quando há versão nova. A caixa mostra, cada um numa linha, a versão nova, a instalada,
  o arquivo, o tamanho e o aviso de alfa; o botão **Histórico de mudanças** abre o que
  mudou naquela versão. Toque duas vezes num tópico com o TalkBack para expandir ou
  recolher; cada item pode ser lido separadamente; **Baixar e instalar** baixa o `KeyTune-Android.apk` da release
  do GitHub, confere o SHA-256 do `.sha256` ao lado e entrega ao instalador do Android.
- **KeyTube (YouTube Music):** abre pelo botão KeyTube da barra do alto. A tela segue o
  Windows: a busca (**Buscar ou colar link**), os botões **Onde buscar** (YouTube Music
  ou YouTube) e **Tipo**, o Buscar e a lista. No YouTube Music, o Tipo é músicas, vídeos,
  álbuns, artistas ou playlists; no YouTube, vídeos, **Ao vivo** (só transmissões ao
  vivo), canais ou playlists. Um link colado na busca abre direto: playlist ou mix (a
  playlist vem antes do vídeo, como no Windows), vídeo ou canal. O início segue o
  Windows: o grupo **YouTube** (com a conta: **Recomendados do YouTube**, **Assistir mais
  tarde**, **Vídeos curtidos do YouTube**, **Histórico do YouTube**, **Vídeos das
  inscrições**, **Canais inscritos**, **Shorts** e **Notificações**; sem ela, só
  **Conectar conta do YouTube**, que abre o login, e ao voltar com a conta as pastas
  aparecem no lugar dessa linha), o grupo **YouTube
  Music** (**Para você no YouTube Music** e, com a conta, **Suas playlists e mixes**,
  **Curtidas** e **Histórico do YouTube Music**; sem ela, a mesma linha **Conectar conta
  do YouTube** no lugar delas), **Em alta** (Global e os países, por
  continente) e **Moods e gêneros**. O Voltar sobe um nível, com o foco na pasta de onde
  se saiu. **Notificações** é uma pasta como as outras, com a **Pasta acima** e os sons de
  entrar e sair; as notificações dizem "não lida", tocam o vídeo e têm **Marcar como lida**
  e **Ocultar esta notificação**.
- **Canais, comentários e chat ao vivo:** um canal começa com **Buscar neste canal...**,
  **Inscrição e notificações do canal...** (com a conta: inscrever-se, cancelar e o que o
  sino avisa), **Sobre o canal** e a pasta **Posts** (com a **Pasta acima** e os sons de
  entrar e sair, como as outras); depois vêm os vídeos. Um post abre
  os comentários dele e tem **Ler o post inteiro** e **Tocar o vídeo do post**.
  **Comentários**, nas ações de qualquer vídeo e em **Mais opções** do player, abre os
  comentários com as respostas, a ordem pelos principais ou pelos mais recentes e, com a
  conta, **Escrever um comentário...**, responder, curtir, editar e apagar os seus. Numa
  transmissão, **Ver o chat ao vivo** acompanha o chat, fala as mensagens novas (dá para
  parar) e, com a conta, tem **Enviar uma mensagem...** ou o motivo de não poder escrever.
  Com a conta, os vídeos têm **Salvar em Assistir mais tarde**, o Assistir mais tarde tem
  **Tirar de Assistir mais tarde**, e as suas playlists do YouTube Music têm **Remover da
  playlist do YouTube Music**. A conta fica no botão do canto direito da barra
  do alto: **Conectar conta** sem conta, **Conta:** e o nome com ela, com **Desconectar
  conta** no menu. Busca músicas, vídeos, álbuns e playlists sem precisar de conta, e toca pelo player do app (fila,
  marcadores, retomada, temporizador e equalizador valem para ele). Álbuns e playlists
  abrem numa lista própria, com tocar, tocar em ordem aleatória e adicionar à fila ou a
  uma playlist do KeyTune. As músicas vão para as playlists M3U pelo link
  `music.youtube.com/watch?v=`, o mesmo do Windows, então as playlists servem nos dois.
  Transmissões ao vivo aparecem na busca com "Ao vivo" e tocam pela lista HLS do YouTube.
- **Conta do YouTube Music (opcional):** **Conectar conta** abre a página de login do
  Google dentro do app. A senha fica na página do Google; o KeyTune guarda só o cookie da
  sessão, cifrado com uma chave do Android Keystore e fora do backup, e apaga o que
  ficou no navegador interno. A tela de login fecha sozinha quando chega a qualquer página
  do YouTube com a sessão completa; se não fechar, **Concluir login** guarda a sessão (ou
  avisa que ela ainda não existe). Com a conta aparecem **Para você** (as recomendações, em
  seções), **Suas playlists e mixes**, **Curtidas** e **Histórico**. **Desconectar conta**
  apaga a sessão e a chave. Se a sessão vencer, o conteúdo público continua abrindo, e
  **Entrar de novo** (na lista que não abriu ou no menu do botão Conta) refaz o login. O áudio é pedido sem a conta; só quando o YouTube pede para
  confirmar que não é um robô o pedido é refeito com a sessão, e ela vai só para o
  youtube.com.
- **Mais do KeyTube:** nas ações de um vídeo e em **Mais opções** do player, **Ver
  detalhes** (canal e inscritos, duração, visualizações, curtidas, data e descrição, com
  **Ir para o canal**), **Ver transcrição** (com o tempo de cada fala) e **Ver
  capítulos**, que tocam a partir do capítulo. Em **Preferências**, **KeyTube**:
  **Tocar faixas relacionadas ao fim da playlist** (a rádio do YouTube Music da última
  faixa entra na fila; a tecla A alterna no player), **Verificar notificações do
  YouTube** (nunca ou a cada 5, 15, 30 ou 60 minutos, com aviso falado e notificação do
  Android que abre a tela delas), o grupo **Idioma e região**, na ordem do Windows:
  **Idioma** e **Região** do conteúdo (buscas, Em alta e recomendações) e **Áudio dos
  vídeos dublados** (a faixa que o YouTube entregar, a original ou um idioma), **Pôr no
  histórico da conta** o que tocou e o grupo **SponsorBlock** (**Pular trechos marcados
  pela comunidade SponsorBlock** e **Ajudar o SponsorBlock: enviar trechos novos e
  votar**): pular ou só avisar os trechos marcados pela comunidade (patrocínio,
  autopromoção, interação, vinhetas e outros), desfazer o pulo, marcar e enviar um
  trecho e votar,
  com as teclas do Windows (Ctrl+J e as outras).
- **Textos para ler:** a descrição de um podcast, de um episódio ou de um vídeo, o **Sobre
  o canal**, as informações de uma faixa e os outros textos só de leitura abrem numa
  caixa com um parágrafo por linha, que o TalkBack lê um de cada vez, como o campo de
  leitura do Windows. Os links ficam sublinhados e aparecem nos links do TalkBack: tocar
  duas vezes no parágrafo abre o link dele no navegador, ou pergunta qual, quando há mais
  de um.
- **Manual, histórico e diagnóstico:** como a Ajuda do Windows, em **Preferências**,
  **Geral**, **Sobre**. O **Manual** é este texto, no idioma do app (o espanhol usa o
  inglês enquanto não há tradução), com cada título como cabeçalho do TalkBack. O
  **Histórico de mudanças** lista as versões do KeyTune para Android, com as notas da
  próxima (**Não lançado**) primeiro. Escolha uma versão e expanda só os tópicos que
  quiser ler. O **Diagnóstico** confere, uma linha por item, o
  aplicativo e o canal, o aparelho, a internet, o áudio de um vídeo público do YouTube
  pelos dois caminhos do app (o rápido e a NewPipe, sem a conta), as rádios, os podcasts e
  as letras. Nas ações da tela, **Copiar relatório** e **Compartilhar relatório** levam o
  resultado e as últimas 200 linhas do registro do app, sem conta, cookie nem token.
- **Idiomas:** português (origem), inglês e espanhol. No Android 13 ou mais novo,
  **Preferências**, **Geral**, **Idioma do aplicativo** abre a tela do sistema que troca o
  idioma só do KeyTune.

## Preferências

**Preferências**, no alto da tela, seguem as abas do Windows:

- **Geral:** **Abrir ao iniciar** (Biblioteca, o padrão, Playlists, Rádios, Podcasts,
  KeyTube ou **Última aba usada**, como "Abrir o KeyTube ao iniciar" no Windows; vale
  quando o app começa, não quando a tela é refeita), restaurar a sessão, idioma do
  aplicativo, atualizações e, em **Sobre**, a versão, o **Manual**, o **Histórico de
  mudanças**, o **Diagnóstico** e os **Créditos**, como na Ajuda do Windows.
- **Reprodução:** passo de busca, crossfade, listas novas, **Mostrar o vídeo** (desligado
  de início, como no Windows: com ele ligado, o player mostra a imagem dos vídeos da
  biblioteca e do KeyTube) e ler legendas.
- **Acessibilidade:** avisos falados, sons de aviso e locutor.
- **Biblioteca:** retomar de onde parou, histórico e marcadores.
- **KeyTube:** reprodução, conta do YouTube, idioma e região e SponsorBlock.
- **Rádios e podcasts:** o **Meu país** das rádios e o **País do catálogo** dos
  podcasts, as guias Rádios online e Podcasts do Windows.
- **AutoDJ:** os padrões do AutoDJ (no Windows, ficam em Recursos adicionais).
- **Equalizador:** o mesmo do botão **Equalizador** da barra do alto.
- **Teclado físico:** a lista das teclas, as mesmas do Windows. O S fala o status na
  ordem do Windows: o nome e se toca ou está pausado, a música da rádio, o tempo (ou
  "Transmissão ao vivo."), o item na fila, a repetição A-B, o volume, o que não está no
  padrão (velocidade, tom, aleatório e o modo de repetição, incluindo **Tocar apenas esta
  faixa**) e o temporizador.

## O que o Android não tem

O que o KeyTune para Windows tem e o Android não, quase tudo por limite do sistema:

- Editar as tags de arquivos Opus (a biblioteca de tags do Android não lê Opus).
- Plugins e marketplace.
- Ícone na bandeja, atalhos globais do sistema, player rápido e saída para o fone
  enquanto transmite: o Android já tem a notificação, a tela de bloqueio e os botões
  dos fones para isso.
- Personalizar as teclas do teclado físico (as do Windows já valem como estão).
- Alt+Seta para a esquerda e Alt+Seta para a direita para trocar de faixa: no Android
  essas teclas são do TalkBack (item anterior e próximo). Use Ctrl+Page Up e Ctrl+Page
  Down.
- Trocar a faixa de áudio no YouTube (vale a preferência geral de áudio dos vídeos dublados).
  Em um vídeo local com mais de uma faixa, use **Mais opções > Faixa de áudio**.
- A sessão AutoDJ não volta depois de fechar o app (a fila volta, sem a sessão).
- Os avisos de navegação, que o TalkBack já faz, e os sons de abrir, voltar, trocar de
  guia e fechar o app, que não combinam com a navegação do Android.

## Converter mídia local

Em uma faixa da **Biblioteca** ou de outra lista local, abra as ações e escolha
**Converter mídia**. Para a faixa que está tocando, o comando fica em **Mais opções**.
No teclado físico, `Ctrl+Shift+K` usa a linha com foco ou a mídia atual. Em **Ações**
da pasta da Biblioteca, **Converter arquivos desta pasta** abre as mesmas opções para
um lote, sem incluir as subpastas.

- **Áudio para áudio** e **Vídeo para áudio**: MP3, M4A (AAC), OGG (Vorbis), Opus,
  FLAC ou WAV. A qualidade de áudio com perdas pode ser de 128, 192, 256 ou 320 kbps;
  a taxa é a original, 44100 ou 48000 Hz. Opus sempre usa 48000 Hz.
- **Áudio para vídeo**: MP4, MKV ou WebM em 480p, 720p ou 1080p. O vídeo mostra a
  capa do áudio ou, se ela não existir, um fundo preto.
- **Vídeo para vídeo**: MP4, MKV, WebM, AVI ou MOV. O KeyTune copia as faixas
  compatíveis sem recodificar. Só o MKV mantém as legendas.

Escolha **Mesma pasta do arquivo original** ou **Outra pasta**. O Android pode pedir
que você autorize a pasta no seletor do sistema. A conversão não altera o original e
não substitui outro arquivo. Para acompanhar ou parar, volte à tela da conversão e
use **Cancelar**; a tela informa quantos arquivos terminaram e quais falharam.

## Salvar uma cópia com os efeitos

Achou o tom ou a velocidade certa para uma música? Em **Mais opções**, na parte
**Reprodução**, logo abaixo de **Tom**, **Salvar cópia com os efeitos atuais** grava uma
cópia do arquivo que está tocando com o som que você está ouvindo: tom, velocidade,
equalizador, efeito especial, normalização de volume, compressor e ReplayGain. No
teclado físico, `Ctrl+Alt+S` faz o mesmo. Ficam de fora o crossfade, o AutoDJ, pular silêncio e o
volume.

A caixa **Salvar cópia** começa pela barra **Tom**, de -12 a +12 semitons, no tom do
player; mude-a para salvar a cópia em outro tom sem mexer no player (o meio é o tom
original). Abaixo dela vem uma caixa de seleção marcada para cada outro efeito ligado,
como **Velocidade: 1,25x** ou **Equalizador: Rock**; desmarque o que não quer na cópia.
O botão **Escolher pasta de saída** diz para onde a cópia vai: a pasta do arquivo
original, quando o KeyTune pode gravar nela, ou a última pasta escolhida. Toque nele
para escolher outra no seletor do sistema e depois em **Salvar**.

A cópia fica no mesmo formato e na mesma qualidade da original, com a capa e as tags,
e o nome e o título ganham o que mudou, como `Música (tom +2, 1,25x).mp3`. O original
nunca é alterado nem substituído. O andamento aparece na própria linha de **Mais
opções**; tocar nela ou pressionar `Ctrl+Alt+S` de novo oferece cancelar. A caixa abre
mesmo sem nenhum efeito ligado, para salvar só com outro tom. Só arquivos do aparelho podem ser
copiados assim; baixe antes o que vem da internet.
