## [Não lançado]

### Adicionado

#### Atualizações e ajuda

- **Preferências mais simples**: Rádios e podcasts ficam na mesma categoria. O país dos podcasts pode seguir o das rádios ou ser escolhido à parte. No Windows, perfil, transições e efeitos do AutoDJ ficam em Reprodução, e os logs em Ajuda > Diagnóstico.

- **KeyTune para Android**: as versões estáveis e as alfas que incluem Android trazem o `KeyTune-Android.apk`, o app para celulares com Android 8 ou mais novo, com biblioteca, playlists, rádios, podcasts, KeyTube e equalizador, pensado para o TalkBack. Ele procura atualizações sozinho no canal que você escolher, estável ou alfa, como no Windows. Quem instalou o APK de teste do GitHub precisa desinstalar o KeyTune do celular uma vez para passar para a versão publicada, e os ajustes e as listas desse aparelho são apagados.
- **Canal de atualização alfa**: em **Preferências > Geral**, no grupo **Atualizações**, **Canal de atualização** escolhe entre **Estável**, o padrão, e **Alfa (versões de teste)**. No alfa, o KeyTune oferece também as versões de teste, publicadas quando a plataforma muda, e escolhe a mais nova entre a estável e as alfas com o arquivo certo. Elas podem ter erros, e o KeyTune avisa disso ao trocar de canal. No estável, nada muda: versões de teste nunca são oferecidas.
- **Histórico por tópicos**: na atualização e em **Ajuda > Histórico de mudanças**, abra um tópico na árvore com a seta direita e leia o texto com Tab ou Enter.

#### Downloads

- **Nomes dos arquivos baixados**: numere as faixas na ordem da playlist ou personalize o nome dos arquivos com uma prévia no diálogo de download.

#### KeyTube

- **Conectar a conta pelo navegador do KeyTune (Windows)**: o diálogo **Conectar ao YouTube** ganhou o modo **Entrar pelo navegador do KeyTune**. O KeyTune abre o Chrome, o Brave ou o Edge num perfil separado, em music.youtube.com; você entra na conta e fecha a janela para concluir. Ele guarda só os cookies do YouTube, apaga o perfil e volta para a frente. Funciona no Windows, onde a exportação direta desses navegadores costuma falhar, não precisa de extensão e a conexão dura como a de um `cookies.txt` exportado de uma janela anônima.

#### Rádios e podcasts

- **Podcasts**: `Ctrl+Shift+P` (ou **Exibir > Podcasts por aba**) abre uma aba para buscar podcasts e episódios no diretório gratuito da Apple, ou abrir um feed colando o endereço dele. A lista segue o modelo das rádios online. O início tem as suas assinaturas, os episódios novos delas, o que ficou pela metade, os ouvidos recentemente e os mais populares do seu país. `Ctrl+D` assina ou cancela, `Ctrl+C` copia o endereço, `F5` lê o feed de novo e `Ctrl+Shift+B` baixa os episódios selecionados. O episódio volta de onde parou e aparece em **Continuar ouvindo**. As assinaturas podem ser importadas e exportadas em OPML.
- **Publicar rádio no diretório**: na aba **Rádios online**, **Adicionar rádio ao diretório...** (o botão ao lado de **Adicionar rádio manualmente...**, ou o mesmo item no menu **Ações...**) cadastra a rádio no Radio Browser. O cadastro é público e o KeyTune não consegue desfazê-lo nem editá-lo. Se o endereço já existir, o KeyTune avisa o nome da rádio que já está lá e não envia. Se o diretório recusar, a verificação falhar ou a resposta não chegar depois do envio, ele mostra o que aconteceu e pergunta se você quer voltar ao formulário, com Não marcado. Quando a resposta não chega, procure a rádio antes de tentar de novo.

#### Reprodução e AutoDJ

