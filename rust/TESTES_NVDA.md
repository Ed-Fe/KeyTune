# O que testar com o NVDA

Os testes automáticos conferem o som, os dados, a fala pedida ao leitor de tela
e o nome de cada controle. Só uma pessoa com o NVDA confere se a leitura é boa.

## Abertura

1. A janela responde às teclas logo depois de aparecer?
2. O foco começa na "Área do player"?
3. Com a restauração ligada, a sessão anterior volta na mesma faixa e no mesmo ponto?

## Player

1. Espaço pausa e retoma, e o NVDA fala uma vez só.
2. Setas para os lados voltam e avançam; para cima e para baixo mudam o volume sem fala.
3. Ctrl+Page Down e Ctrl+Page Up trocam de faixa e falam o nome e a posição.
4. T fala o tempo, V fala o volume e S fala o status.
5. E liga o aleatório e R muda a repetição.
6. A passagem entre as faixas é suave, sem estalo e sem buraco.

## Lista

1. Tab vai do player para a lista e volta. O NVDA lê o item em foco?
2. As setas andam sem atraso numa playlist grande, com milhares de itens?
3. Digitar letras pula para o item certo.
4. Delete remove, e o NVDA lê o item que ficou no lugar?
5. Shift+F10 e a tecla de aplicações abrem as ações.

## Janelas

1. Ctrl+F, Ctrl+Shift+D, Ctrl+Shift+E, Ctrl+Shift+Q e F1 abrem com o foco no lugar certo.
2. Em cada uma, Tab passa por tudo, cada campo tem nome e Esc fecha.
3. Ao fechar, o foco volta para onde estava.

## Menus

1. Alt abre os menus. Cada item é lido com o atalho dele?
2. As opções de ligar e desligar são lidas como marcadas ou não marcadas?

## Biblioteca e marcadores

1. Ctrl+D favorita e Ctrl+0 a Ctrl+5 avaliam; a lista passa a dizer "favorito" e as estrelas.
2. Ctrl+G busca: Enter leva o foco aos resultados e o primeiro é lido.
3. Ctrl+Shift+H abre o histórico; mudar "Ver" troca a lista sem tirar o foco.
4. Ctrl+M cria um marcador e Ctrl+Alt+M abre a lista deles.
5. Um áudio com mais de cinco minutos volta de onde parou.

## Rádios, podcasts e YouTube

1. Ctrl+Shift+N, Ctrl+Shift+P e Ctrl+Shift+Y abrem cada aba com o foco no lugar certo.
2. Enter ou seta para a direita entra na pasta; Backspace volta para o mesmo item.
3. Descer além do último item carrega mais e o leitor lê o primeiro item novo.
4. Ctrl+D favorita a rádio ou assina o podcast; Shift+F10 abre as ações.
5. No KeyTube, uma busca mostra vídeos e Enter toca.
6. Ctrl+Shift+B baixa os itens selecionados.

## Conta do YouTube

1. No KeyTube, Enter em "Conectar conta do YouTube..." abre a escolha do modo.
2. "Entrar pelo navegador do KeyTune" abre o navegador. Depois de entrar na conta e
   fechar a janela, o KeyTune volta para a frente e fala o nome da conta?
3. Fechar o navegador sem entrar fala que a conexão foi cancelada.
4. "Playlists do YouTube Music", "Curtidas" e "Histórico do YouTube Music" abrem, e
   uma playlist com mais de cem faixas carrega o resto ao chegar no fim.
5. Gostei, Não gostei e Ctrl+Shift+A funcionam com uma faixa tocando.
6. Shift+F10 na lista tem "Desconectar conta do YouTube".

## Converter, baixar e editar tags

1. Ctrl+Shift+K na lista converte a seleção; no player, o que toca. A primeira
   conversão oferece instalar o FFmpeg.
2. Ctrl+Shift+B mostra as opções, e a qualidade do vídeo só fica ligada para vídeo.
3. Ctrl+I abre o editor de tags. Com um arquivo tocando, a música volta do mesmo
   ponto depois de salvar, e a lista mostra o nome novo.
4. Com vários arquivos, um campo diferente entre eles diz "valores diferentes".
5. Biblioteca > Playlists inteligentes: criar uma regra, abrir, editar e remover.

## Explorador de pastas

1. Ctrl+E abre o explorador e o NVDA lê a primeira pasta. De novo, com o foco nele, fecha.
2. Enter entra na pasta. O NVDA lê "[..] Pasta acima" ao entrar e, ao voltar com
   Backspace, a pasta de onde se saiu?
3. Enter num arquivo toca na aba "Fora da playlist", sem tirar o foco da lista.
4. Shift+Enter adiciona sem tocar, Ctrl+Shift+F põe na fila e Shift+F10 mostra as ações.
5. Ctrl+C no explorador e Ctrl+V numa pasta do Windows copiam o arquivo de verdade.

## Letra, equalizador e cópia

1. Ctrl+Alt+L abre a letra. Com "Ler a linha atual" marcada, cada verso é falado na hora certa?
2. Ctrl+Shift+E, Novo: cada banda é lida com o nome e o valor em decibéis, e as setas mudam?
3. Ctrl+Alt+S salva uma cópia com o tom e os efeitos, e fala o nome do arquivo.

## Sons, locutor e outra saída

1. Os sons de aviso tocam: abrir uma aba, bater no fim da lista, pôr na fila.
   Preferências > Sons de aviso desliga um por um e troca o arquivo de cada um.
2. Preferências > Reprodução > Locutor: "Ouvir um exemplo agora" fala. Com o modo
   ligado, a música abaixa, a voz diz a faixa e a música volta.
3. Monitoração: com um fone em outro dispositivo, o som sai nos dois. As setas mudam só o fone.

## Bandeja, controles do Windows e player rápido

1. Arquivo > Ocultar na bandeja: a janela some e o ícone aparece. Enter no ícone traz de
   volta, com o foco onde estava. A tecla de aplicações abre o menu.
2. Com "Ao minimizar, ocultar na bandeja", Windows+D só minimiza, e de novo traz de volta.
3. As teclas de mídia e o botão do fone pausam e trocam de faixa, com outro programa na frente.
4. Abrir um áudio pelo Windows, com o KeyTune fechado, mostra o player rápido.
   Ctrl+Enter passa para a janela completa sem cortar o som.

## Preferências e teclado

1. Ctrl+vírgula: cada opção é lida com o nome, o grupo e o estado.
2. Personalizar teclado: trocar um atalho funciona na hora e aparece no menu.
3. Os atalhos globais funcionam com outro programa na frente.
4. Abrir o KeyTune de novo traz a janela que já estava aberta.

## Conferido de verdade neste PC (24/12/2026)
Percorrido com o NVDA 2026.3 e o MPV de verdade, em pasta de dados isolada: boas-vindas, manual, histórico de mudanças, menus (ordem e teclas iguais às do Python), Sobre, tocar, pausar, buscar e volume, F1, temporizador, equalizador, preferências, fila (subir, remover), marcadores, explorador, gerenciador de plugins, aba KeyTube sem conta e busca e reprodução de rádio pela internet. Ao fechar o histórico, o manual ou as boas-vindas o foco voltava ao título da janela ou à barra de abas; isso foi corrigido e conferido de novo.
O que ainda falta a uma pessoa conferir está nas listas abaixo, por área.

### AutoDJ
1. Ligar o AutoDJ em Reprodução > AutoDJ > Ativar AutoDJ, com e sem FFmpeg instalado: ouvir a pergunta de instalação e o aviso 'AutoDJ ativado.'.
2. Reproduzir playlist com AutoDJ: ouvir 'Sessão AutoDJ iniciada...', conferir que abre uma aba nova e a música atual toca na hora.
3. Na aba da sessão, apertar Tab na lista: o foco vai para o campo de informações, depois Trocar próxima faixa, Recalcular, Pausar preparação e Encerrar sessão, depois o player, depois a lista. Conferir Shift+Tab no sentido contrário.
4. Conferir que cada controle do painel é anunciado com o nome certo e que o grupo 'Sessão AutoDJ' é falado ao entrar.
5. Andar pela lista com as setas: cada item fala 'nome — estado' sem repetir quando o estado muda sozinho e sem o foco sair do lugar.
6. Ler o campo de informações com as setas: resumo da sessão e próxima transição (BPM, ajuste de andamento, motivo da transição comum).
7. Deixar uma faixa chegar perto do fim com AutoDJ ligado: a próxima entra misturada nas batidas, sem corte e sem o foco mudar.
8. Apertar o atalho de próxima faixa com uma transição preparada: a mistura começa na batida seguinte; sem transição preparada, é o pulo normal.
9. Pausar e retomar a preparação, trocar a próxima faixa, recalcular e adicionar músicas: ouvir cada confirmação uma só vez.
10. Encerrar a sessão: ouvir 'Sessão AutoDJ encerrada. A sequência preparada foi preservada como playlist.' e conferir que o item de menu Encerrar sessão AutoDJ fica desativado nas outras abas.
11. Abrir AutoDJ desta playlist (menu e Shift+F10): ouvir os cinco campos, trocar o perfil e salvar; conferir o anúncio 'AutoDJ desta playlist: ligado, perfil ...' e a frase ao trocar de aba.
12. Com o efeito de DJ ligado, ouvir o som curto no início da mistura, no volume e no dispositivo de saída escolhidos.
13. Colar uma música (Ctrl+V) na aba da sessão: ela entra como candidata sem trocar a faixa que toca.
14. Fechar o programa no meio de uma análise e abrir de novo: sem travar, e a sessão volta restaurada.

