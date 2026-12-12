## [Não lançado]

A primeira versão do KeyTune para Android. Ela leva para o celular o player do Windows, com a biblioteca, as playlists, as rádios, os podcasts e o KeyTube, e foi feita para o TalkBack: cada tela segue a ordem do Windows, e o foco não pula quando uma lista muda.

Os recursos do YouTube dependem de como o YouTube funciona por dentro. Quando ele muda, algo pode parar de funcionar. Se acontecer, abra o **Diagnóstico**, em **Preferências > Geral > Sobre**, e atualize o KeyTune quando sair uma versão nova.

### Adicionado

#### Plugins

- **Marketplace de plugins**: em **Preferências > Plugins**, busque e instale pelo catálogo ou importe um arquivo `.ktplugin`. Abra a **Calculadora de tempo de escuta** para experimentar com uma duração e velocidade. O exemplo **Faixa atual** mostra o título e o artista com sua permissão.

#### Biblioteca e playlists

- **Biblioteca**: escolha uma pasta do celular e navegue pelas pastas e pelos arquivos, com busca pelo nome em toda a biblioteca e **Classificar por** nome, data, tipo ou tamanho. Uma pasta toca com ou sem as subpastas, e as playlists M3U dela abrem, mesmo com caminhos do Windows.
- **Playlists**: crie, renomeie, reordene e apague playlists, gravadas em M3U8 como no Windows. **Exportar em M3U8** salva uma ou todas numa pasta, com caminhos relativos, então elas abrem no Windows copiadas junto com as músicas. Cada playlist volta à faixa e à posição em que parou, e **Recomeçar do início** toca do primeiro item.
- **Playlists inteligentes e biblioteca inteligente**: as regras do Windows (favoritas, nota, pasta, tocadas ou não há N dias, limite e ordem), mais **Favoritas**, **Mais bem avaliadas**, **Continuar ouvindo**, **Histórico de reprodução** e a **Retrospectiva do ano**.
- **Histórico de reprodução**: o botão **Histórico** da barra do alto, em toda aba, mostra o que você ouviu e assistiu, do mais recente para o mais antigo, como o histórico do YouTube. Cada item aparece uma vez, separado por dia (**Hoje**, **Ontem**, o dia da semana e depois a data), com o tipo: arquivo local, vídeo do YouTube, YouTube Music, podcast, rádio ou link. As rádios também entram. **Todas as reproduções** e **Mais tocadas** continuam em **Ver**.
- **Abrir com o KeyTune**: áudio, vídeo, playlists e links do YouTube abertos ou compartilhados em outro app tocam direto.

#### Player

- **Reprodução em segundo plano**: a música continua com a tela desligada, com os controles na notificação, na tela de bloqueio, nos fones, no relógio e no carro.
- **Player e Mais opções**: o player abre pelo mini player e reúne velocidade, tom, os quatro modos de repetição do Windows, aleatório, reprodução automática, temporizador, marcadores, repetição A-B, capítulos e letras sincronizadas.
- **Equalizador e efeitos**: os presets e as 10 bandas do Windows, presets próprios, um equalizador para cada playlist, compressor, ReplayGain, normalizar volume, pular silêncio e os efeitos especiais (Áudio 8D, Salão de show e Cinema imersivo).
- **Crossfade e AutoDJ**: o crossfade do Windows, de 0 a 12 segundos, com cada faixa num só player e as músicas do KeyTube baixadas uma vez só (ficam guardadas no aparelho, em até 128 MB), e o AutoDJ, que analisa a fila e faz a transição no ritmo com os perfis **Suave**, **Festa** e **Eletrônica**. **Tocar com AutoDJ** abre uma sessão a partir de uma playlist.
- **Tags e legendas**: edite título, artista, álbum, número e capa de arquivos MP3, FLAC, Ogg e M4A. As legendas dos vídeos da biblioteca são faladas.
- **Teclado físico**: as mesmas teclas do Windows, e `F1` mostra a lista delas.

- **Converter mídia**: converta arquivos locais pelo KeyTune, como no Windows. Dá para mudar o formato do áudio, extrair áudio de vídeos, criar vídeo com capa ou fundo preto e trocar o contêiner de um vídeo. O arquivo original fica intacto.
- **Salvar cópia com os efeitos atuais**: em **Mais opções**, abaixo de **Tom** (ou `Ctrl+Alt+S` no teclado físico), grava uma cópia do arquivo que está tocando com o tom, a velocidade, o equalizador e os outros efeitos ligados, no mesmo formato e na mesma qualidade, como no Windows. A barra **Tom** da caixa começa no tom do player e salva a cópia em outro tom sem mexer nele; dá também para desmarcar efeitos e escolher a pasta. O original não é alterado.
- **Criar e duplicar presets**: nome, pré-amplificação e bandas agora ficam na mesma tela. O preset só é criado ao escolher **Salvar preset**.
- **Busca na Biblioteca**: encontre arquivos pelo nome ou pela pasta, sem precisar acertar os acentos ou a ordem das palavras. Filtre por favoritas, mídias avaliadas ou histórico local.

