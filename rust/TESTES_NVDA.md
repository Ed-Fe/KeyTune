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
