# Plano de migração do KeyTune para Rust

22 de dezembro de 2026 · Paulo Santesso

A migração cobre todas as funções do KeyTune 3.0.0 e acontece numa branch própria. O programa em Python continua funcionando até a versão em Rust fazer tudo que ele faz.

## Onde pode estar a lentidão

A causa do travamento ainda não está provada. O código mostra três suspeitos na navegação e dois na abertura, e é preciso medir no Windows antes de migrar, para não levar o mesmo problema para o Rust.

- **Trabalho junto com a tela.** A cada meio segundo, a mesma linha de trabalho que responde às teclas também atualiza o tempo e confere capítulos, histórico, SponsorBlock, AutoDJ e a próxima faixa. Se um desses passos demora, a seta espera.
- **Digitar letras para achar um item.** Quando nenhum item combina, o programa relê a lista inteira duas vezes. No teste feito em Linux, isso levou 52 milésimos de segundo com 5 mil itens e 233 com 20 mil.
- **Muitas tarefas em paralelo.** Há 63 pontos do código que criam tarefas de fundo. No Python comum, elas se revezam com a tela para usar o processador.

A lista principal já carrega só as linhas visíveis, então ela não é a suspeita mais forte.

### Demora ao abrir

Paulo e outros usuários notam demora logo na abertura. O código mostra duas causas prováveis:

- **Antes de a janela aparecer,** o programa carrega 359 módulos próprios, mesmo os que a pessoa não vai usar. Em Linux e sem contar o wxPython, isso levou de 0,2 a 0,7 segundo. Em Rust, esse carregamento de módulos deixa de existir.
- **Depois que a janela aparece,** a parte que responde às teclas ainda prepara o MPV, a biblioteca, o AutoDJ, a sessão anterior, os plugins e o YouTube, um depois do outro. A janela já está visível, mas pode não responder. Isso só melhora se o que for demorado passar para o fundo, em qualquer linguagem.

O Rust ajuda nesses pontos, mas não resolve sozinho. A regra do projeto novo precisa ser: nada demorado roda junto com a tela.

Para medir, registrar o tempo do clique até a janela aparecer, da janela até ela responder às teclas e entre apertar a seta e o item mudar, em uma playlist pequena, uma de 5 mil itens e uma lista do YouTube. Esses números viram a meta da versão em Rust.

## O que não pode mudar

Quem atualizar do Python para o Rust deve encontrar o mesmo KeyTune, com os mesmos dados.

- **Funções:** tudo que está no manual da versão 3.0.0. O manual vira a lista de conferência.
- **Atalhos:** os mesmos, inclusive os que a pessoa personalizou.
- **Fala:** as mesmas mensagens, na mesma ordem, e o foco nos mesmos lugares.
- **Configurações e marcadores:** os arquivos `settings.json` e `bookmarks.json` continuam valendo.
- **Biblioteca:** o banco `smart_library.db`, com favoritos, avaliações e histórico, abre direto.
- **Conta do YouTube:** o login salvo em `ytmusic_browser.json` é aproveitado.
- **Idiomas:** português, inglês e espanhol, com as traduções que já existem.
- **Atualização:** o instalador mantém o nome `KeyTune-Setup.exe` e o arquivo `.sha256`, para o KeyTune antigo conseguir baixar o novo.

Na primeira abertura, a versão em Rust faz uma cópia de segurança desses arquivos. Assim dá para voltar à versão em Python.

## Acessibilidade e compatibilidade

Todas as janelas continuam acessíveis, sem exceção. Uma janela que não funciona com o leitor de tela não está pronta, mesmo que o resto esteja.

### Regras para cada janela

- Tudo funciona só com o teclado, sem nenhuma ação que dependa do mouse.
- Cada campo, lista e botão tem um nome que o leitor de tela fala. Cada grupo de controles também é anunciado.
- A ordem do Tab, os atalhos e o foco são os mesmos de hoje. O foco não muda sozinho e nunca cai na área de vídeo.
- Textos de leitura, como detalhes e comentários, não são lidos em pedaços.
- Quando uma lista é atualizada, o item em foco continua no lugar e não é lido de novo.

### Como conferir

