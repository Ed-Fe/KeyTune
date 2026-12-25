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
| 7. YouTube | Pronta no código: busca, link, reprodução, conta, comentários, respostas, posts e capítulos como níveis da aba, mixes, canal, transcrição, chat ao vivo, notificações, inscrições, SponsorBlock, playlists da conta, histórico, Shorts | Busca conferida de verdade; o resto só com respostas de exemplo e testes de funções puras. Falta uma conta de verdade |
| 8. Downloads, conversão e AutoDJ | Pronta no código | Conversões feitas com o FFmpeg de verdade; análise de batidas e mistura do AutoDJ testadas com áudio gerado; os pedidos ao yt-dlp conferidos, sem um download de verdade |
| 9. Plugins | Pronta no código | Gerenciador, marketplace, instalação e chamadas `media.*` e `youtube_music.*` testados em funções puras; o runtime portátil entra no pacote |
| 10. Instalador e atualização | Escrita (verificação, download, instalador silencioso, cópia portátil, associações, roteador de links, instância única) | Funções puras, testes com registro de mentira e atualização completa contra um servidor local. O `.iss`, a instalação, a atualização por cima, a desinstalação e o zip portátil são conferidos só no CI do GitHub (`rust.yml`); neste PC não há Inno Setup |
| Ajuda e diagnóstico | Pronta no código | Boas-vindas, histórico de mudanças, manual em janela, F1, Sobre, diagnóstico, logs com rotação e aviso de erro inesperado, com testes de funções puras |
| Preferências | Pronta no código | Janela com as 8 páginas do Python, componentes opcionais, teclado, saída de áudio e links |

## O que falta (conhecido)

Tudo o que a lista de funções pede já está escrito. O que sobra é paridade fina com o
Python e conferência com conta ou leitor de tela:

- **KeyTube**: o resumo falado do Python ao atualizar a biblioteca ("N playlists
  carregadas. M mixes personalizadas.") não foi portado; o seletor de capítulos do player
  (Ctrl+Alt+P) ainda é uma caixa, e só "Ver capítulos" do menu de um vídeo virou nível da
  aba; os capítulos escolhidos guardam só o último por vídeo (o Python guarda uma fila);
  vídeos do YouTube nunca passam por crossfade (o endereço precisa ser localizado antes).
- **Menus**: falta desligar os itens do YouTube Music enquanto uma operação está em
  andamento e esconder "KeyTube por aba" conforme a conta. "Parado." some da barra de
  status em 6 s, e no Python fica (`playback.rs:433`); o AutoDJ usa 6 s, e o Python 7 s.
  `source_of` trata `ftp://` e `file://` como fluxo, e o Python como local. A ordem das
  chaves do `session.json` difere (o conteúdo é o mesmo).
- **Rádios**: cada faixa tocada do YouTube Music ainda não entra nas rádios recentes; só
  o início da rádio grava a semente.
- **Preferências e listas**: o gerenciador de playlists inteligentes é uma lista de uma
  coluna (no Python são duas, com linha de situação); a janela da fila fecha e abre de
  novo a cada ação; algumas janelas de escolha do YouTube (votar na enquete, áudio,
  capítulos, chat ao vivo, pular trechos) ficam com OK e Cancelar sem terem sido
  conferidas contra o Python.
- **Áudio**: falta a pré-carga antecipada com a faixa toda em cache (o player em Rust não
  expõe o cache do demuxer); o tempo limite do crossfade não vale enquanto uma mistura do
  AutoDJ espera a hora marcada; a automação de graves e médios do AutoDJ não foi portada
  (hoje vale 0). O título da janela com uma tela à vista mostra só a mídia que toca.
- **Letras**: falta o plano B do YouTube Music (letra simples) e o cabeçalho "[LRCLIB,
  sincronizada: título - artista]" que o Python põe antes da letra.
- **Podcasts e outros pequenos**: o som de despedida personalizado espera a duração do
  som embutido; se gravar as tags quebrar, o player pausado não volta a tocar sozinho; a
  busca de trechos do SponsorBlock não tenta de novo; pequenas diferenças em podcasts
  (tipo MIME em minúsculas, limite de episódios novos, `dateCreated` do OPML, feed vazio
  aceito).
- **Plugins**: os que rodam dentro do processo do player (janelas próprias do wxPython)
  só funcionam na versão em Python; o KeyTune os explica pelo nome. A busca do YouTube
  Music para plugins devolve menos detalhes que a do Python.
- **Revisão a fundo ainda não feita** nas janelas da biblioteca (busca, histórico,
  retrospectiva do ano, playlists inteligentes), no editor de tags e na rádio rápida.
- **Instalador**: o `KeyTune.exe` não tem ícone nem versão em "Detalhes" (só o manifesto é
  embutido); `docs/update-testing.md` ainda descreve só o instalador do Python.

## Já visto funcionando (24/12/2026)

O programa foi aberto neste PC, com o MPV de verdade, uma pasta de dados isolada e o
NVDA 2026.3: boas-vindas, manual, histórico de mudanças, Sobre, menus (ordem, teclas e
itens desligados como no Python), tocar, pausar, buscar e volume, F1, temporizador,
preferências, fila, marcadores, explorador, plugins, aba KeyTube sem conta e rádios (busca
e reprodução pela internet). Duas coisas saíram erradas e foram corrigidas: o foco ficava
no título da janela depois de fechar o histórico, o manual ou as boas-vindas, e na barra de
abas depois das boas-vindas.

Depois de juntar a terceira rodada, foi aberto de novo: o equalizador como aba (Ctrl+Shift+E
abre, Tab passa por preset, descrição, novo, salvar cópia e efeito, e Esc fecha dizendo
"Fechou Equalizador."), as listas de caixas de Preferências (Avisos que falam e Sons que
tocam: Espaço marca e desmarca, "1 de 26"), o menu de contexto da lista (Shift+F10), a janela
"Conectar ao YouTube" (uma janela só, "Conexão com o YouTube Music cancelada." ao sair) e os
podcasts (busca "tecnologia": 48 itens, entrar no podcast: 195 episódios, Backspace volta).
O teste de teclado do GitHub (Windows) também passa, com o MPV de verdade.

## O que nunca foi visto funcionando

- Nenhuma conta de verdade do YouTube foi usada: escrever, responder, avaliar, editar,
  apagar, votar, ordem "mais recentes", mixes e posts só passaram por testes de funções
  puras.
- AutoDJ, conversão, tags, letras, bandeja e o player rápido não foram percorridos com o
  NVDA; só os testes automáticos passaram por eles.
- O instalador compilado, a instalação, a atualização por cima de um programa aberto e a
  desinstalação só rodam no CI do GitHub. A atualização de um KeyTune Python instalado para
  o Rust, pelo próprio app, segue como teste manual.
- As associações de arquivo e de link, e o que mexe no registro do Windows, só passaram
  por um registro de mentira, fora o que o CI instala.
- Uma leitura completa com o NVDA, tela por tela: a lista do que conferir está em
  `TESTES_NVDA.md`.

Um comando que ainda não existe diz isso quando é usado, em vez de não fazer nada.