- **Repetição A-B**: `L` marca o início de um trecho, `L` de novo marca o fim e o trecho passa a repetir, e mais um `L` desliga. `Shift+L` repete do marcador em que a mídia está até o próximo. Enquanto o trecho repete, a próxima faixa não começa, nem o crossfade. Os itens estão em **Reprodução > Capítulos, marcadores e repetição A-B**.
- **Modo locutor**: em **Preferências > Reprodução**, no grupo **Locutor**, uma voz anuncia cada música por cima do começo, com a música abaixando aos poucos. Com crossfade ou AutoDJ, a voz espera a transição acabar. Dá para escolher o motor de fala, a voz, a velocidade e o volume, e ouvir um exemplo.
- **AutoDJ por playlist**: **Reprodução > AutoDJ > AutoDJ desta playlist...** (também em `Shift+F10` sobre a lista) liga ou desliga o AutoDJ só naquela playlist e escolhe o perfil, a duração da transição, os efeitos de DJ e o crossfade dela. O que não for mudado segue as preferências. Ao trocar de aba, o leitor de tela diz o AutoDJ da playlist que tem configuração própria. A escolha volta com o player e vai junto ao salvar a playlist.
- **Capítulos**: `Page Up` e `Page Down` vão ao capítulo anterior e ao próximo em audiolivros M4B, podcasts em MP3 e vídeos, inclusive do YouTube, e `Ctrl+Alt+P` abre a lista de capítulos para ir direto a um. Enquanto a mídia toca, o KeyTune fala o nome de cada capítulo que começa; o aviso tem a própria categoria em **Avisos que falam**.
- **Marcadores**: `Ctrl+M` marca o ponto atual da faixa, `Shift+Page Up` e `Shift+Page Down` andam entre os marcadores e `Ctrl+Alt+M` abre a lista, onde dá para ir, criar, renomear e apagar. Eles ficam gravados para cada arquivo ou link e valem para o mesmo vídeo do YouTube em qualquer link. Os itens estão em **Reprodução > Capítulos, marcadores e repetição A-B**.
- **Letra sincronizada**: quando o LRCLIB tem a letra sincronizada, o painel de letras (`Ctrl+Alt+L`) acompanha a música. **Linha atual** mostra o trecho que está tocando, o cursor do campo da letra vai para ele enquanto o foco está fora do campo, e **Ler a linha atual** (`Alt+L`) faz o leitor de tela falar cada linha quando ela começa. Sem letra sincronizada, o painel mostra a letra simples, como antes.
- **Salvar cópia com os efeitos atuais**: `Ctrl+Alt+S` (ou **Reprodução > Velocidade e tom > Salvar cópia com os efeitos atuais**) grava uma cópia do arquivo que está tocando com o tom, a velocidade, o equalizador e os outros efeitos ligados. O diálogo **Salvar cópia** tem o campo **Tom em semitons** (de -12 a +12, começando no tom do player), para salvar em outro tom sem mexer no player, uma caixa já marcada para cada outro efeito e a escolha da pasta. A cópia mantém o formato, a qualidade, a capa e as tags da original, e o nome diz o que mudou, como `Música (tom +2, 1,25x).mp3`. O original não é alterado. O diálogo abre mesmo sem nenhum efeito ligado, para salvar só com outro tom.

#### Equalizador e efeitos