### Plugins e marketplace
1. Abrir Plugins > Gerenciar plugins...: o NVDA lê o título 'Gerenciador de plugins' e o foco cai na lista 'Lista de plugins instalados'. Conferir que as colunas Plugin, Versão, Estado e Isolamento são lidas por item.
2. Percorrer com Tab: lista, Abrir plugin, Ativar ou desativar, Ver permissões, Instalar pacote..., Remover, Abrir marketplace, Fechar. Alt+L, Alt+G, Alt+A, Alt+P, Alt+I, Alt+R, Alt+M e Alt+F devem acionar cada um. Esc fecha.
3. Selecionar plugins diferentes e ver se os botões ficam ligados ou desligados como no Python: Abrir plugin só para portátil que pode abrir; Ativar ou desativar só para plugin em Python.
4. Ver permissões: o campo 'Permissões solicitadas e aviso de segurança' é lido linha a linha com as setas e o foco não vai para outro lugar ao fechar.
5. Instalar pacote... com um .ktplugin em Python: a janela 'Confirmar instalação do plugin' mostra os detalhes; 'Instalar e ativar' instala e liga; o NVDA diz 'O plugin foi ativado.' e a lista mantém o foco no plugin novo.
6. Com o Python não instalado (ou KEYTUNE_PYTHON errado), ativar um plugin em Python: a mensagem explica que falta o Python e o plugin continua ativado no registro. Ao abrir o programa o NVDA fala o aviso uma única vez.
7. Ativar um plugin com isolamento in_process (exemplo now-playing): a mensagem diz que só funciona na versão em Python, e o Estado fica 'Só na versão em Python'.
8. Desativar e remover um plugin: a pergunta 'Remover o plugin ...' vem com Não como padrão; o foco volta à lista sem pular para o primeiro item quando possível.
9. Abrir marketplace: o NVDA diz 'Aguarde um momento.' e, quando carrega, o foco cai no campo 'Buscar plugins no marketplace'. Digitar filtra a lista; os detalhes são lidos no campo 'Detalhes do plugin selecionado'; sem resultado aparece 'Nenhum plugin corresponde à busca.'.
10. Cancelar a instalação vinda do marketplace reabre o catálogo com o mesmo plugin selecionado.
11. Plugin portátil (ex.: examples/plugins/portable-source, com o runtime construído): Enter na lista abre a tela; se o plugin pede leitura da reprodução, aparece a pergunta de permissão com Não como padrão.
12. Na tela do plugin portátil: títulos e textos são lidos como 'Título da seção' e 'Texto do plugin'; campos, escolhas, listas e caixas têm nome; apertar um botão mostra 'Atualizando plugin…' e, depois, o foco vai para o texto que mudou, ou para o controle apertado, ou para o primeiro ligado. Tab passa pelos controles antes do botão Fechar.
13. Com um plugin em Python ativo que registra ações: o submenu Plugins > Ações de plugins mostra as ações (e os submenus por grupo) e Enter numa ação executa o plugin. Trocar atalhos em Personalizar teclado não pode fazer o submenu sumir.
14. Fechar o programa com plugins ativos: a janela fecha em no máximo uns 3 segundos e nenhum processo de plugin fica rodando no Gerenciador de Tarefas.

### KeyTube: detalhes, comentários, posts, informações do canal, transcrição, capítulos e faixa de áudio
1. Toque um vídeo do YouTube e aperte Ctrl+Shift+I: o NVDA deve falar Carregando os detalhes. e depois abrir a caixa com título Detalhes de ..., com o campo Detalhes: lido com as setas (título, canal, duração, visualizações, descrição). Tab deve passar por Sobre o canal, Posts e Fechar; Esc fecha e o foco volta para onde estava, nunca para o vídeo.
2. Aperte Ctrl+Shift+M com um vídeo tocando: deve falar Abrindo Comentários de ... e abrir a janela com o foco na lista; o rótulo da lista deve ser lido com o título e a quantidade de itens. Confira que a primeira linha é Escrever um comentário... só quando a conta está conectada.
3. Na lista de comentários, desça com a seta: cada linha lê autor, texto, curtidas e respostas. No último item, aperte Seta para baixo: deve falar Carregando mais itens. e depois Mais N itens. Total: M., com o foco no primeiro item novo. No fim de tudo, deve falar Fim da lista: não há mais itens.
4. Enter num comentário abre a caixa Comentário de {autor} com o texto inteiro; Esc fecha. Seta para a direita num comentário com respostas fala Abrindo Respostas a {autor}.; Backspace volta à lista anterior com o foco no mesmo comentário; Backspace na primeira lista fala Não há lista anterior para voltar.
5. Shift+F10 (ou a tecla Menu) num comentário abre o menu Ações com Ler o comentário inteiro, Ver respostas, Responder, Curtir, Não gostei, e só para o seu comentário Editar e Apagar; confira que o NVDA lê cada entrada e que Esc fecha o menu sem perder o foco.
6. Com a conta conectada: Responder... abre um campo de várias linhas; deixar vazio fala Nada foi escrito: o comentário não foi enviado.; enviar fala Resposta publicada. Escrever um comentário... fala Comentário publicado. e atualiza a lista. Curtir fala Comentário curtido. com o som de curtir.
7. Editar o meu comentário... abre o campo já com o texto; sem mudar nada não envia; mudando fala Comentário editado. Apagar o meu comentário... pergunta com Não selecionado por padrão e, ao confirmar, fala Comentário apagado. e o foco fica no item vizinho.
8. Ordenar pelos mais recentes (no menu Ações) deve trocar a lista e falar o novo título com mais recentes primeiro; Carregar a lista inteira deve falar Carregando a lista inteira. e depois o total.
9. No menu Ações de um vídeo da aba KeyTube confira Ver comentários, Ver detalhes, Ver capítulos e Ver transcrição; Ver capítulos abre a lista com nome e tempo, Enter num capítulo leva o vídeo àquele ponto (ou toca o vídeo a partir dele). Ctrl+Alt+P com um vídeo do YouTube tocando faz o mesmo.
10. Ver transcrição (ou o comando Reprodução > YouTube > Ver transcrição da mídia atual) deve falar Carregando a transcrição. e abrir a caixa Transcrição com uma fala por linha, cada uma com o tempo.
11. Nos detalhes, ative Sobre o canal: deve falar Carregando os dados do canal. e abrir Sobre {canal} com o campo Sobre o canal:. Ative Posts: abre Posts de {canal}; Enter num post abre Post de {autor} com os botões Ver comentários, Tocar o vídeo do post e Votar na enquete..., conforme o post.
12. Numa enquete, Votar na enquete... mostra a lista de opções com o rótulo Enquete de {autor}. Votar em: e, ao escolher, fala Voto registrado: {opção}.
13. Escolha de faixa de áudio (Reprodução > Faixa de áudio) num vídeo dublado: deve falar Procurando as faixas de áudio desta mídia. e mostrar a lista; ao escolher uma, o áudio recomeça no mesmo ponto e fala Áudio em {nome}. Num vídeo com uma faixa só, deve falar Esta mídia tem só uma faixa de áudio.
14. Sem conta conectada, tente curtir, responder ou votar: deve falar Conecte a conta do YouTube para fazer isto. sem abrir nada por cima da janela. Com a rede fora do ar, os erros devem aparecer numa caixa KeyTube com o texto Detalhes: ... e o som de falha, sem travar o programa.

### KeyTube: chat ao vivo, notificações, inscrições e transmissões ao vivo
1. Com a conta conectada e o YouTube.js ativado, abra o KeyTube (Ctrl+Shift+Y) e confirme que o início traz 'Vídeos das inscrições', 'Canais inscritos' e 'Notificações', cada uma lida como uma linha da lista
2. Abra 'Notificações' com Enter: o NVDA deve falar 'Abrindo Notificações.' e depois o resumo '{título}: N itens.'; as linhas lidas devem trazer o texto, quando chegou e 'não lida' nas novas; o foco fica na lista
3. Numa notificação não lida com vídeo, Enter deve tocar o vídeo sem falar nada sobre marcar como lida; ao reabrir a lista (F5) ela já não diz 'não lida'
4. No menu Ações (Shift+F10) de uma notificação: 'Marcar como lida' deve tocar o som de sucesso e falar 'Notificação marcada como lida.'; 'Ocultar esta notificação' deve falar 'Notificação ocultada.' e tirar a linha mantendo o foco na linha vizinha
5. Em 'Canais inscritos', Shift+F10 num canal: 'Inscrição e notificações do canal...' deve abrir a escolha com o nível do sino já selecionado; escolher outro nível fala '{canal}: {nível}.'; 'Sobre o canal' abre uma caixa de leitura com o texto selecionável
6. Abra o chat de uma transmissão no ar pelo menu Ações ('Ver o chat ao vivo') e por Reprodução > YouTube > Ver chat ao vivo da mídia atual: o foco deve cair na linha 'Enviar uma mensagem...', Seta para cima lê a mensagem mais recente, e as novas mensagens devem ser faladas (no máximo três por vez) sem tirar o foco nem reler a linha em que você está
7. No chat, Enter numa mensagem abre 'Mensagem de {autor}' em caixa de leitura; Enter na linha de escrever pede o texto e depois fala 'Mensagem enviada.' com o som de envio; texto vazio fala 'Nada foi escrito: a mensagem não foi enviada.'
8. No chat, 'Parar de falar as mensagens do chat' no menu Ações deve calar as mensagens mas a lista continua crescendo; Backspace sai do chat e as mensagens param de ser buscadas e faladas
9. Uma mensagem que cita o seu nome e uma mensagem paga devem tocar sons diferentes da mensagem comum, e o fim da transmissão deve tocar o som de chat encerrado e falar 'O chat ao vivo terminou.'
10. Em Preferências, ajuste o intervalo das notificações para 5 minutos e deixe o KeyTune em primeiro plano: a primeira consulta só anota; ao chegar notificação nova, deve tocar o som e falar 'Nova notificação do YouTube: ...' uma única vez
11. Com o KeyTune minimizado ou atrás de outra janela e a opção da notificação do Windows ligada, o aviso deve aparecer na central de notificações do Windows e ser lido pelo NVDA de lá, sem som do sistema e sem o KeyTune falar de novo; ativar a notificação deve trazer a janela e abrir a lista de notificações
12. Toque uma transmissão ao vivo: a tecla T deve falar 'Transmissão ao vivo. Você está assistindo há {tempo}.'; desligue a rede por alguns segundos e confirme 'A conexão com a transmissão ao vivo foi perdida. Reconectando.' e depois 'Conexão com a transmissão ao vivo restabelecida.'; com a rede fora por mais de 17 segundos, 'Não foi possível reconectar à transmissão ao vivo.'
13. Tente tocar uma transmissão agendada que ainda não começou: deve falar 'Não foi possível reproduzir a mídia: Esta transmissão ao vivo ainda não começou.'

