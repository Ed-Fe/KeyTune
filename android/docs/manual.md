# Manual do KeyTune para Android

Para instalar o aplicativo e começar a ouvir, consulte o [README](../README.pt-BR.md).

## Biblioteca

### Escolher e organizar uma pasta

Abra **Biblioteca** e escolha uma pasta. O Android pede acesso só a ela. As pastas aparecem antes dos arquivos.

Em **Ações**, ajuste a ordem da lista. O KeyTune guarda as escolhas e também as aplica aos resultados da busca.

- **Classificar por** permite escolher nome, data de modificação, tipo ou tamanho. O Android não oferece a data de criação do Windows.
- **Ordem** alterna entre crescente e decrescente.

### Buscar em toda a biblioteca

Pressione `Ctrl+G` ou use a busca da **Biblioteca**. Digite partes do nome do arquivo ou da pasta, em qualquer ordem e sem se preocupar com acentos.

Em **Ações > Filtro da busca**, escolha só as favoritas, as mídias avaliadas ou as do histórico local. O filtro funciona mesmo com a busca vazia.

### Tocar ou adicionar uma pasta

Você pode tocar a pasta com ou sem subpastas ou adicionar as mídias à fila. Para guardar as faixas, use **Adicionar a uma playlist** ou **Criar playlist com esta pasta**.

- Nas ações da tela, o KeyTune pergunta se deve incluir as subpastas, quando houver.
- Nas ações de uma pasta da lista, as subpastas entram sempre.

Toque uma playlist M3U da pasta ou importe a lista. Se ela tiver caminhos do Windows, como `D:\Música\faixa.mp3`, o KeyTune procura os arquivos na pasta escolhida.

### Abrir arquivos de outro aplicativo

Abra um áudio, vídeo ou arquivo M3U no gerenciador de arquivos ou em outro app e escolha o KeyTune. Da playlist, tocam os itens da biblioteca ou da internet. Uma lista HLS `.m3u8` toca como uma única transmissão.

Se a fila estiver vazia, a reprodução começa direto. Caso contrário, o KeyTune pergunta uma vez. O foco começa em **Tocar agora**, que substitui a fila. Você também pode escolher **Tocar em seguida** ou **Adicionar à fila**.

### Abrir um link

Escolha **Abrir link de mídia** no menu da barra superior ou compartilhe o link com o KeyTune pelo Android. Cole o endereço de um áudio, vídeo, transmissão HLS, lista M3U ou página compatível.

Ao abrir ou compartilhar um link do YouTube, o KeyTube toca o vídeo ou abre a lista da playlist ou do canal.

Para encontrar a mídia de uma página, o KeyTune usa o yt-dlp. No YouTube, tenta primeiro o acesso direto e recorre ao yt-dlp em caso de falha de rede ou formato. As restrições de acesso e de conta continuam valendo.

## Playlists

### Abrir e retomar uma playlist

A aba **Playlists** reúne **Minhas playlists**, **Playlists inteligentes** e **Biblioteca inteligente**. Toque no nome para abrir a lista.

As ações começam com **Tocar**, **Tocar em ordem aleatória** e **Adicionar à fila**. Depois vêm os comandos próprios da lista. Quando disponível, **Apagar** fica por último.

- Em uma playlist salva, **Tocar** retoma a faixa e a posição em que você parou. Tocar nessa mesma faixa também retoma a posição.
- **Recomeçar do início**, logo depois de **Tocar**, volta à primeira faixa. Quando a lista termina, a próxima reprodução também começa do início.

### Organizar e exportar playlists

Na aba, crie, renomeie ou apague playlists. Dentro de uma lista, mude a ordem das faixas ou remova itens. Se usar **Apagar** no fim das ações da própria playlist, você volta à aba com o foco na lista vizinha.

O KeyTune grava as listas em M3U8, como no Windows.

- **Exportar em M3U8** salva uma lista no aparelho. Informe o nome no seletor do Android.
- **Exportar todas em M3U8**, nas ações da aba, salva todas na pasta escolhida. Se um nome já existir, o KeyTune acrescenta um número e preserva o arquivo anterior.

Para abrir a playlist no Windows, copie também as músicas e mantenha as pastas na mesma disposição. Os caminhos são relativos à pasta da playlist, como `../Rock/faixa.mp3`.

### Criar uma playlist inteligente

Em **Playlists inteligentes**, crie uma lista e escolha as regras. O KeyTune guarda as regras e refaz a lista sempre que você a abre.

- Escolha favoritas, nota mínima ou pasta. Você pode excluir mídias da internet.
- Inclua faixas que não tocam há certo número de dias, que tocaram um mínimo de vezes ou que nunca tocaram.
- Defina a ordem e o limite de itens.

Você pode editar, apagar ou tocar a lista, inclusive em ordem aleatória.

### Consultar o histórico

Pressione `Ctrl+Shift+H` ou toque em **Histórico** na barra superior de qualquer aba, entre **KeyTube** e **Preferências**. Outro caminho é **Playlists > Biblioteca inteligente > Histórico de reprodução**.

Um item entra no histórico depois de 20 segundos ou um quarto da duração, o que vier primeiro. Para rádios, são 20 segundos.

Em **Recentes**, cada item aparece uma vez. Ouvir de novo leva o item ao topo. A linha informa artista, horário, número de reproduções se houver mais de uma e tipo de mídia (arquivo local, YouTube, YouTube Music, podcast, rádio ou link).