- **Presets de rádio FM no equalizador**: **Rádio FM** imita o som de uma emissora FM, com a faixa de frequências limitada e a música comprimida para soar alta e constante. **Rádio FM encorpado** é a versão mais suave, com compressão leve que preserva a batida e mais corpo nos graves.
- **Compressor**: a aba do equalizador ganhou o **Compressor**, com **Leve**, **Forte** e **Modo noturno**. Ele vale para todas as abas, inclusive o player rápido, e funciona com o equalizador desligado. O modo noturno sobe as partes quietas sem deixar as altas estourarem.
- **Normalizar volume**: no grupo **Efeitos** da aba do equalizador, deixa mídias gravadas baixo e alto com volume parecido. Vale para todas as abas, inclusive o player rápido, e funciona com o equalizador desligado. Em rádios e outras mídias pela internet, o som pode demorar até cerca de 2 segundos a mais para começar.
- **Pular silêncio**: no mesmo grupo, faz as pausas longas de podcasts e audiolivros passarem a 4 vezes a velocidade, sem cortar nada, então a posição e a retomada continuam certas. Rádios ao vivo e vídeos tocam normal, e o silêncio não é pulado durante um crossfade ou uma mistura do AutoDJ, nem no fim da faixa que vai ter um deles. As duas opções não têm atalho de fábrica; dá para atribuir um em **Configurações > Personalizar teclado**.
- **ReplayGain**: no grupo **Efeitos** da aba do equalizador, **ReplayGain** toca cada arquivo com o ajuste de volume gravado nas tags dele, **Por faixa** ou **Por álbum**. Só o volume da faixa inteira muda, sem mexer na dinâmica. Com a normalização também ligada, o arquivo que tem ReplayGain toca só com ele, e os outros seguem com a normalização, para o volume nunca ser ajustado duas vezes. Vem desligado.
- **Ambientes no equalizador**: novos presets **Rádio AM**, **Telefone**, **Vinil antigo**, **Festa no vizinho** e **Som automotivo**.
- **Efeito especial**: a aba do equalizador ganhou **Áudio 8D** e **Salão de show**, no novo grupo **Efeitos**, junto com o compressor.
- **Dial de presets**: `Ctrl+Alt+.` e `Ctrl+Alt+,` passam ao preset seguinte ou anterior.

#### Biblioteca

- **Editor de tags**: `Ctrl+I` (ou **Arquivo > Editar tags...**, também no menu de contexto das listas) muda o título, o artista, o álbum, o número da faixa e a capa de arquivos MP3, FLAC, Ogg, Opus e M4A. Com o foco numa lista, edita a seleção; no player, a mídia atual. Com vários arquivos, um campo vazio mantém o valor de cada um, e **Numerar as faixas na ordem da lista** numera a seleção. Só o que mudou é gravado. O arquivo que está tocando volta do mesmo ponto depois de gravado.
- **Editar tags (Windows e Android)**: em **Aplicar a**, escolha todas as faixas ou uma só. Marque **Limpar** para remover um campo; deixe vazio para mantê-lo. No Android, abra o campo para editar na própria lista.
- **Retrospectiva do ano**: **Biblioteca > Retrospectiva do ano...** resume o seu ano de música a partir do histórico: faixas e artistas mais ouvidos, tempo de escuta, o mês e o dia favoritos e a primeira faixa do ano.

#### Acessibilidade e atalhos

- **Legendas faladas**: com um filme ou vídeo local, o KeyTune fala cada fala da legenda quando ela aparece. Entram a legenda com o mesmo nome do vídeo (também `nome.pt-BR.srt`), um arquivo escolhido em **Reprodução > Áudio e legendas > Carregar arquivo de legenda...** (SRT, ASS, SSA ou VTT) e a legenda embutida, como a de um MKV. **Reprodução > Áudio e legendas > Escolher legenda...** troca a faixa, inclusive **Nenhuma**. `Ctrl+Alt+G` liga e desliga a leitura. Uma legenda de imagem, como PGS ou VobSub, avisa que não tem texto. Em **Preferências > Reprodução**, **Ler legendas** e **Uma fala nova interrompe a anterior** guardam o padrão. Com os anúncios de acessibilidade desligados, as legendas também ficam mudas. YouTube, rádio e o player rápido ficam de fora.
- **Atalhos em mais campos**: na aba **Rádios online**, **Buscar rádio ou colar endereço** (`Alt+U`) e **Onde buscar** (`Alt+O`); no **KeyTube**, **Buscar ou colar link** (`Alt+U`), **Onde buscar** (`Alt+O`) e **Tipo** (`Alt+T`); no **Equalizador**, **Preset** (`Alt+T`), **Descrição do preset** (`Alt+I`) e, no editor de preset, **Pré-amplificação** (`Alt+P`); em **Preferências > Acessibilidade**, **Ouvir o som** (`Alt+U`), **Escolher um arquivo para o som...** (`Alt+R`) e **Voltar ao som original** (`Alt+V`). No KeyTube, o botão **Atualizar acesso...** passou para `Alt+S`, para não repetir a letra do campo de busca.