### KeyTube (YouTube e YouTube Music): SponsorBlock, playlists da conta, histórico, busca e descoberta
1. Com um vídeo do YouTube que tenha trecho de patrocínio, tocar e conferir se o KeyTune pula sozinho e fala 'Trecho pulado: ...'; depois usar sponsorblock_undo e confirmar que volta ao início do trecho.
2. Trocar o modo de uma categoria para silenciar e confirmar que o som some só durante o trecho e volta no fim, inclusive ao trocar de faixa ou parar no meio do trecho.
3. Marcar o início, enviar o trecho e confirmar que a lista de categorias abre com o foco no primeiro item e que o resultado é falado; depois votar a favor e contra e ouvir a resposta.
4. Na aba KeyTube, com a conta conectada, conferir a ordem e a leitura da lista inicial: Recomendados do YouTube, Assistir mais tarde, Vídeos curtidos do YouTube, Histórico do YouTube, Shorts, Playlists do YouTube Music, Curtidas, Histórico do YouTube Music, Para você no YouTube Music, Em alta, Moods e gêneros.
5. Sem conta conectada, conferir que a lista tem 'Conectar conta do YouTube...', Para você no YouTube Music, Em alta e Moods e gêneros, e que Enter em cada um abre e anuncia.
6. Abrir Em alta, escolher Global e um país, e ouvir os títulos 'Em alta — Global' e 'Em alta em {país}'; abrir Moods e gêneros e uma categoria e ouvir 'Moods e gêneros — {categoria}'.
7. Buscar no YouTube com o tipo Canais e depois Playlists; abrir um canal e ouvir Vídeos, Shorts, Ao vivo e Playlists; Backspace volta e o foco fica no item de onde saiu.
8. No menu Ações de um canal ou de um vídeo conferir 'Ir para o canal {nome}' e 'Buscar neste canal...': a janela abre com o campo nomeado, texto vazio fala 'Digite algo para buscar no canal.' e a busca anuncia 'Pesquisando ...'.
9. Criar nova playlist pelo menu Ações: conferir que o nome do campo e a caixa de privacidade (Privada, Não listada, Pública) são lidos, que Enter confirma, que nome vazio pede de novo e que o resultado é falado; a lista de playlists atualiza sem perder o item focado.
10. Excluir playlist do YouTube Music...: conferir que a confirmação abre com 'Não' como padrão e que, ao confirmar, a lista é relida e o foco não vai parar no vídeo.
11. Dentro de uma playlist da conta, selecionar faixas e usar 'Remover da playlist do YouTube Music'; em Assistir mais tarde conferir 'Tirar de Assistir mais tarde' e, num vídeo comum, 'Salvar em Assistir mais tarde'.
12. Tocar um vídeo por mais de 30 segundos com a conta conectada e conferir na página de histórico do YouTube se ele aparece, e se o tempo assistido é atualizado ao pausar ou trocar de faixa.
13. Com uma lista longa (Recomendados, Histórico) apertar Seta para baixo no último item e conferir que 'Carregando mais itens.' e 'Mais N itens. Total: M.' são falados uma vez só.

### Ajuda e diagnóstico
1. Apague a configuração (ou ponha welcome_screen_completed como false) e abra o KeyTune: o som de boas-vindas toca inteiro, depois a tela aparece e o NVDA fala o título, a página e o texto da primeira página sem falar por cima do som.
2. Na tela de boas-vindas, aperte Alt+V (Voltar), Alt+A (Avançar) e Alt+L (Pular tutorial): o indicador 'Página X de Y' é falado, o foco vai para o texto da página nova e o botão da última página vira Concluir. Na última página, confira os botões de ajuda rápida de atalhos e de manual.
3. Reabra o KeyTune: a tela de boas-vindas não deve aparecer de novo e o som de abertura deve voltar. Depois use Ajuda > Tela de boas-vindas e confira que abre de novo.
4. Ajuda > Manual do usuário: a janela abre com o foco na árvore; confira os rótulos Buscar no manual, Conteúdo e Texto, a busca com Enter (anúncio da quantidade e foco na árvore), a busca vazia, Enter sobre um link interno e sobre um link externo, 'Não há link nesta linha.', o botão Abrir no navegador e Fechar.
5. Com o manual aberto, use Alt+F6 para ir à janela principal e voltar, e confira que o foco volta à janela principal ao fechar o manual. Pedir o manual de novo deve trazer a janela que já está aberta, sem criar outra.
6. Ajuda > Histórico de mudanças: a árvore de versões é lida, o texto do tópico muda ao andar pelas setas, Enter na árvore leva o foco ao texto e Esc ou Fechar fecham.
7. F1 (Ajuda rápida de atalhos): o texto é lido sem quebras estranhas e inclui os atalhos personalizados, se houver; Esc e Fechar fecham.
8. Ajuda > Sobre: confira a leitura do título, da descrição e da licença, os botões Ver código-fonte no GitHub e Ver créditos completos (mensagem na barra de status ao abrir) e Fechar.
9. Ajuda > Executar diagnóstico: o NVDA fala 'Executando o diagnóstico...', depois o resumo; o relatório abre com os botões Copiar relatório (cole em um editor para conferir), Abrir pasta de logs e Fechar. Peça o diagnóstico duas vezes seguidas e confira o aviso 'O diagnóstico já está em andamento.'
10. Ajuda > Configurar logs: desmarque e marque 'Registrar logs de diagnóstico' e confira os avisos de ativado/desativado e o campo Nível de detalhe ficando indisponível. Salve, confira 'Preferências salvas.' e que a pasta de logs recebe o arquivo keytune.log. Teste também Abrir pasta de logs.
11. Teste a falha ao iniciar o player (por exemplo, sem a biblioteca do MPV): o NVDA fala 'O player não iniciou.', aparece o relatório 'O player não iniciou' e o programa fecha depois de você fechar o relatório.

### Instalador e atualização
1. Em Ajuda > Verificar atualizações, com o repositório de teste sem versão nova: o NVDA diz 'Verificando atualizações...' e depois 'Você está na versão mais recente.', e o foco volta para onde estava.
2. Com uma versão nova no repositório de teste: ouvir o som de atualização nova e a janela da atualização; o NVDA lê o resumo (versão atual, nova versão, arquivo e tamanho) logo ao abrir, e o foco cai no botão 'Baixar e instalar' ou em um campo legível, nunca na área do vídeo.
3. Na janela da atualização, Tab passa pelo resumo, pela árvore 'Conteúdo', pelo campo 'Texto' e pelos botões, nesta ordem; Alt+C e Alt+T chegam à árvore e ao texto; setas na árvore mudam o texto lido; Enter num tópico leva ao campo de texto e dá para ler linha a linha com as setas.
4. Mudar o idioma do programa (inglês e espanhol) e conferir se as notas da release saem no idioma ativo (release-notes.<idioma>.md) e se o aviso 'Aviso sobre instalação' é lido.
5. Confirmar com 'Baixar e instalar': o NVDA anuncia o progresso do download (porcentagem e bytes) sem repetir demais; Esc, o botão de cancelar ou fechar a janela dizem 'Cancelando...' e depois 'Download da atualização cancelado.'; apertar de novo diz 'Aguarde um momento.'.
6. Depois do download na versão instalada: o NVDA anuncia que a atualização foi baixada e que o KeyTune vai reiniciar; o programa fecha sem pedir confirmação nem tocar o som de despedida, o instalador roda em silêncio e o KeyTune reabre sozinho já na versão nova, com a sessão e as configurações iguais.
7. Na cópia portátil: aparece a janela 'Atualizando KeyTune'; o NVDA lê o estado e o foco fica no campo de detalhes ou no botão Fechar (desabilitado até terminar); a barra de progresso 'Progresso da atualização' é anunciada; ao terminar com sucesso a janela fecha sozinha, o NVDA diz 'Atualização concluída.' e o KeyTune reabre.
8. Simular um erro na troca portátil (zip sem KeyTune.exe, ou arquivo bloqueado): a janela do atualizador fica aberta, o NVDA lê a mensagem de erro, Tab chega em '&Fechar' e Esc também fecha; o KeyTune antigo reabre.
9. Com checksum errado ou sem internet: o NVDA lê a mensagem de erro própria numa caixa de mensagem, o programa continua funcionando e o foco volta ao lugar de antes.
10. Abrir o KeyTune com uma atualização que falhou da vez anterior: antes da checagem, um aviso lido pelo NVDA diz que a atualização anterior não terminou.
11. Abrir um arquivo de música pelo Explorador com o KeyTune já aberto em outra janela: o arquivo toca, mas o foco continua no programa em que você estava (a janela do KeyTune só pisca na barra de tarefas).
12. Clicar com o botão direito num arquivo de áudio e escolher 'Adicionar à playlist do KeyTune': o item entra no fim da playlist sem tocar, o NVDA anuncia a quantidade adicionada e o foco não muda.
13. Abrir o KeyTune.exe de novo, sem arquivo, com ele minimizado ou na bandeja: a janela volta, o foco cai na lista ou no player (nunca no vídeo) e o NVDA lê o item atual.
14. Com o KeyTune como navegador padrão: um link do YouTube toca no KeyTune e outro link qualquer abre o navegador de antes, sem a janela do KeyTune aparecer; sem nenhum navegador instalado, uma caixa de aviso é lida.
15. Instalar o KeyTune em Rust por cima de um KeyTune em Python numa máquina de teste: as associações de arquivo, o 'Abrir com' e as preferências continuam; no primeiro uso existe a pasta backup-python em %APPDATA%\KeyTune.
16. Cópia portátil numa pasta sem permissão de escrita em 'data': ao abrir, uma caixa 'Versão portátil' lida pelo NVDA diz que os dados ficarão neste computador e onde.