Navegue pelos títulos do TalkBack para mudar de dia. Depois de **Hoje** e **Ontem**, vêm os dias da semana até uma semana atrás e, depois, as datas. Toque em um item para ouvir a partir dele.

- Em **Ver**, escolha **Todas as reproduções** para ver cada vez que um item tocou, também por dia, ou **Mais tocadas** para comparar frequências.
- **Remover do histórico** exclui todas as reproduções do item. Em **Todas as reproduções**, **Remover entrada** exclui só aquela.
- As ações da tela incluem **Retrospectiva do ano** e **Apagar o histórico**.

## Player

### Controlar a reprodução

Toque no mini player ou na notificação. O título reúne os dados da mídia atual. Nas ações desse título, o TalkBack oferece tocar, pausar, mudar de faixa, voltar, avançar e criar um marcador.

Use a barra de posição ou os botões de faixa anterior, reprodução e pausa e próxima faixa. A tela também dá acesso aos atalhos do YouTube, à fila e a **Mais opções**.

O serviço de mídia do Media3 continua tocando fora do app e com a tela desligada. Controle a reprodução pela notificação, tela de bloqueio, fones, relógio ou carro.

### Escolher uma ação

Na fila, nas playlists, na biblioteca, no KeyTube e nos episódios, abra as ações do item para tocar, tocar em seguida, adicionar à fila ou a uma playlist e consultar informações.

Em **Mais opções**, cada linha mostra o valor atual abaixo do nome. O tempo restante do temporizador muda a cada minuto.

- **Reprodução** reúne velocidade, tom, cópia com efeitos, repetição, aleatório, reprodução automática, salto de silêncio, temporizador, equalizador e AutoDJ.
- **Mídia atual** reúne marcadores, repetição A-B, capítulos disponíveis, playlists, **Favorito**, **Avaliação** e informações. Outras ações dependem da mídia.

A velocidade vai de 0,25x a 3x em passos de 0,25. O tom vai de −12 a +12 semitons e pode voltar ao original.

### Compartilhar um endereço

Use `Ctrl+Shift+C` ou **Copiar link**. O atalho confirma “Link da mídia atual copiado.” Para enviar o endereço a outro app, use **Compartilhar** e escolha o destino na janela do Android.

O link é o endereço do episódio, do stream de rádio ou do vídeo (`music.youtube.com/watch?v=`, como nas playlists M3U). Nas rádios, use **Copiar o endereço do stream**. Arquivos locais não têm link.

### Repetir uma faixa ou parar no fim

Pressione `R` no player ou abra **Mais opções**. Os modos seguem a ordem do Windows.

- **Repetição desligada**
- **Repetir faixa atual**
- **Repetir playlist**
- **Tocar apenas esta faixa** interrompe a reprodução no fim e anuncia “Faixa finalizada.”

Se desligar **Reprodução automática** em **Mais opções** ou **Preferências > Reprodução**, o item escolhido toca até o fim e para, exceto se estiver repetindo a faixa atual.

Cada playlist salva guarda a repetição e o aleatório que você escolher enquanto ela toca. Durante uma sessão AutoDJ, não há repetição. O modo escolhido vale ao encerrar a sessão.

Em **Preferências > Reprodução > Listas novas**, defina **Ordem aleatória em listas novas** e **Repetição em listas novas**. Ambas começam desligadas. Pastas, álbuns, buscas, podcasts, listas do KeyTube e arquivos abertos usam esses padrões, sem herdar os da lista anterior.

### Marcar e repetir um trecho

Pressione `Ctrl+M` ou use **Mais opções > Mídia atual** para criar um marcador no ponto atual. Você pode ir ao anterior ou ao próximo, renomear e apagar marcadores.

Para repetir um trecho, marque o início e o fim em **Repetição A-B** ou escolha **Repetir o trecho entre os marcadores**.

### Programar uma pausa

Pressione `Ctrl+Shift+D` ou abra **Mais opções > Temporizador**. Escolha 5, 10, 15, 30, 45, 60, 90 ou 120 minutos, digite de 1 a 720 minutos ou escolha o fim da faixa atual.

O KeyTune avisa quando faltam 5 minutos e quando falta 1. Ao terminar, pausa a reprodução para você retomar do mesmo ponto.

### Acompanhar a letra

Pressione `Ctrl+Alt+L` ou escolha **Mais opções > Letra da música**. O KeyTune procura primeiro no LRCLIB, com preferência pela letra sincronizada, e depois no YouTube Music. A letra muda com a faixa. Rádios e transmissões ao vivo ficam de fora.

- Na letra sincronizada, a linha atual fica marcada. Toque em uma linha para ir ao trecho.
- Ative **Ler a linha atual** para o TalkBack ler cada linha quando ela começar. A leitura só acontece com a tela da letra aberta e o KeyTune na frente: com a tela bloqueada ou em outra tela, ela para.
- Nas ações, use **Copiar letra completa** ou **Buscar a letra de novo**.

### Mostrar o vídeo e escolher o áudio

Pressione `Ctrl+Alt+V` ou ative **Preferências > Reprodução > Mostrar o vídeo** para ver a imagem dos vídeos da biblioteca e do KeyTube. A opção começa desligada.

Em um vídeo local com várias faixas, escolha **Mais opções > Faixa de áudio** para trocar de faixa sem reiniciar o vídeo.

## Downloads

### Escolher formato e destino