#### Outras novidades

- **Surpresas escondidas**: o KeyTune ganhou alguns segredos. Boa caça!

### Alterado

#### Rádios e KeyTube

- **Sons nas listas das rádios**: a aba **Rádios online** agora toca os mesmos sons de aviso do KeyTube ao abrir uma lista, ao voltar à anterior e ao carregar mais itens.
- **Idiomas das rádios numa lista só**: em **Rádios online > Idiomas**, cada idioma aparece uma vez, com o nome no idioma da interface, e abre todas as rádios dele numa lista só. Antes, o mesmo idioma aparecia em vários itens, como "portuguese", "brazilian portuguese" e "português", espalhados por várias páginas. A caixa de detalhes da rádio também mostra o idioma com esses nomes.
- **Esc nas abas de rádios e do KeyTube**: ao abrir a aba de novo depois de fechá-la com `Esc`, a lista volta no mesmo item e, se o foco estava nela, ele volta para a lista. Antes, a seleção voltava ao primeiro item e o foco caía no campo de busca.
- **Rádios e KeyTube**: a caixa **Em**, ao lado do campo de busca, passou a se chamar **Onde buscar**.
- **Pasta YouTube sem conta**: no KeyTube, sem a conta conectada, a pasta **YouTube** mostra só **Conectar conta do YouTube...**, que abre a conexão. Ao conectar, as pastas da conta aparecem no lugar dessa linha. Na pasta **YouTube Music**, sem a conta, a mesma linha fica no lugar de Suas playlists e mixes, Curtidas e Histórico, como no Android. Antes, essas pastas apareciam e cada uma pedia a conta ao ser aberta.

#### Capítulos e letras

- **Ver capítulos da mídia atual**: agora vale para qualquer mídia com capítulos, tem o atalho `Ctrl+Alt+P` e abre a lista numa janela, sem sair do player. Antes, só funcionava com vídeos do YouTube e abria a aba do KeyTube.
- **Busca de letras**: o LRCLIB agora é consultado pelo artista, pelo título e pela duração da faixa, e enfeites de título de vídeo, como *(Official Video)*, ficam de fora. Isso acha a versão certa da música com mais frequência.

#### Biblioteca

- **Histórico de reprodução como o do YouTube**: `Ctrl+Shift+H` abre na nova visão **Recentes**, com uma linha por item e o mais recente no topo. Ouvir de novo leva o item para cima em vez de repetir a linha. Ela substitui **Agrupado por mídia**. A coluna **Quando** diz "hoje", "ontem" ou o dia da semana até uma semana atrás, e a coluna **Tipo**, no lugar de **Origem**, diz se é arquivo local, vídeo do YouTube, YouTube Music, podcast, rádio ou link. Antes, todo vídeo do YouTube aparecia como YouTube Music e os podcasts como mídia remota.
- **Teclas e foco no histórico**: **Adicionar à fila** passou para `Alt+A` e **Remover** para `Alt+M`, porque duas letras se repetiam. Trocar a visão no campo **Ver** não leva mais o foco para a lista, então dá para passar pelas visões com as setas.

### Corrigido

#### KeyTube