### Janela de Preferências e tudo que é configuração (páginas, componentes opcionais, teclado, áudio, links)
1. Abrir Preferências e passar pelas 8 páginas com Ctrl+Tab: cada página e cada grupo é anunciado, todo controle tem nome e a ordem do Tab é a mesma do Python.
2. Ligar e desligar as opções que habilitam outras (por exemplo monitoração, AutoDJ, YouTube Music): o NVDA anuncia a mudança e os controles dependentes ficam habilitados ou desabilitados.
3. Nas listas com caixas de marcação (categorias de anúncio, sons, categorias do SponsorBlock): cada item é lido com seu estado marcado ou não, e Espaço marca e desmarca.
4. Escolher um som na lista de sons de interface: a prévia toca ao selecionar e não atrapalha a leitura.
5. Salvar e Cancelar: Cancelar descarta tudo; Salvar aplica na hora (volume, saída de áudio, bandeja, sons) e o foco volta para a janela principal, nunca para o vídeo.
6. Escolher a mesma saída para reprodução e monitoração e conferir o aviso falado; ligar a opção alfa e conferir o aviso de confirmação.
7. Trocar o idioma, salvar e conferir a pergunta de reiniciar; aceitar e ver se o KeyTune volta aberto com o idioma novo.
8. Botão 'Gerenciar componentes': a lista lê o estado de cada componente (instalado, em outro lugar, não instalado com o tamanho); baixar, atualizar e remover anunciam o começo, o progresso e o fim; cancelar o download funciona.
9. Ligar os recursos adicionais do YouTube Music e salvar: o progresso do download é falado e termina com a frase das versões.
10. Botões de associação de arquivos e de navegador: as janelas leem o nome dos botões e as mensagens; abrir um arquivo de mídia pelo Explorador e 'Adicionar à playlist' pelo menu de contexto funcionam.
11. Personalizar teclado: ler o notebook 'Tipos de atalho', o filtro, a lista como tabela (Ação, Atalho, Categoria), e usar Alterar, Remover, Restaurar padrão e Restaurar todos.
12. Janela 'Alterar atalho': o NVDA anuncia a tecla pressionada e o aviso de conflito; Tab sai do campo; Esc cancela; uma tecla de menu com Alt é recusada; conferir a tecla Windows nos atalhos globais.
13. Conflito de atalho entre as abas do player e globais: a pergunta vem com 'Não' como padrão e a troca é aplicada só ao salvar.
14. Selecionar dispositivo de áudio (Alt+D): o campo 'Dispositivo de áudio' é lido, Aplicar e Cancelar funcionam e o aviso aparece quando o dispositivo é igual ao da monitoração.
15. Com o KeyTune como navegador padrão: clicar num link do YouTube abre no player e um link de outro site abre no navegador escolhido, sem janela do KeyTune aparecendo.

### Tudo o que é pequeno e não tem dono (biblioteca, rádio, tarefas e o resto do app)
1. Janela de falhas das tarefas: com o foco na lista, o NVDA lê cada falha; 'Copiar lista' avisa 'A lista foi copiada.' e a área de transferência recebe o texto inteiro.
2. Barra de progresso na barra de status durante um download: o NVDA anuncia a porcentagem; no modo indeterminado (marquee) ele não repete números sem sentido.
3. Janela de download: o grupo 'Nome do arquivo', o menu 'Inserir campo' e a 'Prévia' são lidos com o nome certo; cada campo tem seu rótulo.
4. Cancelar um download em andamento (Ctrl+Shift+B de novo): a pergunta abre com 'Não' como botão padrão e o Enter não cancela sem querer.
5. Rádios: 'Adicionar rádio ao diretório...' pergunta antes de publicar e fala o resultado (adicionada, já existe, recusada, não deu para saber); 'Adicionar rádio manualmente...' lê todos os campos.
6. Rádios, pasta 'Idiomas': cada idioma aparece uma vez, com 'cerca de N rádios', e abrir um idioma mostra as rádios de todas as grafias.
7. Aba de rádios: Tab e Shift+Tab passam por busca, 'Onde buscar', os dois botões, lista, 'Ações...'; o texto de ajuda no fim é lido; o menu 'Ações...' tem 'Ver detalhes da rádio', 'Abrir o site da rádio no navegador' e 'Adicionar às favoritas a rádio que está tocando'.
8. Aba de podcasts: Tab passa por busca, 'Buscar por', 'Importar assinaturas (OPML)...', 'Exportar assinaturas (OPML)...', lista e 'Ações...'; o nome sugerido ao exportar é keytune-podcasts.opml.
9. Podcasts, 'Ver detalhes' (menu Ações): a caixa de leitura abre com o foco no texto, mostra 'Você assina este podcast.' quando for o caso, e o botão 'Abrir o site' ou 'Abrir a página do episódio' abre o navegador e fala 'Abrindo a página de ... no navegador.'
10. Podcasts: Ctrl+D com um episódio selecionado assina o podcast dele, e dentro de um podcast aberto, sem seleção, assina o podcast aberto; F5 numa lista de podcast relê o feed mesmo que tenha sido lido há pouco.
11. Podcasts: 'Recomeçar do início os episódios selecionados' fala '{N} episódio vai recomeçar do início.' e a linha 'parou em' some da lista; 'Abrir o podcast do episódio que está tocando' abre a aba e entra no podcast.
12. Colar (Ctrl+V) o link de uma playlist .m3u8 da internet: fala 'Carregando playlist: {título}.' e depois descreve a aba aberta com os itens e os títulos.
13. Janela do equalizador (Ctrl+Shift+E): as caixas 'Normalizar volume' e 'Pular silêncio' mudam na hora e falam o novo estado; o botão 'ReplayGain' lista Desligado, Por faixa e Por álbum e fala o modo; 'Resumo do preset...' lê a descrição, a pré-amplificação e cada banda.
14. Janela de temporizador de soneca: o grupo de opções e o campo de minutos personalizados são lidos; os itens de preset do menu Reprodução funcionam; a tecla S diz o tempo restante junto de repetição A-B e do que toca.
15. Código secreto (↑ ↑ ↓ ↓ ← → ← → B A) no player: liga o preset 8 bits; na quinta tentativa de passar do volume máximo vem a mensagem especial.
16. Capítulos: PageUp e PageDown falam '{título}, capítulo N de M.'; Ctrl+Alt+P abre a lista 'Capítulos de ...' com os botões 'Ir para o capítulo' e 'Fechar'.
17. Marcadores: a lista fala o botão 'Ir para o marcador'; F2 renomeia e Delete exclui o marcador em foco; ir para um marcador não repete o anúncio do capítulo.
18. Com a monitoração ligada, as setas de volume falam 'Volume da monitoração: N%.' a cada passo.
19. No Windows de verdade: ícone da bandeja (minimizar, restaurar, foco), teclas de mídia do teclado (tocar, pausar, próxima, anterior), saída de monitoração, vozes do locutor e sons de aviso, e atalhos globais, inclusive os que usam Escape ou Menu.

### Ligação do YouTube (aba KeyTube)
1. Abra a aba KeyTube sem conta: confira se a lista tem YouTube, YouTube Music, Em alta e Moods e gêneros, e se dentro de YouTube o último item é 'Conectar conta do YouTube...'.
2. Dentro de Em alta, confira se aparecem Global e os continentes, e se cada continente abre a lista de países.
3. Abra um canal: confira Vídeos, Shorts, Ao vivo, Playlists, Posts, Buscar neste canal..., Inscrição e notificações do canal... e Sobre o canal, nessa ordem, e se o título falado é 'Canal {nome}'.
4. Num vídeo da lista, abra o menu Ações e use 'Ir para o canal'. Confira se abre a página do canal e se o foco fica na lista.
5. Abra os detalhes de um vídeo e confira se há só um botão 'Ir para o canal' (ou 'Ir para o artista' em música).
6. Com conta: numa notificação de comentário, use Seta para a direita e confira se abre a conversa; confira também 'Ver comentários' e 'Ver detalhes' no menu.
7. Cole no campo do KeyTube o link de uma playlist (youtube.com/playlist?list=...) e confira se abre uma aba com a playlist e fala 'Playlist do YouTube Music carregada...'.
8. Selecione uma playlist ou álbum numa busca e baixe: confira se é criada uma pasta com o nome dela e se as faixas vêm numeradas.
9. Com conta: abra Shorts. Confira se abre a aba Shorts, se o short repete, e se Próximo passa ao seguinte e, no fim, busca mais.
10. Num vídeo longo já assistido em parte pela conta, toque a partir da lista e confira se retoma de onde parou, falando 'Retomando...'.
11. Toque uma transmissão ao vivo: confira se fala 'Transmissão ao vivo.' e se a barra de status mostra 'Ao vivo: {nome}'.
12. Toque um vídeo do youtube.com com capítulos e deixe passar de um para outro: confira se fala o nome do capítulo. Use capítulo próximo e anterior e a lista (Ctrl+Alt+P).
13. Com conta: escreva, responda, edite e apague um comentário numa conta de teste e confira o som de sucesso em cada ação.

