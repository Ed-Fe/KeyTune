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
| 7. YouTube | Pronta no código: busca, link, reprodução, conta, comentários, respostas, posts e capítulos como níveis da aba, mixes, canal, transcrição, chat ao vivo, notificações, inscrições, SponsorBlock, playlists da conta, histórico, Shorts | Busca e conta conferidas de verdade (25/12/2026, veja abaixo); o resto só com respostas de exemplo e testes de funções puras |
| 8. Downloads, conversão e AutoDJ | Pronta no código | Conversões feitas com o FFmpeg de verdade; análise de batidas e mistura do AutoDJ testadas com áudio gerado; os pedidos ao yt-dlp conferidos, sem um download de verdade |
| 9. Plugins | Pronta no código | Gerenciador, marketplace, instalação e chamadas `media.*` e `youtube_music.*` testados em funções puras; o runtime portátil entra no pacote |
| 10. Instalador e atualização | Escrita (verificação, download, instalador silencioso, cópia portátil, associações, roteador de links, instância única) | Funções puras, testes com registro de mentira e atualização completa contra um servidor local. O `.iss`, a instalação, a atualização por cima, a desinstalação e o zip portátil são conferidos só no CI do GitHub (`rust.yml`); neste PC não há Inno Setup |
| Ajuda e diagnóstico | Pronta no código | Boas-vindas, histórico de mudanças, manual em janela, F1, Sobre, diagnóstico, logs com rotação e aviso de erro inesperado, com testes de funções puras |
| Preferências | Pronta no código | Janela com as 8 páginas do Python, componentes opcionais, teclado, saída de áudio e links |

## O que falta (conhecido)

Tudo o que a lista de funções pede já está escrito. A quarta rodada (25/12/2026) fechou a
maior parte da paridade fina com o Python: resumo falado da biblioteca do YouTube Music
(depois de F5 e ao carregar mais), capítulos escolhidos em fila por vídeo e Ctrl+Alt+P com a
regra dos 10 segundos, portão da integração do YouTube Music em todo caminho que abre a aba,
itens de menu desligados durante uma operação, botões Sim/Não/OK/Cancelar em português em
toda pergunta, janela da fila que fica aberta e se atualiza, gerenciador de playlists
inteligentes em duas colunas, buscas e histórico como no Python, editor de tags, rádio
rápida de até três buscas, rádios recentes por faixa tocada, plano B da letra pelo YouTube
Music, tentativas do SponsorBlock, pequenas diferenças de podcasts, busca do YouTube Music
para plugins com todos os campos, pré-carga antecipada, tempo limite da passagem do AutoDJ e
crossfade para vídeos do YouTube. O que sobra:

- **Plugins**: os que rodam dentro do processo do player (janelas próprias do wxPython)
  só funcionam na versão em Python; o KeyTune os explica pelo nome. Não dá para portar.
- **KeyTube**: a passagem para um vídeo do YouTube só acontece se o endereço dele já foi
  localizado em segundo plano (nos últimos 2 minutos da faixa); o Python começa a passagem e
  espera até 15 s pelo endereço. "Carregar a lista inteira" existe só nas listas da aba
  que usam `Browse::Levels`, não em "Suas playlists e mixes". Os rótulos das linhas de vídeo
  ("título — canal — duração") são do Rust e diferem do `choice_label` do Python. Escolher
  dois capítulos do mesmo vídeo deixa um começo a mais na fila, que vale para a próxima vez
  que o vídeo tocar: o `append_items` do Python também ignora um endereço já na playlist.
  Contar mixes é pelo prefixo `RD` do id (o Python conta pelo selo "mix personalizada").
- **Menus e mensagens**: faltam as mensagens "Aguarde o término da operação do YouTube Music
  antes de ..." quando se usa a tecla (hoje só o item do menu fica desligado, e as teclas
  seguem o contexto). Mensagens de status dinâmicas (progresso do AutoDJ, "Estação: título",
  "Tentando outro perfil") não têm o tempo de permanência do Python. "Parado." muda a fala
  na hora, e o Python espera o fade curto (décimos de segundo). `is_remote` no Rust inclui
  `rtmp://`, e a lista do Python não.
- **Player rápido, tags e letras**: o relatório de falha do MPV do player rápido não foi
  portado (só a fala e o texto); Home/End com duração desconhecida e T/V/S com Shift no
  player rápido; a letra não recarrega quando as tags da faixa que toca mudam; o rótulo do
  tempo da janela principal não tem o nome "Tempo da mídia"; o foco inicial do editor de tags
  com um arquivo só não foi comparado com o Python.
- **Biblioteca**: o submenu de playlists inteligentes lista até 300 regras (o resto fica só
  no gerenciador); `dialogs::read_text` em `account/dialog.rs` e `yt_live_tab.rs` não põe os
  dois-pontos depois do rótulo; "Resumo da regra" não tem nome acessível próprio.
- **AutoDJ**: a folga da liberação do "pular silêncio" para um vídeo do YouTube que entra
  ainda é a de 1,2 s (o Python usa 3 s); o Python pula faixas descuradas do YouTube Music na
  pré-carga e o Rust não.
- **Plugins, busca do YouTube Music**: faltam `resume_seconds` e a data de publicação nos
  resultados do escopo do YouTube (o yt-dlp plano também não os devolve no Python) e o
  cartão de "melhor resultado" do ytmusicapi.
- **Revisão a fundo**: as janelas da biblioteca, o editor de tags, a janela da fila, a
  rádio rápida e o player rápido foram comparados com o código do Python em 25/12/2026, mas
  só o que está em "Já visto funcionando" foi percorrido com o NVDA.
