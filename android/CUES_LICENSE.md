# Sons de aviso do app Android

Os arquivos `app/src/main/res/raw/cue_*.wav` são cópias dos sons de aviso do KeyTune para Windows (`src/player/interface_sounds/sounds`), todos sob Creative Commons Zero (CC0): http://creativecommons.org/publicdomain/zero/1.0/

- `cue_segment_skipped.wav` foi gerado por síntese para o KeyTune e é dedicado ao domínio público sob a mesma CC0.
- `cue_update_available.wav` vem de **miscellaneous jingle**, de mieki256: https://opengameart.org/content/miscellaneous-jingle
- `cue_app_opened.wav` vem de **Level up, power up, Coin get (13 Sounds)**, de wobbleboxx: https://opengameart.org/content/level-up-power-up-coin-get-13-sounds
- Os demais vêm do pacote **Interface Sounds (1.0)**, de Kenney (www.kenney.nl): https://kenney.nl/assets/interface-sounds (entre eles `cue_loading.wav`, de `scroll_003.ogg`, e `cue_question.wav`, de `error_004.ogg`).

A origem de cada um está em `src/player/interface_sounds/sounds/LICENSE.md`. Na cópia, cada som foi levado à mesma intensidade média (cerca de -20 dB, sem passar de 29000 no pico), a conta que o Windows faz ao tocar (`level_gain`), para que nenhum saia mais alto que o outro.