### Pequenas diferenças e pontas soltas fora da aba KeyTube (paridade com o Python)
1. Bandeja: clique com o botão direito no ícone sem mídia aberta e confira que Tocar, Anterior, Próxima e Parar não aparecem; abra uma mídia e confira que voltam.
2. Menus: abra o menu Reprodução com e sem temporizador ligado e com e sem sessão AutoDJ; 'Cancelar temporizador' e 'Encerrar sessão AutoDJ' só ficam ativos quando se aplicam, o NVDA não fala nada sozinho e os atalhos de teclado continuam funcionando.
3. Marcadores: abra a lista, crie, renomeie (F2) e apague (Delete) marcadores; a janela deve ficar aberta, o foco ficar na lista e o NVDA falar o resultado de cada ação.
4. Equalizador (Ctrl+Shift+E): confira a ordem de Tab (aba alvo, caixa 'só para esta aba', ativar, preset, descrição, Novo, Editar, Duplicar, Excluir, efeito, compressor, normalizar, ReplayGain, pular silêncio, Fechar) e que o NVDA lê os nomes e os grupos 'Onde vale', 'Preset ativo', 'Efeitos' e 'Resumo do preset'.
5. Equalizador: escolha um preset embutido e confira que o botão vira 'Salvar cópia...', Duplicar e Excluir ficam desligados e a descrição aparece no campo de leitura; escolha um personalizado e confira 'Editar...'. A fala ao escolher o preset deve trazer o nome e a descrição.
6. Equalizador: mude efeito, compressor, ReplayGain, normalização e pular silêncio e confira que cada um fala na hora e só uma vez; marque 'só para esta aba' e confira a fala com o nome da aba; exclua um preset personalizado e confira que o foco vai para a lista de presets.
7. Colagem em lote: cole (Ctrl+V) vários itens com um que não existe no disco e confira a mensagem de itens não suportados; cole um só item inexistente e confira a mensagem de conteúdo não suportado.
8. Podcasts: importe um OPML com um endereço que falha e confira que o NVDA diz quantas assinaturas não puderam ser gravadas; confira que a data dos episódios bate com a hora do computador.
9. Legendas: com um vídeo legendado, ligue e desligue a leitura de legendas (Ctrl+Alt+G), confira a primeira linha falada ao ligar, que a mesma linha não repete e que, depois de uma busca, a legenda atual volta a ser falada.
10. Preferências: desligue o monitoramento e salve, confira a fala sobre o monitor desligado; escolha o mesmo dispositivo como saída e monitor (inclusive 'padrão do sistema') e confira o aviso de conflito.
11. Teclado numérico: no gravador de atalhos, tente usar o 5 do teclado numérico e confira que o NVDA diz que a tecla não pode ser usada; Enter, PageUp e PageDown do teclado numérico devem valer como as normais.
12. Alt+F6: com o Manual aberto, vá e volte entre a janela principal e o Manual com Alt+F6 e confira que as teclas normais do player continuam funcionando.
13. Diagnóstico (Ajuda): rode o diagnóstico com e sem conta do YouTube conectada e confira a linha 'Conta do YouTube'.
14. AutoDJ: abra uma pasta grande e, antes de ela terminar de carregar, peça 'Iniciar sessão AutoDJ' e confira a mensagem de playlist carregando; durante a instalação do FFmpeg confira a mensagem de instalação em andamento.

### Plugins, segunda parte: pontes com o resto do programa e empacotamento
1. Com um plugin de teste que usa janelas wxPython (isolation in_process), abra Plugins > Gerenciar plugins e ative-o: o NVDA deve ler uma explicação com o NOME do plugin dizendo que ele só funciona na versão em Python. Confira também que o estado dele na lista lê "Só na versão em Python" e que o programa não trava.
2. Ainda com esse plugin ativado, feche e abra o programa: ao abrir, o NVDA deve ler um aviso com o nome do plugin. Com dois plugins assim, os dois nomes devem vir na mesma frase.
3. Em "Ver permissões" desse plugin, a explicação com o nome dele deve aparecer no fim do texto.
4. Com um plugin que escuta eventos, troque de música (e toque a mesma música de novo) e depois troque de aba da lista: o plugin deve receber o aviso na hora, sem esperar, e o foco não pode mudar sozinho.
5. Com um plugin que usa youtube_music.search, faça uma busca como "canção do exílio" em cada escopo (músicas, vídeos, álbuns, artistas, playlists, vídeos do YouTube) e confira que os resultados chegam sem travar a tela e o NVDA continua lendo normalmente.
6. Com uma conta do YouTube Music já conectada, peça as playlists e abra uma: confira se os nomes e as faixas aparecem e se curtir a mídia atual lê "Mídia atual curtida no YouTube Music." (só com plugin que peça isso e conta de teste, nunca em produção sem querer).
7. Com um plugin que use media.download, baixe um áudio curto para uma pasta de teste: durante o download a tela e o NVDA devem continuar respondendo. Ao fechar o programa com um download em andamento, o programa deve fechar sem demorar.
8. Com um plugin que use media.analyze em uma música local, confira que a análise volta sem travar e, sem FFmpeg, que a mensagem "O FFmpeg não foi encontrado." é lida.
9. No pacote de teste do CI (KeyTune-Rust-teste), confira que ao lado do KeyTune.exe há runtime-sha256.json e a pasta portable_plugins com 4 arquivos, e que um plugin portátil instalado desenha a tela dele (o NVDA lê os controles) em vez de dizer que o runtime não está disponível.

### Limpeza do código (nada deve ter mudado para quem usa)
1. Preferências, aba de associações: use 'Associar arquivos', depois 'Remover associações'. Confirme que cada caixa de confirmação e cada mensagem final são lidas por inteiro, com os mesmos textos de antes.
2. Preferências: use 'Definir como navegador padrão' e 'Remover o registro de navegador'. Confirme a pergunta, o resultado e que a janela 'Aplicativos padrão' do Windows abre quando o texto diz que vai abrir.
3. Ajuda > Histórico de mudanças: a janela abre com o foco na árvore; o NVDA lê 'Conteúdo' (árvore) e, ao apertar Tab, 'Texto' (campo só de leitura). As versões aparecem como itens e os tópicos como filhos (setas direita/esquerda abrem e fecham).
4. No Histórico de mudanças: Enter num item da árvore leva o foco ao texto daquele item; Esc ou 'Fechar' fecha a janela. Sem arquivos de histórico, o foco vai ao campo de texto, que diz 'Nenhum histórico de mudanças foi encontrado nesta instalação.'
5. Atualizações: 'Verificar atualizações' com versão nova mostra o mesmo leitor de notas (árvore e texto) e continua funcionando com o teclado.
6. Plugins: apague/remova um plugin e confira que a pergunta continua com 'Não' como botão padrão (Enter sem ler não faz nada) e é lida pelo NVDA.
7. YouTube: 'Apagar o meu comentário' pede confirmação com 'Não' como padrão. Playlist do YouTube: pedir para apagar mostra aviso com 'Não' como padrão.
8. Qualquer janela de erro/aviso (ex.: Ajuda > Abrir pasta de logs com erro) é lida pelo NVDA e fecha com Enter.

### Áudio, passagem entre faixas e AutoDJ
1. Com crossfade ligado, perto do fim de uma faixa, aperte as setas de volume durante a passagem: a faixa que sai deve continuar baixando suavemente, sem corte, e a que entra deve seguir o novo volume.
2. Com SponsorBlock em um trecho de mudo, deixe o mudo começar e terminar durante um crossfade: a música não deve ficar muda a passagem inteira nem cortar a faixa que sai.
3. Faça o NVDA/leitor falar (anúncio do locutor) no início de um crossfade e mude o volume: a música deve ficar baixa enquanto ele fala e voltar ao volume certo depois, sem pular para o volume cheio.
4. Com Pular silêncio ligado e AutoDJ misturando, use uma faixa com introdução e final silenciosos: a mistura deve começar no ponto planejado, sem a faixa que entra acelerar.
5. Com crossfade ligado, deixe uma próxima faixa que não abre (arquivo apagado) perto do fim da atual: a reprodução deve seguir ou pular normalmente no fim, sem repetir erros nem travar.
6. Pause e pare durante uma mistura do AutoDJ e durante um crossfade comum: nenhuma das duas faixas deve continuar tocando depois.
7. Com o AutoDJ misturando, mude a velocidade de reprodução: as duas faixas devem acompanhar e o fim da mistura deve voltar à velocidade escolhida.

