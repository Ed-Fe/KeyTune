# KeyTune para Android

Primeira versão do KeyTune para celular, feita para quem usa o TalkBack. Ela segue as
regras do KeyTune para Windows (marcadores, repetição A-B, pular silêncio, retomada de
mídias longas, temporizador, equalizador, playlists M3U, rádios do Radio Browser,
podcasts e o KeyTube, do YouTube Music), com componentes nativos do Android.

Este app não vai para a Play Store: ele é instalado pelo APK.

O app fica nesta pasta por enquanto e não mexe no app do Windows. Ele pode ir para um
repositório próprio depois, sem mudanças no código.

## O que tem nesta versão

- **Biblioteca:** o usuário escolhe uma pasta (o Android pede a permissão só dela) e
  navega por pastas e arquivos em ordem natural. Toca a pasta, com ou sem subpastas,
  adiciona à fila e busca pelo nome em toda a biblioteca. Playlists M3U da pasta tocam
  direto ou são importadas; caminhos do Windows (`D:\Música\faixa.mp3`) são procurados
  entre os arquivos da pasta escolhida.
- **Segundo plano:** serviço de mídia do Media3 com notificação, tela de bloqueio, fones,
  relógio e carro. Continua tocando com a tela desligada e fora do app.
- **Playlists:** criar, renomear, apagar, tocar, tocar em ordem aleatória, mudar itens de
  lugar e tirar itens. São gravadas em M3U8, como no Windows. **Exportar em M3U8** salva
  uma playlist numa pasta do aparelho (o seletor do Android pede o nome), e **Exportar
  todas em M3U8**, nas ações da tela Playlists, salva todas numa pasta escolhida; um nome
  que já existe na pasta ganha um número em vez de apagar o arquivo antigo. Os arquivos
  vão com o caminho relativo à pasta da playlist (`../Rock/faixa.mp3`), como o **Salvar
  playlist** do Windows, então a playlist abre no Windows copiada junto com as músicas.
- **Player:** abre pelo mini player (e pela notificação). Tem só o que está tocando, num
  bloco que é o título da tela e tem tocar, pausar, trocar de faixa, voltar, avançar e
  novo marcador no menu de ações do TalkBack; a barra de posição; anterior, tocar/pausar
  e próxima; a fila; e **Mais opções**, com velocidade, repetição, aleatório, pular
  silêncio, temporizador, equalizador, marcadores, repetição A-B, adicionar a uma
  playlist, letra, editar tags e informações.
- **Ações da faixa:** a fila, as playlists, a biblioteca, o KeyTube e os episódios
  oferecem as mesmas: tocar, tocar em seguida, adicionar à fila, adicionar a uma playlist,
  editar tags (nos arquivos da biblioteca) e informações.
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
  telefone, vinil, festa no vizinho e som automotivo incluídos), e presets próprios:
  novo, duplicar, renomear e excluir. A pré-amplificação e as 10 bandas do Windows andam
  meio decibel por gesto; os presets embutidos não mudam (use Duplicar). No grupo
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
- **Retomada:** mídias longas voltam de onde pararam. Em **Preferências**, **Reprodução**,
  ficam a duração mínima (padrão 10 minutos) e a margem do começo e do fim (padrão 30
  segundos), como no Windows. **Restaurar sessão ao iniciar** (ligado) traz de volta a
  última fila, pausada na mesma faixa e no mesmo ponto, quando o app abre de novo.
- **Ler legendas:** como no Windows, fala cada fala da legenda de um vídeo da biblioteca,
  a que vem dentro do arquivo ou um `.srt`, `.vtt` ou `.ass` com o mesmo nome ao lado
  dele. Fica em **Preferências**, **Reprodução** (ligado), e Ctrl+Alt+G alterna.
- **Abrir com o KeyTune:** áudio, vídeo e playlists M3U abertos pelo gerenciador de
  arquivos ou por outro app tocam direto; da playlist toca o que estiver na biblioteca
  ou na internet. Links do YouTube tocados ou compartilhados em outro app também abrem
  no KeyTube: o vídeo toca, a playlist e o canal abrem na lista.
- **Playlists inteligentes:** em **Biblioteca inteligente**, as regras do Windows
  (favoritas, nota mínima, pasta, não tocadas há N dias, tocadas pelo menos N vezes,
  nunca tocadas, sem as da internet, ordem e limite), com criar, editar, excluir, tocar
  e tocar em ordem aleatória. As regras ficam guardadas e a lista se refaz ao abrir.
