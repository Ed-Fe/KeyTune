# KeyTune para Android: notas de desenvolvimento

O que quem mexe no código do app Android precisa saber além do [README](../README.pt-BR.md).

## Dependência do yt-dlp

No checkout do KeyTune, rode `git submodule update --init --recursive` antes de compilar.
O submódulo em `android/vendor/youtubedl-android-next` aponta para o commit revisado do
fork do KeyTune e é compilado como um build Gradle incluído. Use JDK 21 e instale as
plataforma do SDK Android 37.0, sem mudar o Android mínimo ou o alvo do app. O APK inclui apenas os ABIs de 64 bits que o app
já usa para o FFmpegKit, e precisa extrair as bibliotecas nativas porque o Python é
iniciado como subprocesso. Não há atualização automática do motor em tempo de execução.

Não encaminhe cookies do KeyTube a sites externos: só um pedido do KeyTube (com `videoId`)
leva a sessão ao yt-dlp, num arquivo temporário do cache que é apagado ao terminar, ao abrir o
app e ao sair da conta. O resolvedor aceita HTTP(S) e só
repassa cabeçalhos não autenticados necessários ao stream. Teste URL direta, HLS, lista
M3U e uma página pública compatível por **Abrir link de mídia**; teste a preferência
pela rota nativa e o fallback do YouTube, além de cancelar o download sem deixar arquivos
parciais. O fork roda a validação estática e de execução em um emulador de 16 KB.

## Testes e CI

Testes de unidade (regras de marcadores, A-B, M3U, caminhos, feeds, OPML, retomada,
curvas do equalizador, compressor e ReplayGain, versões e canais de atualização, e links
e assinatura do KeyTube):

```
./gradlew testDebugUnitTest
```

A cada push que muda a pasta `android/`, o workflow "Android" do GitHub Actions compila,
roda os testes e o lint, abre cada tela num emulador (`connectedDebugAndroidTest`) e
guarda o APK de teste como artefato (`keytune-android-debug`). Os APKs de teste são
assinados com a chave de `signing/debug.keystore`, que fica no repositório para que cada
APK do CI instale por cima do anterior (veja [signing/README.md](../signing/README.md)).

## Traduções

Os textos em português ficam em `app/src/main/res/values/strings.xml`. As traduções
ficam em `i18n/en.po` e `i18n/es.po`; depois de mudar um texto:

```
python3 scripts/po_to_strings.py pot     # atualiza o modelo i18n/keytune-android.pot
python3 scripts/po_to_strings.py check   # mostra o que falta traduzir
python3 scripts/po_to_strings.py build   # gera values-en e values-es
```

Textos sem marcadores que já existem no catálogo do Windows são aproveitados dele.

## Manual e histórico de mudanças

O app mostra em **Preferências**, **Geral**, **Sobre** o manual e o histórico de mudanças
do Android, e não os do Windows. A tarefa `copyKeyTuneDocs` de `app/build.gradle.kts` põe
no APK o `docs/manual.md` e o `docs/manual.en.md` (o espanhol usa o inglês enquanto não
houver `manual.es.md`), a pasta `docs/changelog` inteira e os créditos do Windows
(`../docs/credits*.md`).

O histórico segue as regras do Windows (`.github/instructions/writing.instructions.md`):
um arquivo por versão, `X.Y.Z.md` em português e `X.Y.Z.en.md` e `X.Y.Z.es.md` com os
mesmos títulos e itens, na mesma ordem. O que ainda não saiu fica em `unreleased.md` (e
`.en` e `.es`), que o app mostra primeiro, como **Não lançado**. Ao lançar uma versão,
renomeie os três arquivos para o número dela e troque o título por
`## [X.Y.Z] - AAAA-MM-DD`; a data aparece por extenso na lista das versões.

## Como testar com o TalkBack

1. Instale o APK de teste (`adb install app-debug.apk`, ou abra o arquivo no celular).
2. Ligue o TalkBack e abra o KeyTune. Na aba Biblioteca, toque em **Escolher pasta** e
   escolha a pasta das músicas.