Pressione `Ctrl+Shift+B` ou use **Baixar** nas ações do item ou em **Mais opções**. Para uma lista, escolha **Baixar tudo**.

- Para áudio, escolha o original, M4A (AAC), MP3 de 128 a 320 kbps ou FLAC. Quando houver conversão, a taxa de amostragem pode ser a original, 44.100 ou 48.000 Hz. Episódios de podcast só oferecem áudio.
- Para vídeos do KeyTube, escolha a melhor qualidade disponível ou uma resolução de 144p a 2160p. O KeyTune avisa se usar outra resolução.
- Outros sites compatíveis oferecem as mesmas opções de áudio, vídeo e pasta quando há streams diretos compatíveis. Listas HLS e DASH não podem ser salvas como arquivos de mídia.

O áudio vai para `Music/KeyTune` e o vídeo para `Download/KeyTune`. No Android 8 e 9, o padrão é a pasta do app. Escolher outra pasta no seletor do Android não muda a pasta da biblioteca.

### Dar nome aos arquivos

**Baixar tudo** cria uma subpasta com o nome da lista. Ao baixar a playlist inteira, **Numerar na ordem da playlist** já vem marcada e inclui a posição original no nome.

Em **Personalizar nome do arquivo**, use **Inserir campo** ou digite um modelo como `{número} - {título}`. Confira a prévia antes de baixar. O formato final define a extensão.

### Baixar de novo as que falharam

Quando algum download falha, o KeyTune guarda o item e o motivo, mesmo se você fechar o app. Para tentar de novo:

1. Abra a playlist, o álbum ou o podcast e escolha **Ações > Baixar as que falharam**. O número entre parênteses diz quantas são. Para ver as de todas as listas, use **Biblioteca > Abrir downloads > Ações**.
2. Desmarque o que não quiser baixar agora.
3. Escolha **Baixar marcadas**.

Cada item vai para a mesma pasta, com o mesmo número e as mesmas opções de antes. O que baixar sai da lista, e a opção some quando não sobrar nenhuma falha. Se o vídeo não estiver mais disponível no YouTube, deixe só ele marcado e use **Tirar da lista**.

### Acompanhar ou cancelar

O **Baixar tudo** abre a tela **Andamento dos downloads**, com uma linha por música: na fila, a etapa e a porcentagem, "Download concluído" ou "Download não concluído" com o motivo. Toque em uma música na fila para cancelar, ou em uma que falhou para baixar de novo. Se fechar a tela, volte a ela pela notificação do download.

Durante o download, o KeyTune fala cada etapa: a preparação, 25, 50 e 75% e a extração ou conversão do áudio. Em **Baixar tudo**, ele também diz qual é o item, como "Baixando 3 de 20", e o nome. Num download curto, algumas porcentagens podem não ser faladas.

Para consultar na hora, toque na barra do download, acima do player: o TalkBack lê a etapa e a porcentagem. Se preferir ouvir só o resultado, desligue **Etapas e porcentagem do download** em **Preferências > Acessibilidade > Avisos falados**.

Volte à ação do item na fila para consultar o andamento ou cancelar. Se permitir notificações, você também verá o progresso e o botão de cancelar na notificação. O download funciona mesmo sem essa permissão e continua com o app fechado.

**Biblioteca > Abrir downloads** lista os arquivos concluídos mesmo sem uma pasta de biblioteca escolhida. Em **Ações > Opções de download**, ajuste os padrões e escolha se quer abrir a caixa a cada faixa. Lotes sempre pedem confirmação.

## Editar tags

Pressione `Ctrl+I` ou escolha **Editar tags** nas ações da faixa da biblioteca ou em **Mais opções** no player. Para várias faixas, use **Editar tags desta pasta** ou **Editar tags da playlist**.

1. Em **Aplicar a**, escolha uma faixa ou todas.
2. Abra o campo de título, artista, álbum ou número da faixa (por exemplo, `3` ou `3/12`) na própria lista.
3. Para a capa, mantenha a imagem, remova-a ou escolha um JPEG ou PNG de até 10 MB.

Em arquivos MP3, FLAC, Ogg (.ogg ou .oga), M4A, M4B e MP4, campos com valores diferentes aparecem vazios. Deixe o campo vazio para preservar cada valor ou use a opção de limpar o campo para removê-lo. **Numerar as faixas na ordem da lista** segue a ordem da seleção.

Se a pasta tiver acesso só de leitura, escolha a mesma pasta de novo uma vez para permitir a gravação. O KeyTune edita e confere uma cópia no app antes de gravá-la sobre o original. Se a gravação falhar, tenta restaurar o original. A faixa em reprodução volta ao mesmo ponto.

## Converter mídia local

Pressione `Ctrl+Shift+K` na linha com foco ou na mídia atual. Também dá para usar **Converter mídia** nas ações de um item local ou em **Mais opções**. Para converter uma pasta da biblioteca sem as subpastas, escolha **Ações > Converter arquivos desta pasta**.

- **Áudio para outro formato de áudio** e **Vídeo para áudio** oferecem MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC e WAV.
- Para formatos com perdas, escolha 128, 192, 256 ou 320 kbps. A taxa de amostragem pode ser a original, 44.100 ou 48.000 Hz. Opus sempre usa 48.000 Hz.
- **Áudio para vídeo** cria MP4, MKV ou WebM em 480p, 720p ou 1080p com a capa do áudio ou, na falta dela, um fundo preto.
- **Vídeo para outro formato de vídeo** oferece MP4, MKV, WebM, AVI e MOV. Faixas compatíveis são copiadas sem recodificação. Só MKV mantém as legendas.