### Acessibilidade de todas as telas
1. Salvar cópia: com uma mídia tocando, abra Salvar cópia. Aperte Alt+E e confira que o foco vai para 'Salvar em' e só para ele. Aperte Alt+P e confira que o foco vai para o botão 'Escolher pasta...'.
2. Histórico de reprodução: abra o histórico. Alt+F deve ir para 'Filtrar por texto' e Alt+E deve apertar o botão 'Fechar'. A janela fecha com Esc.
3. Fila de reprodução: ponha 3 itens na fila (Ctrl+Shift+F) e abra Gerenciar fila. Confira a ordem do Tab (lista, OK, Subir, Descer, Remover, Limpar tudo, Fechar). Na lista, Alt+Seta para baixo move o item e o NVDA fala a nova posição. Delete remove o item e o NVDA fala 'removido da fila'. O foco volta ao item vizinho.
4. Menu de contexto: numa lista com um arquivo de áudio, aperte Shift+F10. O NVDA deve ler 'Converter seleção... Ctrl+Shift+K', 'Baixar seleção... Ctrl+Shift+B' e 'Editar tags... Ctrl+I', sem '(na lista)'. Alt+S não deve ficar repetido.
5. Salvar cópia com preset 'Rock & Roll': crie um preset com esse nome, ative-o e abra Salvar cópia. A caixa deve ser lida como 'Equalizador: Rock & Roll'.
6. Download: no diálogo de download com 'Personalizar nome do arquivo' marcado, use as setas na Prévia. O NVDA deve ler o nome inteiro de uma vez, mesmo comprido.
7. Atualizações: use Ajuda > Verificar atualizações. O NVDA deve falar 'Verificando atualizações...' na hora, antes do resultado.
8. Preferências > Acessibilidade: percorra 'Avisos que falam' e 'Sons que tocam' com Tab e setas. Anote se o NVDA diz o nome do grupo ao entrar e se as 14 e as 26 caixas são cansativas. Isso decide se a lista com caixas do Python vale o trabalho.
9. Preferências, nome dos controles: em Reprodução, Tab até 'Passo de volume' e 'Ler legendas' e confira que cada controle é lido com o nome certo, sem o &.
10. Conectar ao YouTube (Arquivo > Conectar): confira que a lista de modos é lida como 'Modo de conexão' com 3 itens, que 'Como exportar os cookies...' abre o texto de leitura e que Esc cancela falando 'Conexão com o YouTube Music cancelada.'.
11. Foco ao fechar janelas: abra e feche Preferências, Equalizador, Marcadores e Salvar cópia. O foco deve voltar ao controle onde estava (lista ou área do player) e nunca ao vídeo por engano.
12. Falha ao gravar preferências (difícil de provocar): deixe a pasta de dados só para leitura, mude uma opção e salve. O NVDA deve falar 'Não foi possível salvar as preferências.'.

### Travamentos e erros inesperados
1. Com atalhos globais ligados (Preferências > Atalhos globais), registre dois ou três atalhos, aplique, mude um deles e aplique de novo, depois feche o KeyTune pelo menu Arquivo > Sair. A janela deve fechar em menos de 2 segundos e o processo KeyTune.exe não pode ficar no Gerenciador de Tarefas.
2. Abra e feche as Preferências 5 vezes seguidas apertando OK (isso reaplica os atalhos globais). Em nenhuma vez o NVDA deve ficar mudo ou a janela deixar de responder às teclas.
3. Teste um atalho global (por exemplo Ctrl+Alt+P) com outro programa em foco: o KeyTune deve reagir e o NVDA anunciar a ação.
4. Em Ajuda > Verificar atualizações, numa instalação que tem versão nova, escolha baixar e instalar: depois do download, a janela deve continuar respondendo (o NVDA anuncia 'Atualização baixada...') e o programa deve fechar e reabrir sozinho. Repita na versão portátil.
5. Provoque um erro de propósito só se a equipe tiver um comando de teste: o aviso 'O KeyTune encontrou um erro inesperado. Se algo parar de funcionar...' deve aparecer uma única vez, o NVDA deve lê-lo, e o botão OK deve devolver o foco ao KeyTune.
6. Com o aviso de live do YouTube (balão da bandeja) ativado, receba uma notificação de live e deixe o balão sumir sozinho; depois receba outra e clique nela. Clicar deve levar o KeyTune à frente sem travar, e o programa deve continuar respondendo nos dois casos.

### Compatibilidade com o Python: menus, atalhos, textos, arquivos de dados e linha de comando
1. Abra Arquivo > Recentes: confirme que há três submenus (Arquivos recentes, Pastas recentes, Playlists recentes) e que, sem histórico, cada um lê 'Nenhum ... recente.' como item desativado.
2. Abra alguns arquivos e confirme que o submenu Arquivos recentes lê cada item como 'nome — pasta', com o mais novo no topo e no máximo 10 itens; abra um deles e confirme que toca.
3. Em cada submenu de recentes, ative 'Limpar ... recentes' e confirme o aviso falado (por exemplo 'Arquivos recentes limpos.') e que a lista volta ao 'Nenhum ... recente.'.
4. Apague um arquivo que está nos recentes, reabra o submenu e confirme que ele sumiu; se ainda aparecer, ative-o e confirme o aviso 'O item recente selecionado não está mais disponível.'.
5. Abra uma playlist e use Pastas recentes: confirme que a pasta abre no explorador e que a playlist salva aparece em Playlists recentes.
6. Em Personalizar teclado, troque o atalho de uma ação do menu (por exemplo Embaralhar) por uma combinação com Ctrl e confirme que o menu lê o item com o novo atalho, sem a tecla antiga entre parênteses.
7. Atribua uma tecla simples (como a letra E) a uma ação de menu e confirme que o menu mostra a tecla entre parênteses (não como acelerador) e que digitar na lista e nos campos de texto continua funcionando.
8. No menu do YouTube, confirme que os itens do SponsorBlock leem seus atalhos: Ctrl+J, Ctrl+Shift+J, Ctrl+[, Ctrl+], Ctrl+U e Ctrl+Shift+U.
9. No menu Exibir, confirme que não existe mais o item 'Painel de letras'.
10. Com uma playlist de vários itens tocando, pressione Ctrl+Shift+W: confirme que o item atual sai da lista, o próximo toca e o NVDA lê 'Mídia fechada: nome. N itens na playlist.'. Numa aba avulsa, confirme que lê 'Mídia fechada.'.
11. Abra um link do YouTube entre aspas pela linha de comando ou pelo Explorer e confirme que ele abre normalmente na instância que já está aberta.

## Terceira rodada (24/12/2026): o que ainda precisa de uma pessoa
Os itens abaixo vieram da terceira rodada de trabalho. Já foram vistos neste PC, com o NVDA: o equalizador como aba, as listas de caixas de Preferências, o menu de contexto da lista, a janela Conectar ao YouTube e a busca de podcasts. Em 25/12/2026 também foram vistos, com uma conta de verdade: comentários e respostas como níveis da aba (itens 1, 2, 3 e 6), escrever, editar e apagar um comentário, Salvar e Tirar de Assistir mais tarde, mixes em "Suas playlists e mixes" (item 11), detalhes, capítulos e transcrição. O resto não: curtir, responder, votar, inscrever, SponsorBlock, chat ao vivo e tocar um vídeo da conta.

### Instalador, atualização e zip portátil (conferidos no CI; a pessoa confere o resultado)
1. Rode o KeyTune-Setup.exe do artefato KeyTune-Rust-instalador-teste (sem /VERYSILENT) com o NVDA ligado e confira se a escolha de idioma, a pasta de destino e a lista de tarefas são lidas com nome e estado (marcado/desmarcado).
2. Na lista de tarefas, marque 'Associar todos os arquivos de vídeo' e confira se o NVDA anuncia as extensões filhas como marcadas; desmarque e marque só '.mp4'.
3. Na página final, confira se 'Iniciar o KeyTune' e 'Ler o manual do KeyTune' são lidos como caixas de seleção; marque o manual e veja se ele abre (HTML no navegador, ou Markdown se o pacote markdown faltou).
4. Instale por cima de um KeyTune em Python 2.x com o KeyTune aberto: o instalador deve fechá-lo, e os atalhos, as associações e as preferências devem continuar iguais.
5. Em uma pasta portátil, use 'Verificar atualizações' apontando para um repositório de teste: o NVDA deve anunciar o progresso do download, o KeyTuneUpdater deve falar as etapas e o KeyTune deve reabrir com o foco na janela principal.
6. Desinstale em Configurações > Aplicativos e confira se o NVDA lê o fim sem janela presa e se a pasta de dados em %APPDATA%\KeyTune continua lá.

### Menus acinzentados, menu de contexto da lista e barra de status
1. Numa playlist com várias faixas, selecione uma e aperte Shift+F10 (e depois a tecla Aplicativos). O NVDA deve ler os itens na ordem: Copiar seleção, Copiar caminho da seleção, Colar, Colar sem tocar, Adicionar à Fila, Baixar seleção, Baixar playlist inteira, Converter seleção, Editar tags, itens do AutoDJ, Remover seleção, Favoritar, Avaliação, e os de YouTube Music e detalhes. Itens que não valem para a seleção não devem aparecer, e nenhum separador deve ficar sobrando no começo, no fim ou dobrado.
2. No mesmo menu, abra Avaliação com a seta para a direita: Sem avaliação e 1 a 5 estrelas. Escolha uma e confira que o NVDA confirma a avaliação e que ela aparece na lista.
3. Numa aba do YouTube Music conectada, selecione um vídeo e use 'Curtir no YouTube Music' e 'Não gostei no YouTube Music': o NVDA deve dizer o resultado. Numa playlist sua do YouTube Music, 'Remover da playlist do YouTube Music' deve pedir confirmação, mostrar o progresso e tirar a faixa da lista.
4. Com uma sessão de AutoDJ ativa, o menu da lista deve ter o submenu 'Ações do AutoDJ' no fim; sem sessão, ele não aparece.
5. Abra o menu Reprodução ou Arquivo com uma rádio ou stream tocando: 'Carregar legenda', 'Escolher legenda' e 'Converter' devem aparecer acinzentados; com um arquivo local de vídeo com legendas, devem estar habilitados. O foco não pode mudar e o NVDA não deve falar nada além do menu.
6. Com um vídeo que tenha legenda de imagem selecionada, aperte Ctrl+Alt+G: o NVDA deve dizer 'Esta legenda é de imagem e não tem texto para ler.' Em 'Escolher legenda', a lista deve começar por 'Nenhuma' e cada item deve dizer se é de arquivo ou embutida, e 'imagem' quando for.
7. Faça uma ação que escreva na barra de status (por exemplo mudar Aleatório ou Repetir) e confira que, depois de uns 6 segundos, a barra fica vazia. Com música tocando, 'Tocando: ...' deve ficar. Durante uma conversão ou download, a mensagem de andamento também deve ficar.
8. Na aba Rádios, abra a lista de países, selecione outro país e abra o menu de ações: 'Definir {país} como o meu país' deve estar habilitado; para o país que já é o seu, deve estar acinzentado. Ao usar o comando, o NVDA diz '{país} definido como o seu país nas rádios online.' e, na caixa de busca, a opção de escopo passa a mostrar o novo país.
9. Inicie uma nova rádio a partir de uma faixa do YouTube Music mais de uma vez: a segunda rádio não deve repetir as faixas da primeira.