- **Busca ao fechar o KeyTube**: fechar a aba apaga a pesquisa, o que foi aberto a partir dela e o texto do campo. Ao abrir de novo, essa busca não volta. As outras listas continuam de onde estavam.
- **Tempo ao apertar T**: em algumas faixas do YouTube o tempo falado ficava em 0:00 com a música já andando. Quando a posição do arquivo não se mexe, o T usa o relógio da reprodução.
- **Avançar uma faixa**: o fim atrasado da faixa que você acabou de deixar não avança mais a playlist outra vez.
- **Abertura das faixas do YouTube Music**: o YouTube.js tinha deixado de abrir as faixas, porque o YouTube passou a pedir uma prova de que não é robô e a cortar o arquivo, e cada faixa esperava de 8 a 9 segundos pelo yt-dlp. Agora ele pede o áudio do mesmo jeito que o yt-dlp e a faixa abre em menos de 1 segundo. O yt-dlp entra quando o YouTube.js não consegue: vídeos com restrição de idade, transmissões agendadas, ou quando o YouTube barrar o YouTube.js ou ele parar de responder. Depois de 3 falhas seguidas, o KeyTune usa só o yt-dlp por 5 minutos, em vez de esperar o YouTube.js falhar a cada faixa. A busca antecipada da próxima faixa também não disputa mais o processador com a faixa que você pediu.
- **Transmissões ao vivo do YouTube**: uma live agora começa em cerca de 1 segundo, também ao reconectar depois de uma queda. Antes ela levava uns 8 segundos, porque sempre passava pelo yt-dlp. Quando o yt-dlp ainda precisa entrar, ele abre a live também depois que o KeyTune trocou de perfil por causa de uma recusa do YouTube; antes, nesse caso, ela falhava dizendo que o yt-dlp não retornou um stream compatível.
- **yt-dlp que demora a responder**: com o KeyTune em inglês ou espanhol, quando o yt-dlp demorava demais para abrir uma faixa do YouTube, ele não tentava de novo e a faixa falhava. Agora ele tenta mais uma vez em qualquer idioma, como já fazia em português.
- **Pular faixa do YouTube Music com crossfade**: com o crossfade na troca manual ligado, pular para uma faixa ainda não carregada podia deixar o KeyTune vários segundos sem trocar o título nem anunciar nada, e era preciso apertar `Home` e `Espaço` para destravar. Agora a faixa entra direto quando ainda precisa ser carregada; com o crossfade em andamento, `Espaço` ou `Home` voltam a seleção para a faixa que continua tocando.

#### Reprodução e AutoDJ

- **Tempo ao trocar de mídia**: ao abrir outro link ou outra faixa, a barra de tempo e o `T` continuavam com a posição e a duração da mídia anterior até a nova começar. Enquanto a nova carrega, a barra diz **Tempo: carregando a mídia.** e o `T` avisa que ela ainda está carregando.
- **Faixa que falha ao tocar**: com o crossfade ligado, uma faixa que falhava ao entrar parava a playlist em vez de pular para a próxima. Agora, ao avançar pela playlist, sozinha ou com **Próxima** e **Anterior**, uma faixa que não chega a tocar, ou que toca menos de 5 segundos e para, é pulada no mesmo sentido, até 5 seguidas. Isso vale também para a faixa que entra no crossfade, antes ou durante a transição, e para um stream que abre e trava esperando a rede. Uma faixa que já tocava havia mais tempo e cai não é pulada: o KeyTune avisa o erro.
- **Anterior no modo aleatório**: **Anterior** saltava para um ponto qualquer da ordem em vez de voltar à faixa que você ouviu antes. Agora volta pelas faixas ouvidas e, na primeira delas, para ali; com **Repetir playlist**, segue para a última faixa da ordem aleatória.

#### Acessibilidade

- **Descrição do editor de presets do equalizador**: ao abrir, o leitor de tela agora lê só a frase de introdução, sem as ajudas e os rótulos das bandas.

#### Letras

- **Letras sem internet**: o painel dizia que a letra não existia quando o problema era a falta de conexão. Agora ele avisa que não conseguiu buscar e tenta de novo quando você reabre o painel.
- **Painel de letras**: `Esc` fecha o painel também com o foco no botão **Copiar letra completa**, e não só no campo da letra.