Escolha **Mesma pasta do arquivo original** ou **Outra pasta**. Se o Android pedir, autorize a pasta no seletor. A conversão preserva o original e não substitui arquivos existentes.

Volte à tela de conversão para consultar quantos arquivos terminaram, quais falharam ou usar **Cancelar**.

## Salvar uma cópia com efeitos

Pressione `Ctrl+Alt+S` ou escolha **Mais opções > Reprodução > Salvar cópia com os efeitos atuais**, logo abaixo de **Tom**. O comando usa o arquivo local que está tocando. Para mídia da internet, baixe o arquivo primeiro.

1. Em **Salvar cópia**, ajuste **Tom** entre −12 e +12 semitons. A barra começa no tom do player e o centro corresponde ao original. Mudar o tom da cópia não altera a reprodução.
2. Desmarque os efeitos que quiser excluir. Cada efeito ativo vem marcado com seu valor, como velocidade de 1,25x ou equalizador Rock.
3. Confira **Escolher pasta de saída**. O destino é a pasta do original, se permitir gravação, ou a última escolhida. Toque no botão para escolher outra no seletor do sistema.
4. Toque em **Salvar**.

A cópia pode incluir velocidade, equalizador, efeito especial, normalização, compressor e ReplayGain. Mesmo sem efeitos ativos, você pode mudar só o tom. Crossfade, AutoDJ, salto de silêncio e volume ficam de fora.

O KeyTune preserva o original e procura manter formato, qualidade, capa e tags. O nome e o título indicam as mudanças, como `Música (tom +2, 1,25x).mp3`.

Acompanhe o progresso na linha de **Mais opções**. Toque nela ou pressione `Ctrl+Alt+S` outra vez para ver a opção de cancelar.

## Equalizador e efeitos

### Criar ou alterar um preset

Pressione `Ctrl+Shift+E` ou escolha **Equalizador** na barra superior, antes de **KeyTube** e **Preferências**. O botão fica disponível em todas as abas, mesmo dentro de pastas. O lado esquerdo da barra é reservado a **Voltar** quando há uma tela anterior.

Ao lado de **Preset ativo**, abra **Ações**.

- Para um preset próprio, escolha **Novo…**, **Editar…**, **Duplicar…** ou **Excluir**.
- Para um preset embutido, escolha **Novo…** ou **Salvar cópia…**. O original não muda.

O editor reúne nome, pré-amplificação e as 10 bandas do Windows. Cada gesto ajusta meio decibel. Só **Salvar preset** cria o preset. **Cancelar** e **Voltar** descartam as mudanças.

### Usar um preset em uma playlist

Escolha **Equalizador desta playlist** ou abra o equalizador enquanto ela toca. Ative **Usar um equalizador só para esta playlist**.

Ao abrir pela playlist, o título inclui o nome da lista. Se ela seguir o equalizador geral, aparece só a chave com o preset geral ou a indicação de que está desligado. Ative a chave para ver os controles de ligar, preset, bandas e efeitos.

O ajuste vale enquanto toca um item da lista. Fica no aparelho, fora do arquivo M3U8. Desligue a chave para voltar ao equalizador geral.

### Ajustar o som

As curvas e filtros seguem os do Windows, inclusive rádio FM e AM, telefone, vinil, festa no vizinho e som automotivo. O preset de 8 bits não está disponível.

Em **Efeitos**, escolha os ajustes de áudio.

- **Compressor** pode ficar desligado ou usar compressão leve, forte ou noturna.
- **ReplayGain** usa as tags por faixa ou álbum. **Normalizar volume** não aplica outro ajuste quando o ReplayGain já ajusta a faixa.
- **Pular silêncio** reduz as pausas.
- **Efeito especial** oferece **Áudio 8D**, **Salão de show** e **Cinema imersivo**.

No Android 9 ou posterior, o processador de dinâmica do sistema reproduz a curva em 30 bandas, com compressor e limitador no fim. Em versões anteriores, vale o equalizador do aparelho, em geral com cinco bandas, sem compressor nem ReplayGain.

Os efeitos especiais, a normalização e os presets que misturam os canais em mono ou acrescentam eco (rádio AM, telefone e festa no vizinho) funcionam no próprio app em todas as versões. A saída continua estéreo.

## Transições e AutoDJ

### Definir o avanço e o crossfade

Abra **Preferências > Reprodução > Avanço e transição entre faixas**.

- **Passo de busca** vai de 1 a 120 segundos. O padrão é 5.
- **Crossfade** sobrepõe as faixas por até 12 segundos. O padrão é 0, desligado.
- **Aplicar crossfade ao trocar de faixa manualmente** começa desligado.

Na curva do Windows, a faixa que entra quase não se ouve no primeiro terço. No meio, as duas ficam perto de −9 dB. No último terço, a que sai já sumiu.

Não há crossfade em rádios, transmissões ao vivo, repetição de uma faixa ou A-B e com o temporizador no fim da faixa.

Cada faixa usa um único player do começo ao fim. Para evitar baixar a mesma música do KeyTube duas vezes, o KeyTune guarda até 128 MB no aparelho. O Android pode limpar esse cache.