- **Acessibilidade:** como a guia do Windows. **Avisos falados** liga e desliga cada
  categoria (reprodução, troca de faixa, velocidade, modos, progresso, confirmações,
  erros, capítulos, chat, notificações, downloads e temporizador). **Sons de aviso**
  tocam os mesmos sons do Windows (mensagem e fim do chat, notificação, curtir, sucesso,
  falha, fila, trecho pulado, download e temporizador), com volume e cada som à parte.
  O **Modo locutor** fala o nome da faixa no começo dela ("Você está ouvindo..., na
  KeyTune FM"), com a voz, a velocidade e o volume escolhidos, baixando a música
  enquanto fala.
- **Crossfade e fade ao pausar:** como no Windows. Em **Ajustes**, no grupo **Avanço e
  transição entre faixas**, ficam **Crossfade (segundos, 0 desativa)**, de 0 a 12 (padrão
  0), e **Aplicar crossfade ao trocar de faixa manualmente** (padrão desligado). A curva é
  a do Windows (uma faixa sobe enquanto a outra desce, sem buraco no volume), e não vale
  para transmissões ao vivo, rádios, repetição de uma faixa, repetição A-B nem o
  temporizador ao fim da faixa. Pausar e parar sempre baixam o volume em 180 ms antes;
  retomar não tem fade, igual ao Windows.
- **AutoDJ:** como no Windows. Analisa as músicas da fila (batidas, frases, tom, energia e
  volume), escolhe a próxima entre as seis seguintes e faz a transição no ritmo: a que
  entra começa numa frase dela, no andamento da que sai e acertando o compasso, com 8, 16
  ou 32 batidas e as curvas dos perfis **Suave**, **Festa** e **Eletrônica**, e um efeito
  curto de DJ no começo, se ligado. Fica em **Preferências**, **AutoDJ**, e cada playlist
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
  voltar volta à lista anterior.
- **Rádios:** as pastas do Windows: favoritas, recentes, mais ouvidas do país e do
  mundo, países (com o top, os estados e a lista em ordem alfabética), gêneros e
  idiomas. Busca com **Onde buscar**, endereço de stream colado na busca, rádios
  cadastradas à mão e o envio de uma rádio ao diretório.
- **Podcasts:** as pastas do Windows: assinaturas, episódios novos, continuar ouvindo,
  ouvidos recentemente e os mais ouvidos do país. Busca por podcast ou episódio,
  endereço de feed colado, e importar e exportar OPML.
- **Atualizações:** como no Windows. Em **Ajustes**, no grupo **Atualizações**, ficam o
  **Canal de atualização** (Estável, o padrão, ou Alfa, com confirmação) e **Verificar
  atualizações**. O app também verifica sozinho 2 segundos depois de abrir e só fala
  quando há versão nova. A caixa mostra as duas versões, o arquivo, o tamanho, o aviso
  de alfa e o que mudou; **Baixar e instalar** baixa o `KeyTune-Android.apk` da release
  do GitHub, confere o SHA-256 do `.sha256` ao lado e entrega ao instalador do Android.
- **KeyTube (YouTube Music):** abre pelo botão KeyTube da barra do alto. A tela segue o
  Windows: a busca (**Buscar ou colar link**), os botões **Onde buscar** (YouTube Music
  ou YouTube) e **Tipo**, o Buscar e a lista. No YouTube Music, o Tipo é músicas, vídeos,
  álbuns, artistas ou playlists; no YouTube, vídeos, **Ao vivo** (só transmissões ao
  vivo), canais ou playlists. Um link colado na busca abre direto: playlist ou mix (a
  playlist vem antes do vídeo, como no Windows), vídeo ou canal. O início segue o
  Windows: o grupo **YouTube** (com a conta: **Recomendados do YouTube**, **Assistir mais
  tarde**, **Vídeos curtidos do YouTube**, **Histórico do YouTube**, **Vídeos das
  inscrições**, **Canais inscritos**, **Shorts** e **Notificações**), o grupo **YouTube
  Music** (**Para você no YouTube Music** e, com a conta, **Suas playlists e mixes**,
  **Curtidas** e **Histórico do YouTube Music**), **Em alta** (Global e os países, por
  continente) e **Moods e gêneros**. O Voltar sobe um nível, com o foco na pasta de onde
  se saiu. As notificações dizem "não lida", tocam o vídeo e têm **Marcar como lida** e
  **Ocultar esta notificação**.
- **Canais, comentários e chat ao vivo:** um canal começa com **Buscar neste canal...**,
  **Inscrição e notificações do canal...** (com a conta: inscrever-se, cancelar e o que o
  sino avisa), **Sobre o canal** e a pasta **Posts**; depois vêm os vídeos. Um post abre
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
  do YouTube com a sessão gravada; se não fechar, **Concluir login** guarda a sessão (ou
  avisa que ela ainda não existe). Com a conta aparecem **Para você** (as recomendações, em
  seções), **Suas playlists e mixes**, **Curtidas** e **Histórico**. **Desconectar conta**
  apaga a sessão e a chave. O áudio é pedido sem a conta; só quando o YouTube pede para
  confirmar que não é um robô o pedido é refeito com a sessão, e ela vai só para o
  youtube.com.
- **Mais do KeyTube:** nas ações de um vídeo e em **Mais opções** do player, **Ver
  detalhes** (canal e inscritos, duração, visualizações, curtidas, data e descrição, com
  **Ir para o canal**), **Ver transcrição** (com o tempo de cada fala) e **Ver
  capítulos**, que tocam a partir do capítulo. Em **Preferências**, **KeyTube**:
  **Tocar faixas relacionadas ao fim da playlist** (a rádio do YouTube Music da última
  faixa entra na fila; a tecla A alterna no player), **Áudio dos vídeos dublados** (a
  faixa que o YouTube entregar, a original ou um idioma), **Verificar notificações do
  YouTube** (nunca ou a cada 5, 15, 30 ou 60 minutos, com aviso falado e notificação do
  Android que abre a tela delas), **Idioma** e **Região** do conteúdo (buscas, Em alta e
  recomendações), **Pôr no histórico da conta** o que tocou e o grupo **SponsorBlock**:
  pular ou só avisar os trechos marcados pela comunidade (patrocínio, autopromoção,
  interação, vinhetas e outros), desfazer o pulo, marcar e enviar um trecho e votar,
  com as teclas do Windows (Ctrl+J e as outras).
- **Idiomas:** português (origem), inglês e espanhol.

## Como compilar

Precisa do JDK 17 e do Android SDK (o Android Studio já traz os dois).

```
cd android
./gradlew assembleDebug
```

O APK fica em `app/build/outputs/apk/debug/`. Os APKs de teste são assinados com a chave
de `signing/debug.keystore`, que fica no repositório para que cada APK do CI instale por
cima do anterior (veja [signing/README.md](signing/README.md)). Quem tinha um APK de antes
dessa chave precisa desinstalar o KeyTune uma vez. A cada push que muda a pasta `android/`,
o GitHub Actions compila, roda os testes e o lint, e guarda o APK de teste como artefato
da execução (workflow "Android").

Testes de unidade (regras de marcadores, A-B, M3U, caminhos, feeds, OPML, retomada,
curvas do equalizador, compressor e ReplayGain, versões e canais de atualização, e links
e assinatura do KeyTube):

```
./gradlew testDebugUnitTest
```

## Traduções

Os textos em português ficam em `app/src/main/res/values/strings.xml`. As traduções
ficam em `i18n/en.po` e `i18n/es.po`; depois de mudar um texto:

```
python3 scripts/po_to_strings.py pot     # atualiza o modelo i18n/keytune-android.pot
python3 scripts/po_to_strings.py check   # mostra o que falta traduzir
python3 scripts/po_to_strings.py build   # gera values-en e values-es
```

Textos sem marcadores que já existem no catálogo do Windows são aproveitados dele.

## Como testar com o TalkBack

1. Instale o APK de teste (`adb install app-debug.apk`, ou abra o arquivo no celular).
2. Ligue o TalkBack e abra o KeyTune. Na aba Biblioteca, toque em **Escolher pasta** e
   escolha a pasta das músicas.
3. Passe pelas linhas com um dedo: cada linha lê o nome e o tipo juntos. O toque duplo
   abre a pasta ou toca o arquivo. As outras ações (tocar em seguida, adicionar à fila,
   adicionar a uma playlist) ficam no menu de ações do TalkBack e no toque longo.
4. Ao entrar numa pasta, o foco vai para a primeira linha; ao voltar, para a pasta de onde
   você saiu. O gesto de voltar sobe uma pasta.
5. Na aba Tocando, o primeiro item é o bloco do título: abra o menu de ações do TalkBack
   nele para tocar, pausar e trocar de faixa. Confira os botões, a barra de posição (o
   TalkBack lê o tempo, não a porcentagem; deslize para cima e para baixo para voltar e
   avançar) e as chaves.
6. Ligue o temporizador por 5 minutos e espere o aviso; ligue **ao fim da faixa atual** e
   veja a reprodução pausar quando a faixa acaba. Abra o equalizador, escolha um preset,
   duplique-o e mexa numa banda com o deslizar para cima e para baixo; troque o
   compressor e o ReplayGain.
7. Crie um marcador, use a repetição A-B e o pular silêncio: as frases aparecem na linha
   de avisos e o TalkBack as lê sem tirar o foco de onde está.
8. Bloqueie a tela com a música tocando: ela tem que continuar, e os controles da
   notificação e da tela de bloqueio têm que funcionar.
9. Toque em **KeyTube** na barra do alto, busque uma música e toque nela. Troque o
   **Tipo** para álbuns, abra um álbum e use **Ações** e **Tocar**. O gesto de voltar sai
   dos resultados e volta ao início. Pelo menu de ações, mande uma música
   para uma playlist do KeyTune e confira que ela toca pela aba Playlists. Troque **Onde
   buscar** para YouTube e o Tipo para **Ao vivo**; cole um link de vídeo, de playlist e
   de canal na busca; abra **Em alta** e **Moods e gêneros**.
10. Em **Ajustes**, ponha o crossfade em 6 segundos e toque uma playlist: perto do fim de
    cada faixa a próxima entra subindo enquanto a atual desce. Ligue **Aplicar crossfade
    ao trocar de faixa manualmente** e use **Próxima**. Pause e confira o fade curto.
11. Toque no botão **Conectar conta**, no canto direito da barra do alto, e entre na
    conta do Google (de preferência uma conta de teste). A tela deve fechar sozinha e o
    TalkBack deve falar "Conta do YouTube Music conectada"; se não fechar, toque em
    **Concluir login**. O botão passa a dizer **Conta:** e o nome. Abra **Para você**,
    **Suas playlists e mixes**, **Curtidas** e **Histórico**, e depois use **Desconectar
    conta** no menu do botão.

12. Em **Ajustes**, toque em **Verificar atualizações**: sem versão nova, a resposta é
    "Você já está na versão mais recente." Troque o **Canal de atualização** para Alfa e
    confira a confirmação.

Para conferir se o áudio em segundo plano segue as regras novas do Android 17 (que corta
o áudio de apps sem serviço de mídia ativo), rode antes:

```
adb shell cmd audio set-enable-hardening throw
```

## Atualizações e releases

O atualizador lê as mesmas releases do Windows (`ed-fe/KeyTune`; as variáveis
`MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER` e `_NAME`, na hora de compilar, apontam para outro
repositório para testes). O canal estável lê `/releases/latest`; o alfa lê as 30
releases mais novas e escolhe a maior versão que já tem o `KeyTune-Android.apk` e o
`KeyTune-Android.apk.sha256`. A versão do app é o `APP_VERSION` de
`src/player/constants.py`, a mesma do Windows; o workflow de release pode trocá-la com
`-Pkeytune.versionName=2.7.0-alpha.12 -Pkeytune.versionCode=12`.

Para instalar, o Android exige a permissão `REQUEST_INSTALL_PACKAGES` (no manifesto) e,
do Android 8 em diante, que a pessoa libere o KeyTune em **Instalar apps
desconhecidos**; o app abre essa tela de ajustes e continua sozinho na volta. O sistema
ainda pede a confirmação de instalar.

O Android só instala um APK por cima de outro assinado com a mesma chave. Os APKs de
teste usam a chave de testes do repositório; os das releases precisam de uma chave
própria, guardada nos secrets do GitHub, e quem estiver com um APK de teste desinstala o
KeyTune uma vez para passar para eles. O app avisa antes de tentar quando as chaves não
batem. Ainda não há APK nas releases: falta o job de Android no workflow de release.

## O que fica para depois

O que o KeyTune para Windows tem e o Android não, quase tudo por limite do sistema:

- Converter mídia (o Windows usa o FFmpeg, que não vem no Android).
- Editar as tags de arquivos Opus (a biblioteca de tags do Android não lê Opus).
- Plugins e marketplace.
- Ícone na bandeja, atalhos globais do sistema, player rápido e saída para o fone
  enquanto transmite: o Android já tem a notificação, a tela de bloqueio e os botões
  dos fones para isso.
- Personalizar as teclas do teclado físico (as do Windows já valem como estão).
- Escolher a faixa de áudio do vídeo que está tocando (vale a preferência geral de
  áudio dos vídeos dublados).
- A sessão AutoDJ não volta depois de fechar o app (a fila volta, sem a sessão).
- Os avisos de navegação, que o TalkBack já faz, e os sons de abrir, voltar e trocar
  de guia, que não combinam com a navegação do Android.

## Licença

O app Android é distribuído sob a **GPL-3.0** (o texto está em [LICENSE](LICENSE)),
porque usa a [NewPipeExtractor](https://github.com/TeamNewPipe/NewPipeExtractor), que é
GPL-3.0. Isso vale só para a pasta `android/`; o KeyTune para Windows segue com a
licença da raiz do repositório.

Os efeitos sonoros das transições do AutoDJ (`app/src/main/res/raw`) são os mesmos do
Windows, do Mixkit, sob a licença gratuita de efeitos sonoros do serviço (veja
`src/player/autodj/sounds/LICENSE.md` na raiz do repositório). Os sons de aviso
(`cue_*.wav`) também são os do Windows, CC0 (veja [CUES_LICENSE.md](CUES_LICENSE.md)).