### Preferências: listas de caixas, Conectar ao YouTube e janelas de lista
1. Preferências, aba Acessibilidade: com Tab, a lista 'Avisos que falam' deve ser uma parada só. O NVDA deve falar o nome da lista, o item em foco e 'marcado' ou 'não marcado'. Alt+A deve levar à lista.
2. Na mesma lista: Seta para baixo e para cima andam pelos 14 itens; Espaço marca e desmarca e o NVDA fala o novo estado na hora, sem repetir o item inteiro duas vezes. Home e End vão ao primeiro e ao último item.
3. Desmarque 'Ativar anúncios de acessibilidade': a lista 'Avisos que falam' deve ficar indisponível (o NVDA fala 'indisponível'). Marque de novo e ela volta.
4. Grupo 'Sons de aviso': Alt+T leva à lista 'Sons que tocam', que é uma parada só do Tab, com 26 itens. Ao marcar um som, ele deve tocar no volume da tela. Desmarcar não toca.
5. Com um som em foco: Tab leva aos botões 'Ouvir o som', 'Escolher um arquivo para o som...' e 'Voltar ao som original' (Alt+U, Alt+R e Alt+V). 'Voltar ao som original' só fica ativo se o item tem arquivo escolhido. Com 'Tocar sons de aviso' desligado, os três e a lista ficam indisponíveis.
6. Escolher um arquivo (um WAV curto): a janela abre com o título 'Escolher o som de: ...'; depois de escolher, a tela não pode travar, o som toca, o NVDA fala 'Arquivo escolhido para o som.' e o item passa a terminar com '(arquivo escolhido)'. Aperte 'Voltar ao som original': o foco volta à lista, o som original toca e o NVDA fala 'O som voltou ao original.'.
7. Escolha um arquivo para um som e aperte Cancelar nas Preferências: ao abrir de novo, o som deve estar como antes. Repita e aperte Salvar: ao abrir de novo, o item deve continuar com '(arquivo escolhido)' e o som deve tocar o arquivo.
8. Aba KeyTube, grupo SponsorBlock: Alt+E leva à lista 'Categorias de trecho' (9 itens, uma parada só do Tab). Desligar o SponsorBlock deve desligar a lista e o modo. Marque e desmarque categorias, salve, abra de novo e confira.
9. Clique com o mouse numa caixa da lista de sons e numa da lista de avisos: o estado deve mudar e (nos sons) o som marcado deve tocar uma vez.
10. Conectar ao YouTube (menu da conta): abre uma janela só com o título 'Conectar ao YouTube'. O primeiro foco é o grupo 'Modo de conexão com o YouTube Music', com três opções (Alt+I, Alt+K, Alt+E). Ao trocar de opção, só o painel daquele modo aparece e o foco continua na opção.
11. Modo manual: Tab passa por 'Dados copiados do navegador (opcional)' (Alt+D), pelo campo do arquivo (Alt+A), por 'Procurar...' (Alt+P) e pelo botão 'Como exportar os cookies...' (Alt+M); depois 'Conectar' (Alt+C) e 'Cancelar'. Modo do navegador do KeyTune: 'Como funciona' (Alt+F) é um campo de leitura com 5 linhas; as setas leem uma linha por vez. Modo exportar: 'Navegador' (Alt+N) é uma lista com 5 navegadores.
12. Em 'Como exportar os cookies...', o texto deve ter 14 parágrafos (de 'O que o KeyTune precisa' até 'O passo a passo completo está no manual, na seção Conectar a conta.') e o botão 'Fechar' (Alt+F) fecha com Enter ou Esc.
13. Conectar sem dados no modo manual deve mostrar 'Cole os dados de conexão do navegador ou selecione um arquivo válido...'. Cancelar ou Esc deve falar 'Conexão com o YouTube Music cancelada.'.
14. Fila de reprodução (Ctrl+Shift+F para encher): a janela tem o texto 'Itens abaixo tocam antes da ordem normal, de cima para baixo.', a lista '&Itens na fila' e os botões Subir, Descer, Remover, Limpar tudo e Fechar, sem OK. Enter e Esc fecham. Delete e Alt+setas continuam valendo.
15. Playlists inteligentes: botões Abrir (Enter abre a playlist), Nova, Editar, Remover e Fechar, com o texto 'Regras salvas. Enter abre a playlist selecionada.'. Uma janela de escolha qualquer (por exemplo, trilhas de áudio ou conversão de mídia) tem OK e Cancelar; Enter confirma e Esc cancela.

### KeyTube: comentários, respostas, posts, capítulos e mixes como níveis da aba (com conta)
1. Abra a aba KeyTube e um vídeo; no menu Ações escolha 'Ver comentários'. Confira se fala 'Abrindo Comentários de ...', depois '... N itens' sem contar a linha de escrever, e se o foco fica na lista, na linha 'Escrever um comentário...' (com conta).
2. Num comentário, Enter deve abrir a caixa 'Comentário de {autor}' com o texto em campo somente leitura e o foco nele; Esc volta à lista, na mesma linha.
3. Num comentário com respostas, a Seta para a direita abre 'Respostas a {autor}'; Backspace (ou Seta para a esquerda) volta, com o foco na mesma linha, sem reler a lista inteira.
4. No menu Ações de um comentário, confira a ordem: Ler o comentário inteiro (Enter), Ver respostas, Responder, Curtir/Não gostei, Editar e Apagar (só no seu comentário), depois 'Escrever um comentário...', 'Ordenar pelos mais recentes', 'Carregar a lista inteira', Voltar e Atualizar.
5. Com conta: curtir um comentário fala 'Comentário curtido.' e a linha muda sem o foco sair dela; apagar o seu pergunta antes (o padrão é Não), fala 'Comentário apagado.' e o foco vai para o vizinho.
6. 'Ordenar pelos mais recentes' troca a lista no lugar e fala 'Abrindo Comentários de ..., mais recentes primeiro.'. O menu passa a oferecer 'Ordenar pelos principais'.
7. Dentro de um canal, a linha 'Posts' fica depois de Playlists. Enter ou Seta para a direita abre 'Posts de {canal}'. Enter num post abre a caixa 'Post de {autor}' com os botões Ver comentários, Tocar o vídeo do post e Votar na enquete, quando valem. A Seta para a direita num post abre 'Comentários do post de {autor}'.
8. Ctrl+Shift+M com um vídeo do YouTube tocando abre a aba KeyTube na lista de comentários dele, com o foco na lista.
9. Numa notificação de comentário (com conta), a Seta para a direita abre a conversa na aba, com o comentário da notificação na frente.
10. No menu Ações de um vídeo, 'Ver capítulos' abre 'Capítulos de {título}'. Enter num capítulo toca o vídeo a partir dele e fala 'Tocando {capítulo}.' sem 'Retomando...'. Espaço abre em nova aba, no mesmo ponto.
11. Em 'Suas playlists e mixes' (com conta), confira se aparecem as mixes marcadas 'mix personalizada' no meio das playlists, em ordem alfabética. Abrir uma mix lista as faixas, até 200.
12. Cole no campo do KeyTube um link de qualquer site com ?list=. Deve falar 'Carregando playlist do YouTube Music: Playlist do YouTube Music.', e depois só 'Playlist do YouTube Music carregada: {nome real}. N itens.', sem a descrição da aba em seguida.

### Equalizador como aba, mistura do AutoDJ e troca de faixa
1. Abra Equalizador pelo menu: deve falar 'Aba Equalizador.', tocar o som de aba aberta e o foco ficar no campo Preset (nunca na área do vídeo).
2. Com a aba aberta, use o comando de abrir o equalizador de novo: deve voltar a essa mesma aba e falar 'Aba Equalizador.', sem criar outra.
3. Aperte Tab do primeiro ao último campo: Usar um equalizador só para esta aba, Ativar equalizador, Preset, Descrição, Novo, Editar (ou Salvar cópia), Duplicar, Excluir, Efeito especial, Compressor, Normalizar volume, ReplayGain, Pular silêncio, e depois o nome da aba; Shift+Tab deve fazer o caminho inverso.
4. Confira que cada grupo é falado ('Onde vale', 'Preset ativo', 'Efeitos', 'Resumo do preset') e que 'Aba alvo' e 'Pré-amplificação' são lidos com nome e valor.
5. Troque o preset com as setas no campo Preset: deve falar 'Equalizador: nome. descrição', o foco não pode pular, e a descrição e os valores das bandas devem mudar sem serem lidos de novo.
6. Com um preset embutido selecionado o botão deve se chamar 'Salvar cópia...' e Duplicar e Excluir ficarem desligados; com um preset seu, 'Editar...' e os três ligados.
7. Fora da aba, use o comando de próximo e de anterior preset: deve falar 'nome, posição de total.' e, com o equalizador desligado, o primeiro giro deve só ligar no preset que já estava escolhido.
8. Marque e desmarque Normalizar volume: deve falar 'Normalização de volume ligada/desligada.' seguido de 'Mídias gravadas baixo e alto tocam com volume parecido.' ou 'Cada mídia toca com o volume original.'.
9. Marque 'Usar um equalizador só para esta aba': deve falar 'A aba X agora tem um equalizador só dela.' e desmarcar deve falar que voltou a seguir o equalizador de todas as abas.
10. Aperte Esc na aba (e depois Ctrl+W numa nova abertura): deve fechar, falar 'Fechou Equalizador. ...' e voltar para a aba de onde veio, na lista se era onde o foco estava.
11. Feche o programa com a aba aberta e abra de novo: a aba do equalizador não deve voltar.
12. Abra uma playlist e a aba do equalizador, mude o preset pelo atalho de próximo preset e volte à aba: ela deve mostrar o preset novo sem tirar o foco.
13. Toque duas faixas com mistura (crossfade) ligada e use a busca no meio da faixa durante a mistura: o som não deve ficar preso nem repetir; com o MPV ausente, a mensagem deve explicar o que falta.