Ao pausar ou parar, o volume baixa em 180 ms. Durante o crossfade, as duas faixas baixam juntas. A pausa suspende a transição e, ao retomar, as duas continuam do mesmo ponto, sem aumento gradual.

### Misturar músicas no ritmo

Em **Preferências > AutoDJ**, ative **Usar AutoDJ** para ver o perfil, a duração e os efeitos de DJ. Escolha **Suave**, **Festa** ou **Eletrônica**, uma transição de 8, 16 ou 32 batidas e, se quiser, um efeito curto no começo.

O AutoDJ analisa batidas, frases musicais, tom, energia e volume da fila. Escolhe entre as seis faixas seguintes e começa a próxima em uma frase, alinhando o compasso e o andamento com a anterior. Cada perfil tem sua curva de transição.

- No modo aleatório, o AutoDJ só faz a transição e mantém a ordem.
- A análise fica no aparelho. Para músicas da internet, inclusive do KeyTube, o Android precisa considerar a conexão sem limite de dados.
- No Android, o AutoDJ não detecta vocais.

Em **AutoDJ desta playlist**, ajuste essas opções e o crossfade para uma lista. A linha `#KEYTUNE-AUTODJ` do M3U8 guarda os ajustes, como no Windows.

### Preparar uma sessão

Escolha **Tocar com AutoDJ** em uma playlist. A lista fica intacta e o AutoDJ põe a próxima faixa escolhida na fila.

Em **Mais opções > Sessão AutoDJ**, acompanhe a análise, as faixas preparadas e a próxima transição. A tela mostra batidas, andamentos e ajustes de volume. O aviso “Vocais protegidos.” depende de dados de voz que a análise do Android não gera.

Use **Trocar a próxima** ou **Recalcular a sequência** para mudar a seleção. Também dá para pausar ou retomar a preparação e escolher **Encerrar a sessão**.

## KeyTube

### Buscar ou colar um link

Pressione `Ctrl+Shift+Y` ou toque em **KeyTube** na barra superior. A busca e a reprodução de conteúdo público funcionam sem conta.

1. Digite em **Buscar ou colar link**.
2. Em **Onde buscar**, escolha **YouTube Music** ou **YouTube**.
3. Escolha o **Tipo** de resultado.
4. Toque em **Buscar**.

No YouTube Music, procure músicas, vídeos, álbuns, artistas ou playlists. No YouTube, procure vídeos, canais e playlists ou use **Ao vivo** só para transmissões ao vivo. Elas aparecem identificadas na busca e tocam por HLS.

Um link abre direto o vídeo, canal, mix ou playlist. Se o endereço incluir vídeo e playlist, a playlist tem prioridade.

Álbuns e playlists abrem em listas próprias. Toque em ordem ou no aleatório, adicione à fila ou a uma playlist do KeyTune. As listas M3U usam `music.youtube.com/watch?v=`, como no Windows, e funcionam nos dois sistemas.

O player mantém fila, marcadores, retomada, temporizador e equalizador. Para iniciar uma rádio, pressione `Ctrl+R` ou escolha **Mais opções > Iniciar rádio desta faixa**.

### Explorar o início

Sem conta, **Conectar conta do YouTube** ocupa o lugar das pastas pessoais nos grupos **YouTube** e **YouTube Music**. Ao voltar do login, as pastas aparecem nessa posição.

- **YouTube** reúne **Recomendados do YouTube**, **Assistir mais tarde**, **Vídeos curtidos do YouTube** e **Histórico do YouTube**.
- No mesmo grupo ficam **Vídeos das inscrições**, **Canais inscritos**, **Shorts** e **Notificações**.
- **YouTube Music** inclui **Para você no YouTube Music**, com recomendações por seção. Com a conta, aparecem **Suas playlists e mixes**, **Curtidas** e **Histórico do YouTube Music**.
- Em **Em alta**, consulte a lista global ou escolha um país por continente. Para explorar por estilo, abra **Moods e gêneros**.

Use **Voltar** para subir um nível e devolver o foco à pasta de origem. As pastas **Notificações** e **Posts** também têm **Pasta acima** e os sons de entrada e saída.

### Conectar uma conta

1. Toque em **Conectar conta** à direita na barra superior.
2. Entre na página do Google dentro do app.
3. Se a tela não fechar ao chegar a uma página do YouTube, toque em **Concluir login**. O KeyTune salva a sessão ou avisa se ela ainda estiver incompleta.

O botão da conta passa a mostrar o nome. No menu, use **Adicionar outra conta**, **Trocar de conta** ou **Desconectar conta**. Desconectar remove a conta ativa e preserva as demais. Ao remover a última, o KeyTune apaga a sessão e a chave.

A senha fica na página do Google. O KeyTune guarda os cookies da sessão fora do backup, cifrados com uma chave do Android Keystore, e limpa o navegador interno.

O pedido de áudio começa sem conta. Se o YouTube pedir confirmação de que você não é um robô, o KeyTune pode tentar de novo com a sessão, enviada só ao domínio `youtube.com`.

Se a sessão vencer, o conteúdo público continua disponível. Use **Entrar de novo** na lista que falhou ou no menu da conta.

### Curtir e guardar vídeos

Abaixo dos controles do player ficam **Curtir** (com conta), **Comentários**, **Descrição** e **Compartilhar**. A descrição abre para leitura sem interromper a música ou o vídeo.

Com a conta conectada, abra **Mais opções** para avaliar ou guardar a mídia.