- **Instalador**: o `KeyTune.exe` tem ícone e versão em "Detalhes" (3.0.0), mas o ícone é
  provisório: a nota musical do app do Android, gerada por `tools/make_icon.py`; trocar o
  desenho é mudar esse script e rodá-lo de novo. O `installer/keytune.iss` (Python) tem as
  linhas `OpenWithProgids` com `ValueType: none`, que só criam a chave e não o valor, então
  o KeyTune não entra em "Abrir com"; o do Rust foi corrigido e o do Python não foi mexido.
- **Aba KeyTube e integração**: como no Python, a aba só abre com "Recursos adicionais" ligado
  em Preferências (padrão desligado); sem isso o item do menu fica indisponível e os outros
  caminhos (notificações, chat ao vivo, ir para o canal) dizem por que não abrem.
- **Quinta rodada (25/12/2026, o que ficou para depois)**: trocar de faixa do YouTube mantém
  a antiga tocando até o endereço da nova ser localizado (e "Não foi possível trocar de faixa;
  a reprodução continua em {nome}."); guardar e restaurar a posição ao trocar de dispositivo
  de áudio; a proteção do Python contra passagem entre faixas curtas (menos de duas vezes a
  duração da passagem); a rampa do volume do anunciador ao começar a passagem; os títulos
  resolvidos nos avisos de faixa; a rádio da internet como transmissão ao vivo (reconexão,
  "Ao vivo: ...", tempo de escuta); "Nova volta da playlist." na passagem e no aleatório;
  End com duração desconhecida; a marca A-B anunciada por capítulo; S no YouTube ao vivo; a
  fala da troca de aba pelo mouse; a mensagem de Delete na faixa que toca; Alt+Subir e
  Alt+Descer com a semântica exata do Python; a digitação para achar item; na aba KeyTube,
  "Abrindo {título}." a mais, Shift+Enter em comentário e post, Backspace que não limpa a
  busca, a seta para a direita em linhas de ação, o conteúdo do Shift+F10 e F5 fora de
  podcasts; "Adicionar músicas à sessão" não lembra a pasta nem registra na biblioteca.
- **AutoDJ, de propósito diferente do Python**: ao iniciar uma sessão com a música da
  playlist já tocando, o Rust continua a música de onde ela está (o Python a reinicia do
  começo, com `allow_crossfade=False`). Se a música não puder ser continuada (vídeo, mídia
  ainda abrindo, passagem em curso), ela recomeça como no Python. Fora isso a análise e o
  plano do Rust foram comparados com os do Python em faixas geradas (batidas, andamento,
  entrada e saída iguais, dentro de poucas dezenas de milissegundos): com o AutoDJ ligado
  em Preferências, qualquer playlist (não só a sessão) passa a faixa seguinte pelo ponto de
  entrada dela, e fechar a aba da sessão não desliga o AutoDJ, nos dois programas.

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

Em 25/12/2026 o programa foi aberto com uma conta de verdade do YouTube (cookies copiados
para uma pasta isolada; nada da pasta de dados da pessoa foi mexido por isso). Funcionaram:
a lista do YouTube (8 itens), Canais inscritos (50), um canal (as 8 linhas e a lista de
vídeos), Vídeos curtidos, Histórico, Vídeos das
inscrições e Notificações (50 itens cada), "Para você no YouTube Music" (11), "Suas playlists
e mixes" (as mixes aparecem), Ver detalhes, a mensagem de vídeo sem capítulos e sem legenda,
os comentários como nível da aba (50 itens, respostas com a Seta para a direita, Backspace
volta na mesma linha, Enter abre o comentário em leitura, ordem "mais recentes"), escrever,
editar e apagar um comentário (com a pergunta antes de apagar), Salvar e Tirar de Assistir
mais tarde, e criar uma playlist privada, pôr uma faixa nela, tirar e excluir. Tudo o que
foi publicado foi desfeito no mesmo teste. Dois erros saíram e foram corrigidos: tirar o
último vídeo de uma lista deixava o leitor mudo (agora fala "Assistir mais tarde: nenhum
item.") e os scripts do YouTube.js que o KeyTune em Python instalou em `resources` são
velhos demais (sem `playback/account_stream.mjs`): o Rust os ignora e usa os que vêm ao
lado do programa, então só uma versão de desenvolvimento, sem a pasta `youtubejs` ao lado,
fica sem a conta.

Em 25/12/2026, depois de juntar a quarta rodada, o programa foi aberto de novo com uma pasta
de dados isolada, volume do KeyTune em zero e o NVDA: o item "KeyTube por aba (ative em
Preferências)" aparece indisponível e "Notificações do YouTube" explica que a integração está
desativada; a janela da fila abre com a lista em foco, "Limpar tudo" pergunta com Sim e Não em
português (Não é o padrão) e a janela continua aberta e vazia depois; Ctrl+G fala o resumo da
biblioteca e a busca lista os resultados com colunas; o histórico abre na lista; Biblioteca >
Playlists inteligentes mostra o submenu, o gerenciador (Nome e Regra) cria uma regra e fala
"Playlist inteligente ... criada."; o editor de tags abre no título, avisa que o número da
faixa precisa ser um número e devolve o foco ao campo.

## O que nunca foi visto funcionando

- Com a conta do YouTube, não foram feitos de propósito (mexem no que outras pessoas veem
  ou na conta): responder, curtir e descurtir (comentário, vídeo), votar em enquete,
  inscrever e cancelar a inscrição, enviar trecho ao SponsorBlock, escrever no chat ao vivo
  e tocar um vídeo (entra no histórico). Também faltam Recomendados, Shorts, as Curtidas e o
  Histórico do YouTube Music, e tocar uma mix.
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