- A auditoria que o projeto já tem, `scripts/audit_ui_accessibility.py`, ganha uma versão para as telas em Rust. Ela pergunta ao Windows o nome de cada controle, como o NVDA e o JAWS fazem. Se faltar nome, o teste falha.
- Cada janela nova é comparada com a janela em Python: mesmos nomes, mesma ordem e mesmas teclas.
- Uma pessoa testa cada janela com o NVDA antes de a etapa terminar.

### Compatibilidade

A meta é compatibilidade total com funções, atalhos, configurações, playlists, biblioteca, conta e plugins portáteis. Só há uma exceção conhecida: plugins em Python que criam telas próprias em wxPython precisam ser adaptados.

## O app de Android

A migração troca só a versão de Windows. O app de Android é um programa separado, em Kotlin, e continua funcionando. Quatro ligações entre os dois precisam ser mantidas:

- **Número da versão:** o Android lê a versão em `src/player/constants.py`. Esse arquivo só pode sair quando a leitura apontar para outro lugar.
- **Playlists:** os dois usam arquivos `.m3u8` iguais, e o Rust precisa gravar do mesmo jeito.
- **Plugins portáteis:** o mesmo pacote precisa abrir nos dois.
- **Regras iguais:** equalizador, playlists inteligentes e conversão seguem as regras do Windows. O Rust precisa dar os mesmos resultados.

O código em Rust não vai direto para o Android. Dividir o núcleo entre os dois é possível no futuro, mas seria outro projeto.

## Biblioteca por biblioteca

Toda função tem um caminho em Rust. Onde não há biblioteca pronta, a peça atual continua como programa separado até ser trocada.