- `Ctrl+L` corresponde a **Curtir no YouTube Music**. `Ctrl+Shift+L` marca que você não gostou e passa à próxima faixa. Veja também **Outras avaliações no YouTube Music**.
- `Ctrl+Shift+A` abre **Adicionar à playlist do YouTube Music**. Na sua playlist, use **Remover da playlist do YouTube Music**.
- Nas ações do vídeo, escolha **Salvar em Assistir mais tarde**. Na lista, use **Tirar de Assistir mais tarde**.

Sem conta, os atalhos de avaliação explicam por que a ação não está disponível.

### Consultar detalhes e capítulos

Nas ações de um vídeo ou em **Mais opções** no player, escolha o que quer consultar.

- **Ver detalhes** mostra canal, inscritos, duração, visualizações, curtidas, data e descrição. Use **Ir para o canal** para abri-lo.
- **Ver transcrição** mostra o tempo de cada fala.
- **Ver capítulos** permite tocar a partir de um capítulo.

### Navegar por canais e posts

Antes dos vídeos, o canal oferece **Buscar neste canal…**, **Inscrição e notificações do canal…**, **Sobre o canal** e **Posts**. Com a conta, assine o canal, cancele a inscrição ou escolha os avisos do sino.

Toque no post para abrir os comentários. Nas ações, use **Ler o post inteiro** ou **Tocar o vídeo do post**.

### Ler comentários e participar do chat

Pressione `Ctrl+Shift+M` ou escolha **Comentários** nas ações do vídeo ou em **Mais opções**. Abra as respostas e ordene pelos principais ou mais recentes.

Com a conta, escolha **Escrever um comentário…**. Você também pode responder, curtir e editar ou apagar seus próprios comentários.

Durante uma transmissão, **Ver o chat ao vivo** acompanha a conversa. Você pode parar a leitura das mensagens novas. Com a conta, aparece **Enviar uma mensagem…** ou o motivo de não poder escrever.

### Receber notificações

Em **Preferências > KeyTube > Avisar das notificações novas**, escolha nunca ou a cada 5, 15, 30 ou 60 minutos. Com o player aberto, você recebe um aviso falado e uma notificação do Android que abre a lista.

Em **Notificações**, os itens não lidos são identificados. Toque para reproduzir o vídeo ou use **Marcar como lida** e **Ocultar esta notificação**.

### Ajustar o conteúdo do KeyTube

Abra **Preferências > KeyTube**.

- `A` no player alterna **Tocar faixas relacionadas ao fim da playlist**. A rádio do YouTube Music da última faixa entra na fila.
- Em **Idioma e região**, defina **Idioma do conteúdo** e **Região do conteúdo** para buscas, tendências e recomendações.
- Em **Áudio dos vídeos dublados**, use a faixa que o YouTube enviar, a original ou um idioma específico.
- Para registrar reproduções na conta, ative **Salvar o que ouvi e assisti no histórico do YouTube**.

### Pular ou marcar trechos com o SponsorBlock

Em **Preferências > KeyTube > SponsorBlock**, use **Pular trechos marcados pela comunidade SponsorBlock** para pular ou só anunciar patrocínios, autopromoções, pedidos de interação, vinhetas e outras categorias.

Pressione `Ctrl+J` para pular e `Ctrl+Shift+J` para desfazer. Ative **Ajudar o SponsorBlock: enviar trechos novos e votar** para marcar, enviar e avaliar trechos. Consulte os outros atalhos com `F1`.

## Rádios e podcasts

### Encontrar uma rádio

Pressione `Ctrl+Shift+N` ou abra **Rádios**. Explore favoritas, recentes, mais ouvidas do país e do mundo, gêneros e idiomas. Em **Países**, cada país tem as mais ouvidas, os estados e a lista em ordem alfabética.

Escolha **Onde buscar** ou cole o endereço do stream na busca. Você também pode cadastrar uma rádio manualmente ou enviá-la ao diretório Radio Browser.

Se a estação informar a música, a notificação mostra as duas. O aviso de troca de faixa anuncia a estação e a música, ou o locutor faz o anúncio quando está ligado. Pressione `S` para ouvir “Tocando na rádio” e o nome da música.

Se uma rádio ou transmissão ao vivo do YouTube cair, você ouve “A conexão com a transmissão ao vivo foi perdida. Reconectando.” O KeyTune tenta de novo depois de 2, 5 e 10 segundos antes de informar o erro.

### Encontrar um podcast

Pressione `Ctrl+Shift+P` ou abra **Podcasts**. Busque por podcast ou episódio, cole o endereço de um feed ou importe assinaturas em OPML. Também dá para exportá-las nesse formato.

O início reúne assinaturas, episódios novos, os que ficaram pela metade, os ouvidos recentemente e os mais ouvidos do país. Em **Países**, consulte os mais ouvidos de cada país da lista do Windows.

### Escolher o país

Em **Preferências > Rádios e podcasts**, ajuste os dois catálogos.

- **País das rádios** segue o aparelho de início. Também dá para mudar pelas ações de um país em **Países** nas rádios.
- **País dos podcasts** vale para a busca e os mais ouvidos. O padrão **Seguir as rádios online** usa o país das rádios.

## Plugins

Abra **Preferências > Plugins**. Em **Catálogo de plugins**, use **Buscar no catálogo** para procurar por nome, autor ou palavra-chave. Deixe a busca vazia para listar todos os plugins disponíveis para Android.

