# Estado da migração

Cada etapa do `PLANO.md`, com o que já foi conferido e como. "Conferido" quer
dizer que um teste automático passou. O teste com o NVDA é de uma pessoa e fica
em `TESTES_NVDA.md`.

Quase tudo da lista de funções já está escrito. O que ainda não foi feito está na
segunda tabela, e o que nunca foi visto funcionando de verdade (conta real do
YouTube, MPV real, instalador, NVDA) está na terceira.

| Etapa | Estado | Como foi conferido |
| --- | --- | --- |
| 1. Medir e listar | Feita, menos a medida em computador real | Lista em `FUNCOES.md`; tempos do Python medidos no Windows do GitHub |
| 2. Provar a base | Feita, falta o NVDA | Janela aberta em menos de 0,1 s no Windows do GitHub; teclas, fala pedida e nome dos controles |
| 3. Dados | Feita | Configurações, atalhos, playlists, marcadores e sessão comparados com arquivos gravados pelo próprio Python; banco da biblioteca lido e gravado pelos dois |
| 4. Player | Escrita | Uso pelo teclado em teste automático e teclas ao acaso; a passagem entre faixas (volume, mudo do SponsorBlock, pular silêncio) foi revisada e tem testes sem MPV |
| 5. Biblioteca | Pronta no código | Testes do banco e uso pelo teclado; editor de tags escolhe uma faixa da seleção |
| 6. Rádio, podcasts e letras | Pronta no código | Leitura das respostas testada; consulta de verdade no GitHub; cadastro no diretório e mescla de idiomas |
| 7. YouTube | Pronta no código: busca, link, reprodução, conta, detalhes, comentários, posts, canal, transcrição, capítulos, chat ao vivo, notificações, inscrições, SponsorBlock, playlists da conta, histórico, Shorts | Busca conferida de verdade; o resto só com respostas de exemplo e testes de funções puras. Falta uma conta de verdade |
| 8. Downloads, conversão e AutoDJ | Pronta no código | Conversões feitas com o FFmpeg de verdade; análise de batidas e mistura do AutoDJ testadas com áudio gerado; os pedidos ao yt-dlp conferidos, sem um download de verdade |
| 9. Plugins | Pronta no código | Gerenciador, marketplace, instalação e chamadas `media.*` e `youtube_music.*` testados em funções puras; o runtime portátil entra no pacote |
| 10. Instalador e atualização | Escrita (verificação, download, instalador silencioso, cópia portátil, associações, roteador de links, instância única) | Funções puras e testes com registro de mentira; o instalador `installer/keytune-rust.iss` não foi compilado (falta o Inno Setup) |
| Ajuda e diagnóstico | Pronta no código | Boas-vindas, histórico de mudanças, manual em janela, F1, Sobre, diagnóstico, logs com rotação e aviso de erro inesperado, com testes de funções puras |
| Preferências | Pronta no código | Janela com as 8 páginas do Python, componentes opcionais, teclado, saída de áudio e links |

## O que falta (conhecido)

- **KeyTube**: comentários e posts ainda abrem em janelas; no Python são níveis da
  própria aba. Falta também os mixes em "Suas playlists e mixes".
- **Menus**: desligar nos menus Arquivo, Reprodução, Exibir e Biblioteca os itens que
  não valem para a situação atual. A parte da bandeja e das ações de linha está feita.
- **Preferências**: "Avisos que falam", "Sons que tocam" e as categorias do SponsorBlock
  são caixas soltas; no Python é uma lista com caixas. A janela "Conectar ao YouTube" é
  uma lista de modos seguida de outras janelas, e no Python é uma janela só.
- **Equalizador**: é uma janela, e no Python é uma aba. A mistura do AutoDJ não aplica
  o equalizador.
- **Plugins**: os que rodam dentro do processo do player (janelas próprias do wxPython)
  só funcionam na versão em Python; o KeyTune os explica pelo nome. A busca do YouTube
  Music para plugins devolve menos detalhes que a do Python.
- **Áudio**: não há pré-carregamento da próxima faixa nem tempo limite de espera por
  ela; a automação de graves e médios do AutoDJ não foi portada (hoje vale 0).
- **Falhas de thread**: o aviso de erro em tarefa de fundo existe, mas uma tarefa que
  quebra deixa presas as marcas de "ocupado" (chat ao vivo, tempo assistido).
- **Pequenos**: aviso de legenda em imagem; expandir variáveis de ambiente em `.m3u`;
  gravar `youtube_music_radio_recent_video_ids` e omitir `window_size` na sessão quando o
  tamanho não é lembrado.

## Já visto funcionando (24/12/2026)

O programa foi aberto neste PC, com o MPV de verdade, uma pasta de dados isolada e o
NVDA 2026.3: boas-vindas, manual, histórico de mudanças, Sobre, menus (ordem, teclas e
itens desligados como no Python), tocar, pausar, buscar e volume, F1, temporizador,
equalizador, preferências, fila, marcadores, explorador, plugins, aba KeyTube sem conta
e rádios (busca e reprodução pela internet). Duas coisas saíram erradas e foram
corrigidas: o foco ficava no título da janela depois de fechar o histórico, o manual ou
as boas-vindas, e na barra de abas depois das boas-vindas. O teste de teclado do GitHub
(Windows) também passa, com o MPV de verdade.

## O que nunca foi visto funcionando

- Nenhuma conta de verdade do YouTube foi usada.
- Podcasts, AutoDJ, conversão, tags, letras, bandeja e o player rápido não foram
  percorridos com o NVDA; só os testes automáticos passaram por eles.
- O instalador não foi compilado, e a atualização de ponta a ponta (inclusive do Python
  para o Rust e a volta) não foi feita.
- As associações de arquivo e de link, e o que mexe no registro do Windows, só passaram
  por um registro de mentira.
- Uma leitura completa com o NVDA, tela por tela: a lista do que conferir está em
  `TESTES_NVDA.md`.

Um comando que ainda não existe diz isso quando é usado, em vez de não fazer nada.