3. Passe pelas linhas com um dedo: cada linha lê o nome e o tipo juntos. O toque duplo
   abre a pasta ou toca o arquivo. As outras ações (tocar em seguida, adicionar à fila,
   adicionar a uma playlist) ficam no menu de ações do TalkBack e no toque longo.
4. Ao entrar numa pasta, o foco vai para a primeira linha; ao voltar, para a pasta de onde
   você saiu. O gesto de voltar sobe uma pasta.
5. No player (o mini player o abre), o primeiro item é o bloco do título: abra o menu de ações do TalkBack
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
10. Em **Preferências**, **Reprodução**, ponha o crossfade em 6 segundos e toque uma playlist: perto do fim de
    cada faixa a próxima entra subindo enquanto a atual desce. Ligue **Aplicar crossfade
    ao trocar de faixa manualmente** e use **Próxima**. Pause e confira o fade curto.
11. Toque no botão **Conectar conta**, no canto direito da barra do alto, e entre na
    conta do Google (de preferência uma conta de teste). A tela deve fechar sozinha e o
    TalkBack deve falar "Conta do YouTube Music conectada"; se não fechar, toque em
    **Concluir login**. O botão passa a dizer **Conta:** e o nome. Abra **Para você**,
    **Suas playlists e mixes**, **Curtidas** e **Histórico**, e depois use **Desconectar
    conta** no menu do botão.
12. Em **Preferências**, **Geral**, toque em **Verificar atualizações**: sem versão nova, a resposta é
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
KeyTune uma vez para passar para eles. No APK de teste, a caixa de versão nova já diz isso
e troca **Baixar e instalar** por **Abrir a página da versão**; em qualquer outro caso de
chaves diferentes, o app avisa depois de baixar, antes de tentar instalar.

O job `build-android` do workflow de release (`.github/workflows/release-windows.yml`)
compila o APK de release com a versão que o job do Windows calculou e o número da
execução como `versionCode`, assina com a chave dos secrets `KEYTUNE_ANDROID_*` e publica
o `KeyTune-Android.apk` e o `.sha256` na release estável e na alfa. Sem os secrets, ele
para com uma mensagem e nada é publicado. Como criar a chave e os secrets está em
[docs/releases.md](../../docs/releases.md#app-android).

A compilação de release passa pelo R8 (`isMinifyEnabled`), que tira e renomeia código. Para
não quebrar só no celular, o workflow "Android" também compila o APK de release em todo
push, assinado com uma chave descartável criada na própria execução e nunca guardada, e o
abre no emulador passando por cada tela (`scripts/release_smoke.py`). Para compilar um APK
de release na sua máquina, defina `KEYTUNE_ANDROID_KEYSTORE_FILE`,
`KEYTUNE_ANDROID_KEYSTORE_PASSWORD`, `KEYTUNE_ANDROID_KEY_ALIAS` e
`KEYTUNE_ANDROID_KEY_PASSWORD`; sem elas, `assembleRelease` para.

## Conversão local com FFmpeg

O conversor Android usa o AAR GPL `dev.ffmpegkit-maintained:ffmpeg-kit-full-gpl:8.1.9`
do Maven Central. A [receita e o código-fonte dessa versão](https://github.com/ffmpegkit-maintained/ffmpeg/tree/v8.1.9-lts-android) estão no commit
`469e560b89a9ba4cab357d2c306c676b0c611745`. SHA-256 do AAR:
`72094919ac812598ec3f77ba2631e5b2dbd50b1daa98dfa64e9fc565f2b52ede`.
Ao distribuir o APK, preserve os avisos e licenças fornecidos no AAR e disponibilize
o código-fonte correspondente e a receita de compilação das dependências nativas.

Esse AAR inclui somente `arm64-v8a` e `x86_64`. Antes do lançamento, valide
a instalação e a conversão num telefone ARM64 e no emulador x86-64, e confira o
alinhamento de 16 KB do APK final. Aparelhos exclusivamente de 32 bits precisam de
um build NDK adicional se continuarem na lista de aparelhos compatíveis.

A entrada e a saída da conversão ficam em arquivos temporários privados. O
resultado só é copiado para a pasta escolhida depois de a conversão completar.
Reserve espaço para a mídia original temporária, a conversão e a cópia final.