1. Escolha **Baixar plugin** no catálogo ou **Instalar arquivo .ktplugin** para usar um arquivo do aparelho.
2. Confira os dados e as permissões solicitadas antes de escolher **Instalar plugin**.
3. Em **Plugins instalados**, escolha o plugin e use **Abrir plugin**.

A instalação não executa o plugin nem concede permissões. Se ele precisar consultar a faixa atual, o KeyTune pede autorização ao abrir.

## Acessibilidade

### Navegar pelas listas

Quando há busca, ela vem primeiro. Depois vêm o título da lista, que o TalkBack reconhece como cabeçalho, e o botão da tela. Se houver um só comando, o botão diz seu nome. Se houver vários, **Ações** abre o menu.

Pastas e resultados abrem na mesma lista. O gesto de voltar retorna à lista anterior.

Na biblioteca, nas playlists comuns e inteligentes e na fila, a linha informa o que está tocando e os marcadores da mídia, por exemplo, “Tocando. Favorito, 5 estrelas. MP3”. A indicação muda sem tirar o foco.

### Localizar um item na lista atual

Em listas sem campo de busca, pressione `Ctrl+F` ou escolha **Localizar…** nas ações, antes de **Apagar**. Isso vale para playlists, fila, episódios, listas do KeyTube, playlists inteligentes e pastas da biblioteca.

A partir do item atual, o foco vai ao primeiro nome ou detalhe que contém o texto. Maiúsculas e acentos não fazem diferença. Se a busca por “rock” falhar, por exemplo, você ouve “Nenhum item corresponde a ‘rock’.”

Pressione `F3` ou use **Localizar o próximo** para continuar. `Shift+F3` volta ao anterior. Ao chegar ao fim, a busca recomeça no início.

### Ler textos e abrir links

Descrições de podcasts, episódios e vídeos, informações de faixa, **Sobre o canal** e outros textos de leitura abrem com um parágrafo por linha. O TalkBack lê um de cada vez.

Os links aparecem sublinhados e na lista de links do TalkBack. Toque duas vezes no parágrafo para abrir o link no navegador. Se houver vários, escolha qual abrir.

### Escolher os avisos falados

Abra **Preferências > Acessibilidade > Avisos falados**. Com **Ativar anúncios de acessibilidade** ligado, escolha as categorias que quer ouvir.

- Reprodução, troca de faixa, velocidade, modos e progresso.
- Confirmações, erros e capítulos.
- Chat, notificações, etapas e fim dos downloads e temporizador.

### Trocar os sons de aviso

Em **Preferências > Acessibilidade > Sons de aviso**, ajuste o volume e escolha quais sons do Windows usar.

- Abertura do KeyTune, perguntas de confirmação e atualizações disponíveis.
- Mensagens e fim do chat, notificações, curtidas, sucesso e falha.
- Navegação em pastas, carregamento de mais itens, fila, trechos pulados, downloads e temporizador.

Nas ações de um som, use **Escolher um arquivo para o som…** para selecionar um áudio de até 5 segundos e 5 MB. Para desfazer, escolha **Voltar ao som original**.

### Ouvir o locutor

Em **Preferências > Acessibilidade > Locutor**, ative **Modo locutor: anunciar cada música por cima do começo**. Escolha voz, velocidade e volume.

O locutor anuncia o nome da faixa no começo, como em “Você está ouvindo… na KeyTune FM”. A música baixa enquanto ele fala. A voz sai pelo mesmo fone Bluetooth ou alto-falante da música. Com crossfade, o locutor espera a transição terminar.

### Ouvir as legendas de um vídeo

Pressione `Ctrl+Alt+G` ou use **Preferências > Reprodução > Ler legendas**. A leitura começa ativada. Em vídeos da biblioteca, o KeyTune fala cada legenda na hora em que aparece.

Use uma legenda embutida ou coloque um arquivo `.srt`, `.vtt`, `.ass` ou `.ssa` na mesma pasta e com o mesmo nome do vídeo, como `filme.mkv` e `filme.srt`.

## Teclado físico

Pressione `F1` ou abra **Preferências > Teclado físico** para consultar a lista de atalhos. As teclas sem modificadores, salvo `F1` e `F3`, valem no player.

| Atalho | Ação |
| --- | --- |
| `Setas esquerda e direita` | Voltar e avançar sem anúncio |
| `Setas para cima e para baixo` | Mudar o volume sem anúncio |
| `T` | Ouvir o tempo |
| `V` | Ouvir o volume |
| `S` | Ouvir o status |
| `Ctrl+Page Up` / `Ctrl+Page Down` | Faixa anterior ou próxima |
| `Page Up` / `Page Down` | Capítulo anterior ou próximo |
| `Ctrl+Alt+P` | Listar capítulos |
| `Ctrl+M` / `Ctrl+Alt+M` | Criar ou listar marcadores |
| `Shift+Page Up` / `Shift+Page Down` | Marcador anterior ou próximo |
| `L` / `Shift+L` | Marcar o trecho A-B ou repetir entre marcadores |
| `Ctrl+Shift+D` | Abrir o temporizador |
| `Ctrl+G` | Buscar na biblioteca |
| `Ctrl+Shift+H` | Abrir o histórico |
| `Ctrl+L` / `Ctrl+Shift+L` | Curtir ou marcar que não gostou no YouTube |
| `Ctrl+Shift+A` | Adicionar a uma playlist do YouTube Music |
| `Ctrl+Shift+M` | Abrir comentários |
| `Ctrl+Alt+L` | Mostrar ou ocultar a letra |
| `Ctrl+I` | Editar tags do arquivo da biblioteca |
| `Ctrl+Shift+C` | Copiar o link da mídia atual |
| `Ctrl+Alt+.` / `Ctrl+Alt+,` | Próximo preset ou anterior, com anúncio do nome e da posição |
| `Ctrl+Alt+V` | Mostrar ou ocultar o vídeo |
| `Ctrl+Alt+S` | Salvar uma cópia com efeitos |

