# KeyTune para Android

Um player de música e vídeo para celulares Android, feito para quem usa o TalkBack. É a versão de celular do [KeyTune para Windows](../README.pt-BR.md): arquivos do aparelho, YouTube e YouTube Music, rádios online e podcasts, letras, equalizador e AutoDJ, com as mesmas playlists e as mesmas regras.

[![Licença: GPL-3.0](https://img.shields.io/badge/licen%C3%A7a-GPL--3.0-blue)](LICENSE)

**[Releases](https://github.com/Ed-Fe/KeyTune/releases)** · [Manual](docs/manual.md) · [English](README.md)

## O que ele faz

- Toca áudio e vídeo de uma pasta que você escolhe, com velocidade, repetição, ordem aleatória, pular silêncio e temporizador. A reprodução continua em segundo plano, com a notificação, a tela de bloqueio, os fones, o relógio e o carro.
- Playlists em `.m3u8`, os mesmos arquivos do Windows, com exportação para uma pasta do celular. As playlists inteligentes seguem as regras do Windows.
- Mídias longas voltam de onde pararam, com marcadores dentro da faixa e repetição A-B de um trecho.
- KeyTube: YouTube e YouTube Music numa lista só, com busca, links colados, suas playlists, inscrições, notificações, comentários, chat ao vivo, capítulos e transcrições. O SponsorBlock está disponível, desligado por padrão.
- Rádios online do [Radio Browser](https://www.radio-browser.info/), por país, gênero e idioma.
- Podcasts do diretório gratuito da Apple ou de qualquer endereço de feed, com assinaturas, importação e exportação de OPML e downloads.
- Letra da faixa atual, editor de tags para MP3, FLAC, Ogg e M4A, equalizador com os presets do Windows, ReplayGain e normalização de volume, crossfade e um AutoDJ que mixa no ritmo.
- Com teclado físico, valem os atalhos do Windows.
- Interface em português, inglês e espanhol.

O KeyTune fala o que muda (faixa, velocidade, erros, downloads) sem tirar o foco do TalkBack de onde está, e você escolhe quais avisos e sons quer. Quando você abre de novo, a fila volta pausada onde estava.

## Instalação

O KeyTune para Android não está na Play Store. Baixe o `KeyTune-Android.apk` de uma [release](https://github.com/Ed-Fe/KeyTune/releases) e abra no celular; o Android pede uma vez para liberar a instalação de apps pelo navegador ou pelo gerenciador de arquivos. Funciona no Android 8 ou mais novo.

As versões de teste saem do workflow "Android" do GitHub Actions, no artefato `keytune-android-debug`. Elas são assinadas com uma chave de testes, então passar de uma versão de teste para uma de release exige desinstalar o KeyTune uma vez.

## Primeiros passos

- Na aba **Biblioteca**, toque em **Escolher pasta** e escolha a pasta das músicas. O toque duplo num arquivo toca; as outras ações (tocar em seguida, adicionar à fila, adicionar a uma playlist) ficam no menu de ações do TalkBack e no toque longo.
- O mini player, embaixo, abre o player. O primeiro item dele é o bloco do título, com tocar, pausar e trocar de faixa nas ações do TalkBack. **Mais opções** tem duas partes: Reprodução (velocidade, tom, repetição, aleatório, reprodução automática, temporizador, equalizador, AutoDJ) e Mídia atual (marcadores, repetição A-B, letra, tags e o resto).
- **KeyTube** e **Preferências** ficam no alto da tela.
- Com teclado físico, **Preferências > Teclado físico** lista as teclas.

Todo o resto está no [manual](docs/manual.md).

## Rodar a partir do código

Precisa do JDK 17 e do Android SDK (o Android Studio traz os dois).

```
git clone https://github.com/Ed-Fe/KeyTune.git
cd KeyTune/android
./gradlew assembleDebug
```

O APK fica em `app/build/outputs/apk/debug/`. Testes de unidade: `./gradlew testDebugUnitTest`. A cada push que muda a pasta `android/`, o GitHub Actions compila o app, roda os testes e o lint, abre cada tela num emulador e guarda o APK de teste. Os APKs das releases são assinados com uma chave guardada nos secrets do repositório (veja [signing/README.md](signing/README.md)). Testar com o TalkBack, traduções e atualizações estão nas [notas de desenvolvimento](docs/development.md).

## Contribuir

- Problemas: [abra uma issue](https://github.com/Ed-Fe/KeyTune/issues/new/choose), diga que é do app Android e informe a versão do Android e o modelo do celular.
- Ideias e dúvidas: [discussões](https://github.com/Ed-Fe/KeyTune/discussions).
- Código: leia o [CONTRIBUTING.md](../CONTRIBUTING.md).
- Traduções: o português, que é a origem, fica em `app/src/main/res/values/strings.xml`; inglês e espanhol ficam em `i18n/en.po` e `i18n/es.po` (veja as [notas de desenvolvimento](docs/development.md#traduções)).

## Créditos

Criado por [Eduardo Ferreira](https://github.com/Ed-Fe), com as pessoas citadas no [README do Windows](../README.pt-BR.md#créditos).

Feito com [AndroidX Media3](https://developer.android.com/media/media3), [NewPipe Extractor](https://github.com/TeamNewPipe/NewPipeExtractor), [jaudiotagger](https://bitbucket.org/ijabz/jaudiotagger), [Radio Browser](https://www.radio-browser.info/), [LRCLIB](https://lrclib.net/) e [SponsorBlock](https://sponsor.ajay.app/). Os efeitos das transições do AutoDJ são do [Mixkit](https://mixkit.co/) (veja `src/player/autodj/sounds/LICENSE.md` na raiz) e os sons de aviso são CC0 (veja [CUES_LICENSE.md](CUES_LICENSE.md)), os mesmos do Windows.

Parte do código foi escrita com a ajuda de um assistente de IA (Claude Code).

## Licença

[GPL-3.0](LICENSE), porque o app usa a NewPipe Extractor, que é GPL-3.0. Isso vale só para a pasta `android/`; o KeyTune para Windows segue com a [licença MIT](../LICENSE).
