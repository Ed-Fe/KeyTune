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
- **Player:** serviço de mídia do Media3 com notificação, tela de bloqueio, fones,
  relógio e carro. Continua tocando com a tela desligada e fora do app.
- **Playlists:** criar, renomear, apagar, tocar, tocar em ordem aleatória, mudar itens de
  lugar e tirar itens. São gravadas em M3U8, como no Windows.
- **Tocando:** o que está tocando num bloco só, que é o título da tela e tem tocar,
  pausar, trocar de faixa, voltar, avançar e novo marcador no menu de ações do TalkBack.
  Depois vêm a barra de posição, tocar/pausar, anterior e próxima, voltar e avançar (o
  botão diz o passo), a fila, e os grupos **Reprodução** (velocidade, repetição,
  aleatório, pular silêncio, temporizador, equalizador) e **Marcadores e repetição A-B**.
- **Temporizador:** pausa depois de 5, 10, 15, 30, 45, 60, 90 ou 120 minutos, de um
  tempo digitado (1 a 720) ou ao fim da faixa atual, e avisa quando faltam 5 minutos e
  quando falta 1. Pausa em vez de parar, como no Windows.
- **Equalizador:** o do próprio Android, com os presets de curva do Windows ajustados às
  bandas do aparelho, e uma barra por banda que anda meio decibel por gesto. Os presets
  que precisam de outros efeitos (rádios FM e AM, telefone, vinil, festa no vizinho, som
  automotivo) ainda não existem aqui.
- **Marcadores e repetição A-B:** criar, ir para o anterior e o próximo, renomear e apagar;
  repetição A-B marcando início e fim, ou entre os marcadores.
- **Retomada:** mídias com mais de 10 minutos voltam de onde pararam.
- **Crossfade e fade ao pausar:** como no Windows. Em **Ajustes**, no grupo **Avanço e
  transição entre faixas**, ficam **Crossfade (segundos, 0 desativa)**, de 0 a 12 (padrão
  0), e **Aplicar crossfade ao trocar de faixa manualmente** (padrão desligado). A curva é
  a do Windows (uma faixa sobe enquanto a outra desce, sem buraco no volume), e não vale
  para transmissões ao vivo, rádios, repetição de uma faixa, repetição A-B nem o
  temporizador ao fim da faixa. Pausar e parar sempre baixam o volume em 180 ms antes;
  retomar não tem fade, igual ao Windows.
- **Telas de lista:** todas seguem a ordem do KeyTune para Windows: a busca no alto
  (quando a tela tem), o nome da lista atual como cabeçalho do TalkBack, com o botão de
  ações da tela ao lado (o nome da ação, quando é uma só, ou **Ações**, que abre um
  menu), e a lista. Pastas e resultados de busca abrem na mesma lista, e o gesto de
  voltar volta à lista anterior.
- **Rádios:** no início, as pastas **Rádios favoritas**, **Mais ouvidas** do país e
  **Mais ouvidas no mundo**; busca pelo nome; **País das rádios** e **Tocar endereço** no
  botão Ações.
- **Podcasts:** busca no diretório da Apple, assinatura pelo feed, episódios com data,
  duração, "ouvido" e "parou em".
- **KeyTube (YouTube Music):** abre pelo botão KeyTube da barra do alto. A tela segue o
  Windows: a busca (**Buscar ou colar link**), os botões **Onde buscar** (YouTube Music
  ou YouTube) e **Tipo**, o Buscar e a lista. No YouTube Music, o Tipo é músicas, vídeos,
  álbuns, artistas ou playlists; no YouTube, vídeos, **Ao vivo** (só transmissões ao
  vivo), canais ou playlists. Um link colado na busca abre direto: playlist ou mix (a
  playlist vem antes do vídeo, como no Windows), vídeo ou canal. Sem conta, o início
  mostra **Para você**, **Em alta** (Global e os países, por continente) e **Moods e
  gêneros**; com a conta aparecem também **Suas playlists e mixes**, **Curtidas** e
  **Histórico**. A conta fica no botão do canto direito da barra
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

Testes de unidade (regras de marcadores, A-B, M3U, caminhos, feeds, retomada, curvas do
equalizador e links e assinatura do KeyTube):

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
   veja a reprodução pausar quando a faixa acaba. Abra o equalizador, escolha um preset
   e mexa numa banda com o deslizar para cima e para baixo.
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

Para conferir se o áudio em segundo plano segue as regras novas do Android 17 (que corta
o áudio de apps sem serviço de mídia ativo), rode antes:

```
adb shell cmd audio set-enable-hardening throw
```

## O que fica para depois

- KeyTube: letras, capítulos, comentários, curtir e criar playlists na conta, as pastas
  do YouTube com a conta (recomendados, inscrições, assistir mais tarde) e escolher entre
  várias contas do Google.
- AutoDJ, ReplayGain e gravação de tags.
- Exportar playlists em M3U para a biblioteca.
- Atalhos de teclado físico.
- Retomar a reprodução depois de reiniciar o celular.

## Licença

O app Android é distribuído sob a **GPL-3.0** (o texto está em [LICENSE](LICENSE)),
porque usa a [NewPipeExtractor](https://github.com/TeamNewPipe/NewPipeExtractor), que é
GPL-3.0. Isso vale só para a pasta `android/`; o KeyTune para Windows segue com a
licença da raiz do repositório.