### Ouvir o status

`S` anuncia, na ordem do Windows, o nome e o estado da reprodução, a música da rádio, o tempo ou “Transmissão ao vivo.”, a posição na fila, a repetição A-B e o volume.

Depois vêm os ajustes fora do padrão (velocidade, tom, aleatório e repetição, inclusive **Tocar apenas esta faixa**) e o temporizador.

## Preferências

Pressione `Ctrl+,` ou escolha **Preferências** na barra superior. Além de **Geral**, **Reprodução** e **Biblioteca**, há telas para **Acessibilidade**, **KeyTube**, **Rádios e podcasts**, **Plugins**, **AutoDJ**, **Equalizador** e **Teclado físico**. O equalizador é o mesmo da barra superior.

### Escolher a tela inicial e o idioma

Em **Geral > Abrir ao iniciar**, escolha **Biblioteca** (padrão), **Playlists**, **Rádios**, **Podcasts**, **Plugins**, **KeyTube** ou **Última aba usada**. A escolha vale ao iniciar o aplicativo. Recriar a tela não muda a aba.

O KeyTune está disponível em português, idioma original, inglês e espanhol. No Android 13 ou posterior, **Geral > Idioma do aplicativo** abre a tela do sistema para mudar só o idioma do KeyTune.

### Restaurar a fila

**Geral > Restaurar sessão ao iniciar** vem ligada. Ao reabrir, a última fila volta pausada na mesma faixa e posição. Arquivos que sumiram ficam de fora.

O aviso de confirmação “Sessão restaurada” informa a faixa e o ponto da pausa.

### Retomar mídias longas

Com **Biblioteca > Retomar de onde parou** ligado, ajuste a duração mínima (5 minutos por padrão) e a margem no começo e no fim (30 segundos por padrão). Use **Apagar as posições de retomada** para esquecer os pontos salvos.

A mesma tela reúne histórico e marcadores. **Reproduções guardadas no histórico** só aparece com o histórico ligado.

## Atualizações e ajuda

### Verificar e instalar uma atualização

O KeyTune procura uma versão nova dois segundos depois de abrir e só avisa se encontrar uma. Para consultar a qualquer momento, abra **Preferências > Geral > Atualizações > Verificar atualizações**.

Em **Canal de atualização**, escolha **Estável** ou **Alfa (versões de teste)** e confirme a mudança. Sem escolha explícita, versões alfa seguem o canal alfa e as demais seguem o estável.

1. Confira as versões nova e instalada, o arquivo, o tamanho e, quando houver, o aviso de alfa. Cada informação ocupa uma linha.
2. Abra **Histórico de mudanças** para ler as notas dessa versão.
3. Escolha **Baixar e instalar**.

O KeyTune baixa `KeyTune-Android.apk` da publicação no GitHub, confere o SHA-256 com o arquivo `.sha256` que acompanha o APK e abre o instalador do Android.

### Consultar o manual e as mudanças

Em **Preferências > Geral > Sobre**, consulte a versão, **Manual**, **Histórico de mudanças**, **Diagnóstico** e **Créditos**.

O manual segue o idioma do app. Em espanhol, abre em inglês enquanto não houver tradução. Cada título é um cabeçalho do TalkBack.

O histórico lista as versões do Android, com as notas da próxima versão primeiro. Escolha uma versão. Com o TalkBack, toque duas vezes em um tópico para expandir ou recolher e leia cada item separadamente.

### Preparar um relatório

**Diagnóstico** verifica o app e o canal, o aparelho, a internet, rádios, podcasts e letras, com um resultado por linha. Também testa o áudio de um vídeo público do YouTube sem conta, tanto pelo acesso rápido quanto pela NewPipe.

Nas ações da tela, **Copiar relatório** e **Compartilhar relatório** incluem os resultados e as últimas 200 linhas do registro do app, sem conta, cookie ou token.

## O que o Android não tem

- O editor de tags não aceita Opus, pois a biblioteca de edição não reconhece o formato.
- Não há ícone na bandeja, atalhos globais, player rápido nem saída de monitoração para fones durante transmissões. Para controlar a reprodução, use a notificação, a tela de bloqueio ou os botões dos fones.
- Os atalhos do teclado físico são fixos. `Alt+Seta para a esquerda` e `Alt+Seta para a direita` navegam entre itens do TalkBack. Para trocar de faixa, use `Ctrl+Page Up` e `Ctrl+Page Down`.
- No YouTube, a preferência de áudio dublado vale para todos os vídeos. A troca de faixa de áudio por vídeo só existe para arquivos locais.
- Ao reabrir o app, a restauração recupera a fila, sem a sessão AutoDJ.
- O TalkBack cuida dos avisos de navegação. Os sons de abrir e voltar nas pastas continuam disponíveis. Não há sons específicos para trocar de aba ou fechar o aplicativo.