#### KeyTube

- **Abrir link de mídia**: abra links diretos, listas M3U e páginas de sites compatíveis no Android. O yt-dlp também resolve downloads compatíveis de outros sites e é uma alternativa quando a rota nativa do YouTube falha por rede ou formato.
- **Busca e reprodução**: busca no YouTube Music e no YouTube, sem conta, e toca pelo player do app, inclusive transmissões ao vivo. Um link colado na busca abre direto, e `Ctrl+R` inicia o rádio de uma faixa.
- **Conta do YouTube (opcional)**: com a conta aparecem as recomendações, as suas playlists, as curtidas, o histórico, as inscrições, o Assistir mais tarde e as notificações. Sem ela, a linha **Conectar conta do YouTube** fica no lugar das pastas da conta, nas pastas **YouTube** e **YouTube Music**. Dá para guardar várias contas e trocar entre elas.
- **Canais, comentários e chat ao vivo**: posts, inscrição, comentários com respostas e o chat ao vivo, que fala as mensagens novas. Com a conta, dá para comentar, curtir e escrever no chat.
- **SponsorBlock, detalhes e transcrição**: pula ou só avisa os trechos marcados pela comunidade. Cada vídeo tem detalhes, transcrição e capítulos.
- **Downloads**: `Ctrl+Shift+B` (ou **Baixar**, nas ações de uma faixa) salva o áudio do KeyTube e episódios de podcast em Music/KeyTune. O download continua com o app fechado. Na Biblioteca, **Abrir downloads** mostra as mídias baixadas pelo KeyTune sem precisar escolher uma pasta.

#### Rádios e podcasts

- **Rádios**: as pastas do Windows (favoritas, recentes, mais ouvidas, países, gêneros e idiomas), busca, endereço de stream colado, rádios cadastradas à mão e o envio de uma rádio ao Radio Browser.
- **Podcasts**: assinaturas, episódios novos, continuar ouvindo e os mais ouvidos do país, com busca no diretório da Apple, endereço de feed colado e OPML para importar e exportar.

#### Acessibilidade

- **Avisos falados**: o que o player faz é falado pelo TalkBack, e cada categoria pode ser calada em **Preferências > Acessibilidade**.
- **Sons de aviso**: os sons do Windows para o chat, as notificações, as curtidas, a fila, os downloads, o temporizador, mais itens carregando, as perguntas de confirmação, uma atualização nova e a abertura do app. Cada um tem a sua chave e pode ser trocado por um áudio seu.
- **Locutor**: **Anunciar cada música** fala o nome da faixa no começo dela, baixando a música enquanto fala. A voz sai onde a música sai (o fone Bluetooth, a caixa de som), e no crossfade ela espera a transição acabar.

#### Atualizações e ajuda

- **Opções ao baixar**: escolha áudio ou vídeo, formato ou resolução e pasta antes de colocar um item ou um lote na fila.
- **Nomes dos arquivos baixados**: numere as faixas na ordem da playlist ou personalize o nome dos arquivos com uma prévia no diálogo de download.
- **Ações do mini player**: no TalkBack, use as ações da linha do título para tocar, pausar, passar ou voltar uma faixa e alternar o favorito, quando disponíveis.
- **Faixa de áudio do vídeo local**: escolha uma das faixas compatíveis em **Mais opções**, sem voltar ao início do vídeo.

- **Atualizações**: o app procura sozinho uma versão nova ao abrir, no canal Estável ou Alfa, baixa o APK das releases do GitHub e confere o SHA-256 antes de instalar. A caixa da versão nova mostra cada informação numa linha, e o botão **Histórico de mudanças** abre as notas do Android daquela versão.
- **Textos para ler**: a descrição de um podcast, de um episódio ou de um vídeo, as informações de uma faixa e os outros textos só de leitura abrem com um parágrafo por linha, para o TalkBack ler um de cada vez. Um link no texto abre no navegador: toque duas vezes no parágrafo dele.
- **Manual, Histórico de mudanças, Diagnóstico e Créditos**: ficam em **Preferências > Geral > Sobre**, como na Ajuda do Windows. O **Diagnóstico** confere a internet, o YouTube, as rádios, os podcasts e as letras, e **Copiar relatório** ou **Compartilhar relatório** leva o resultado para quem está ajudando você.
- **Histórico por tópicos**: tanto nas notas da atualização quanto no histórico instalado, toque num tópico para expandir ou recolher. O TalkBack anuncia o estado e lê cada item separadamente.