| Função | Hoje, em Python | Em Rust | Situação |
| --- | --- | --- | --- |
| Som e vídeo | python-mpv | [libmpv2](https://crates.io/crates/libmpv2) | Mesmo motor, o MPV |
| Janelas e listas | wxPython | [wxDragon](https://crates.io/crates/wxdragon) | Mesma base, o wxWidgets; testar primeiro |
| Fala no leitor de tela | accessible-output2 | [prismer](https://crates.io/crates/prismer) ou [tolk](https://crates.io/crates/tolk) | Testar as duas com o NVDA |
| Teclas de mídia, vozes e registro do Windows | winrt, win32com, winreg | [windows](https://crates.io/crates/windows) | Equivalente da Microsoft |
| Captura de áudio | pyaudiowpatch | [wasapi](https://crates.io/crates/wasapi) | Equivalente |
| Etiquetas das músicas | mutagen | [lofty](https://crates.io/crates/lofty) | Testar capas em OGG |
| Podcasts | feedparser | [feed-rs](https://crates.io/crates/feed-rs) | Testar com feeds malformados |
| Manual e novidades | Markdown | [pulldown-cmark](https://crates.io/crates/pulldown-cmark) | Equivalente |
| Banco de dados | sqlite3 | [rusqlite](https://crates.io/crates/rusqlite) | Usa o mesmo arquivo |
| Conta do YouTube Music | ytmusicapi | [ytmapi-rs](https://docs.rs/ytmapi-rs/latest/ytmapi_rs/all.html) | Cobre a maior parte |
| Vídeos e comentários do YouTube | YouTube.js, em Node | O mesmo | Continua separado |
| Downloads e conversão | yt-dlp e FFmpeg | Os mesmos | Continuam separados |
| Análise do AutoDJ | librosa | [stratum-dsp](https://crates.io/crates/stratum-dsp) | Trocar só depois de comparar |
| Plugins em Python | Python embutido | Python como programa separado | Plugins com tela própria precisam mudar |

**Telas.** O wxDragon 0.9.25 tem os controles que o KeyTune usa, o ícone da bandeja e uma parte de acessibilidade para Windows. Não apareceram funções prontas para atalho global nem para tabela de atalhos. O atalho global pode ser feito direto com a biblioteca `windows`.

**YouTube Music.** A ytmapi-rs 0.4.0 lista busca, playlists, histórico, artistas, álbuns, letras e avaliações. Não lista a página inicial nem as paradas. Essas duas podem ser pedidas direto ao YouTube ou pelo YouTube.js, que o KeyTune já usa.

**AutoDJ.** A análise atual já é um pacote baixado à parte. Ela pode continuar assim no começo. A troca acontece quando batida e tom baterem com os resultados de hoje.

**Plugins.** Os que rodam em processo separado já trocam mensagens com o KeyTune e podem continuar. Os que criam telas em wxPython dentro do programa não funcionam em Rust. Eles passam para o formato portátil, que o Windows e o Android já aceitam.

## Como organizar o programa

O programa se divide em partes pequenas, e só uma delas mexe na tela. Hoje a janela principal junta 28 módulos numa classe só, e isso não deve ser copiado.

- **Núcleo:** playlists, fila, configurações, atalhos e sessão. Não conhece tela nem internet, então é fácil de testar.
- **Reprodução:** conversa com o MPV e cuida de volume, equalizador e passagem entre faixas.
- **Biblioteca:** banco de dados, pastas, busca e etiquetas.
- **Internet:** YouTube, rádio, podcasts e letras.
- **Tarefas:** downloads, conversão e AutoDJ.
- **Plugins:** inicia os plugins e troca mensagens com eles.
- **Windows:** fala, teclas de mídia, bandeja e associação de arquivos.
- **Tela:** janelas, menus e listas. Só mostra dados e envia pedidos.

A tela funciona como um balcão: recebe o pedido, passa para dentro e continua atendendo. Quando a resposta chega, ela atualiza a lista. Assim, a seta não espera internet, disco nem MPV.

O código em Rust fica na pasta `rust/`, ao lado do `src/` atual, na branch `ft/migrarust`. Traduções, manual e sons são os mesmos arquivos para as duas versões.

## O que carrega e quando

Na abertura, o KeyTune carrega só o necessário para navegar e tocar. O resto carrega quando a pessoa pede.

### Ordem da abertura

1. **Janela pronta.** Lê as configurações, monta menus e atalhos, mostra a janela e já responde ao teclado.
2. **Última sessão.** Lê as abas em segundo plano. Mostra primeiro a aba atual; as outras são montadas quando abertas.
3. **Som.** Prepara um MPV em segundo plano. Se a pessoa apertar Enter antes, o pedido espera e toca assim que o som ficar pronto.
4. **Integração com o Windows.** Liga as teclas de mídia, os atalhos globais e a bandeja.
5. **Tarefas sem pressa.** Procura atualização e notificações do YouTube, só se estiverem ativadas, depois que a janela já está em uso.

Hoje são criados na abertura dois players do MPV e a parte de efeitos do AutoDJ. O segundo player passa a ser criado só quando houver passagem entre faixas.

### Carrega quando for pedido

| Parte | O que faz carregar | Onde roda |
| --- | --- | --- |
| YouTube e YouTube Music | `Ctrl+Shift+Y`, ou tocar um item do YouTube | Thread própria, mais o processo do Node |
| Rádio | Abrir a aba de rádio | Thread de internet |
| Podcasts | Abrir a aba de podcasts | Thread de internet |
| Letras | Abrir o painel de letras | Thread de internet |
| Favoritos, histórico e busca global | Primeira lista ou busca que precise deles | Thread do banco de dados |
| Explorador de pastas | Abrir uma pasta | Thread de arquivos |
| AutoDJ | Ligar o AutoDJ | Processo separado |
| Download e conversão | Começar um download ou uma conversão | Processo separado |
| Plugins | Depois da abertura, os ativados | Um processo para cada plugin |

Depois de carregada, a parte fica pronta. A segunda vez abre na hora.

Quem marcou **Abrir o KeyTube ao iniciar** continua com essa opção. Ele carrega logo depois da janela, sem prender as teclas.

### Thread ou processo

- **Thread** é como um funcionário na mesma loja: começa rápido e divide os mesmos dados. Serve para internet, banco de dados e arquivos.
- **Processo** é como outra loja: gasta mais memória, mas, se quebrar, a primeira continua aberta. Serve para Node, yt-dlp, FFmpeg, AutoDJ e plugins.

### Regras para não travar

- Só a thread da tela mexe na tela, e ela nunca espera por internet, disco, MPV ou outro processo.
- Cada área tem a própria fila e faz os pedidos dela em ordem. Um download demorado não segura o YouTube.
- Pedido novo cancela o antigo. Se a pessoa trocar de busca, a resposta velha é descartada.
- Resultado grande chega em blocos, sem mudar o item em foco.
- Se demorar, o NVDA fala uma vez, por exemplo, "Carregando YouTube", e avisa quando terminar. A pessoa pode sair da aba enquanto isso.
- Se uma parte falhar, só ela mostra o erro e oferece tentar de novo.

### Exemplo com Ctrl+Shift+Y

1. A aba abre na hora, com o foco na lista e o aviso de carregando.
2. A thread do YouTube lê a conta salva e inicia o Node.
3. A lista inicial chega e aparece sem tirar o foco do lugar.
4. Comentários, notificações e chat só carregam quando forem abertos.

## Etapas da migração

São dez etapas. Cada uma só termina quando passa no teste indicado, com o NVDA ligado.

1. **Medir e listar.** Medir a lentidão atual e transformar o manual em lista de funções. *Pronto quando:* existe uma meta de tempo e cada função tem uma linha na lista.
2. **Provar a base.** Fazer uma janela com menu, lista de 20 mil itens, som pelo MPV e fala, já com a ordem de abertura e uma parte carregada só quando pedida. *Pronto quando:* Paulo e Edu navegam sem travar, com todas as teclas funcionando.
3. **Dados.** Ler e gravar configurações, sessão, playlists e biblioteca. *Pronto quando:* uma cópia dos dados reais abre nas duas versões sem perder nada.
4. **Player completo.** Reprodução, fila, abas, volume, velocidade, equalizador, passagem entre faixas, legendas, vídeo e player rápido. *Pronto quando:* dá para usar no dia a dia com arquivos do computador.
5. **Biblioteca.** Explorador de pastas, busca, favoritos, histórico, playlists inteligentes e etiquetas. *Pronto quando:* a navegação bate a meta da etapa 1.
6. **Rádio, podcasts e letras.** *Pronto quando:* os favoritos e as inscrições de hoje aparecem e tocam.
7. **YouTube e YouTube Music.** É a maior parte, com cerca de 19 mil das 84 mil linhas. *Pronto quando:* conta, busca, comentários, chat e notificações funcionam.
8. **Downloads, conversão e AutoDJ.** *Pronto quando:* os mesmos arquivos geram resultados equivalentes nas duas versões.
9. **Plugins.** *Pronto quando:* os plugins do marketplace abrem ou têm versão portátil.
10. **Instalador, atualização e teste público.** *Pronto quando:* o KeyTune em Python atualiza para o Rust e consegue voltar.

A etapa 2 decide o projeto. Se a tela ou a fala falhar ali, troca-se a biblioteca antes de escrever o resto.

O projeto atual tem 152 arquivos de teste. Os que não dependem de tela servem de modelo para conferir se o Rust responde igual.

## Riscos

- **O Python continua mudando.** O KeyTune recebe novidades com frequência, e o Rust ficaria sempre atrás. Durante a migração, cada função nova entra também na lista de conferência.
- **As bibliotecas de tela e fala são novas.** O wxDragon e a prismer ainda não chegaram à versão 1.0. Por isso são testados na etapa 2.
- **O YouTube muda sem avisar.** Manter o yt-dlp e o YouTube.js separados permite atualizar só essa parte.
- **Plugins de outras pessoas podem parar.** Os autores precisam de aviso antes do lançamento.

## Para decidir com o Edu

- [ ] A branch `ft/migrarust` pode continuar no repositório dele?
- [ ] A versão em Python para de receber funções novas durante a migração, ou só recebe correções?
- [ ] Plugins com tela em wxPython podem ser trocados pelo formato portátil?
- [ ] O AutoDJ pode começar usando a análise atual, em Python, como pacote separado?
- [ ] Quem cuida de cada etapa?

## Fontes

O plano se baseia no código do [KeyTune](https://github.com/Ed-Fe/KeyTune) de 22 de dezembro de 2026 e nos registros públicos das bibliotecas, consultados no mesmo dia. Nenhuma biblioteca em Rust foi testada ainda com o NVDA.