### Tarefas que quebram, saída do programa e foco ao fechar janelas
1. Abra o KeyTune pela primeira vez (boas-vindas), abra o manual por dentro dela e feche com Esc ou com o botão Fechar. Confira que o foco volta para as boas-vindas, que o NVDA fala o controle certo e que não aparece mensagem de erro do wx em programa de depuração (SetFocus 0x57).
2. Feche as boas-vindas e confira que o foco vai para a lista ou para o player da aba aberta, e que o NVDA lê o nome do controle, não só o título da janela.
3. Abra Preferências, abra uma janela por cima dela (escolher dispositivo de áudio, componentes, qualquer diálogo ou caixa de mensagem) e feche. O NVDA deve falar o controle em que o foco voltou.
4. Repita o teste de janela por cima de outra em: gerenciador de plugins, editor de tags, janela de download, personalizar teclado e temporizador.
5. Com um diálogo aberto, aperte um atalho global de 'trazer o KeyTune para a frente'. Nada pode mudar de foco por baixo do diálogo e o NVDA não deve falar nada estranho.
6. Esconda o KeyTune na bandeja e traga de volta pelo ícone e pelo atalho global: o foco deve voltar ao que estava (lista, explorador ou player).
7. Feche o programa com música tocando e confira que ele fecha em poucos segundos, com o som de despedida, e que na próxima abertura a sessão e as configurações estão como estavam.
8. Abra Preferências logo depois de abrir o programa e confira que a voz do anunciador escolhida continua marcada e que, ao salvar, ela não volta para Automática.
9. Importe um arquivo OPML salvo em UTF-16 (por exemplo, exportado pelo Bloco de Notas como 'Unicode') e outro em Latin-1: os dois devem assinar os podcasts e o NVDA deve falar a quantidade assinada.
10. Salve uma playlist e, enquanto a caixa de salvar está aberta, o título da aba deve mudar só na aba certa depois (feche outra aba antes de confirmar para provar).

## Quarta rodada (25/12/2026): o que ainda precisa de uma pessoa

Tudo isto foi lido no código e coberto por testes, e parte foi vista com o NVDA numa pasta de
teste (veja "Já visto funcionando" no `ESTADO.md`). O que segue precisa de uma pessoa, de
uma conta do YouTube ou de som de verdade.

### KeyTube e YouTube Music (com conta)
1. Ligue Preferências > Recursos adicionais e abra "Suas playlists e mixes": ao entrar e ao voltar
   o NVDA fala "Suas playlists e mixes: N itens."; depois de F5 fala "Atualizando playlists e
   mixes do YouTube Music." e "Biblioteca do YouTube Music atualizada: N playlists. M mixes."; ao
   descer até o fim e apertar Enter fala "Carregando mais playlists do YouTube Music." e "N
   playlists na biblioteca agora.". Compare a contagem da primeira carga com a de F5: deve ser
   parecida (pelo menos 25 playlists, mais as mixes).
2. Ctrl+Alt+P num vídeo do youtube.com com capítulos que ainda não chegaram: fala "Carregando os
   capítulos." e abre a lista quando chegam; apertar de novo depois de 10 segundos fala
   "Capítulos carregados. Ctrl+Alt+P abre a lista.".
3. Escolha dois capítulos do mesmo vídeo em "Ver capítulos": a ordem e o ponto de início devem
   seguir a ordem em que foram escolhidos.
4. Escolher a faixa de áudio que já toca não deve dizer nada nem reiniciar; outra faixa fala
   "Áudio em {nome}." na mesma posição.
5. Com a integração desligada, "Notificações do YouTube", "Ver chat ao vivo da mídia atual" e "Ir
   para o canal" devem explicar que ela está desativada, sem abrir a aba. Durante uma busca ou
   a atualização dos recursos, os itens Anterior, Próxima, Embaralhar, Repetição, Iniciar
   rádio, Comentários, Detalhes, Chat ao vivo, Capítulos, Transcrição, Faixa de áudio e Fechar
   mídia devem aparecer indisponíveis no menu.
6. Letra de uma música que o LRCLIB não tem: fala "Buscando letra no YouTube Music..." e abre com
   "[YT Music: título - artista]". Rádio iniciada depois de ouvir várias faixas não repete as
   que acabaram de tocar.

### Player, passagem entre faixas e AutoDJ
7. Passagem de 4 s entre dois arquivos locais, com e sem AutoDJ: a faixa seguinte entra um
   pouco depois do que antes (folga de 1,2 s em vez de 1,5 s) e o NVDA fala uma vez só.
8. Um podcast ou transmissão longa (mais de 5 minutos) totalmente carregada, com crossfade: a
   faixa seguinte abre antes, sem fala extra, e pausar ou buscar a descarta.
9. YouTube para YouTube com crossfade: nos últimos 2 minutos a faixa seguinte é localizada em
   segundo plano e a passagem acontece; uma transmissão ao vivo ou um vídeo com capítulo
   escolhido não passa por crossfade.

### Janelas
10. Fila (Ctrl+Shift+Q): Delete, Remover, Alt+Subir e Alt+Descer mantêm a janela aberta, o foco
    e a seleção; Limpar tudo pergunta em português; com a fila vazia os botões ficam
    indisponíveis. Ctrl+Shift+F de outra aba põe o item na fila da playlist que toca.
11. Ctrl+G: a janela não empilha com um segundo Ctrl+G; Enter na lista toca. Ctrl+Shift+H: o
    botão vira "Remover entrada" em "Todas as reproduções" e "Remover do histórico" nas outras.
    Retrospectiva do ano: com mais de um ano de histórico abre a escolha do ano; com um só, abre
    direto.
12. Playlists inteligentes: editar uma regra existente, apagar, abrir pelo submenu e uma regra
    sem resultado (fala o erro e mostra "{nome}: {resumo}" na barra).
13. Editor de tags com vários arquivos: o foco começa em "Aplicar a"; Enter em um campo salva e
    Esc cancela; salvar a faixa que toca retoma do mesmo ponto (pausada se estava pausada).
    Aperte Parar enquanto as tags de uma faixa ainda estão sendo gravadas: ela não deve começar a
    tocar depois.
14. Pergunta com Cancelar (por exemplo ao sair com uma playlist modificada): Sim, Não e Cancelar em
    português, com as letras de atalho certas.
15. Podcasts: abra "Episódios novos" várias vezes seguidas (não deve ler tudo em dobro), cole um
    endereço que não é de podcast (o texto "O endereço não trouxe um feed..." vem em parágrafo
    próprio, antes de "Detalhes:") e exporte um OPML para outro aplicativo.

## Quinta rodada (25/12/2026): pequenos detalhes do player antigo

Vieram do teste do Eduardo com o Rust ao lado do Python. Tudo foi lido no código e coberto por
testes; o que segue precisa de ouvido e de NVDA.

### KeyTube (com conta)
1. Em "Suas playlists e mixes" (ou numa busca), Enter numa playlist ou álbum põe as faixas na
   playlist atual e toca a primeira: o NVDA fala "N itens adicionados à playlist: {nome}."
   (e "1 playlist da busca foi expandida.") e depois "{nome}. Item 1 de M.". Seta para a
   direita na mesma linha entra no nível, sem tocar. Uma playlist da biblioteca (sozinha) abre
   na própria aba. Shift+Enter adiciona sem tocar.
2. Enter num artista, canal ou pasta continua abrindo o nível.

### AutoDJ e passagem entre faixas
3. Com uma música tocando na playlist, "Reproduzir playlist com AutoDJ" abre a aba da sessão e a
   música continua de onde estava, sem voltar ao começo (e fala "Sessão AutoDJ iniciada..."). Com
   um vídeo ou uma música ainda abrindo ela recomeça, como no Python.
4. Com o AutoDJ ligado em Preferências, a faixa seguinte de qualquer playlist entra pelo ponto de
   entrada dela (depois da introdução), não do zero; é assim no Python também. Para uma playlist
   sem isso: Reprodução > AutoDJ desta playlist > desligado, ou desligue o AutoDJ no menu. Depois
   da passagem a música não deve pular de posição.
5. Com crossfade comum (sem AutoDJ) numa faixa que já está nos últimos segundos, a passagem dura só
   o que resta (no mínimo meio segundo) e não corta a música seco.

### Teclas e falas
6. Anterior com a música além dos primeiros segundos fala "Início do item atual.".
7. Ctrl+B (alternar foco entre itens e player) fala "Modo controle do player." e "Modo navegação de itens.".
8. Ctrl+Alt+Shift+Cima e Ctrl+Alt+Shift+Baixo (volume global, com o KeyTune em segundo plano) falam o volume; o timer de sono que pausa fala
   "Pausado."; Espaço numa faixa que acabou fala "Reprodução retomada.".
9. Fechar a última aba abre uma playlist vazia chamada "Playlist 1"; uma aba vazia é descrita como
   "{título}. Nenhuma mídia tocando agora.". Abrir arquivos numa aba sem nome dá a ela o nome dos
   arquivos.
