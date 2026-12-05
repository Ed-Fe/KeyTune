# Proposta: fontes de mídia em plugins para Windows e Android

Status: proposta com protótipo offline. O KeyTune publicado ainda não instala este tipo de fonte.

## O que o usuário vê

Uma seção **Fontes** lista os provedores habilitados. Cada provedor pode oferecer busca,
categorias, detalhes e próxima página. As duas versões desenham as telas nativamente
para NVDA e TalkBack. Clicar em Tocar, Baixar ou Adicionar à playlist é sempre uma ação
explícita do usuário. A fonte devolve a página pública da mídia; o KeyTune decide como
resolver e tocar a URL. Mostrar um resultado não significa que o stream está disponível.

O marketplace e os IDs são compartilhados, não necessariamente todas as implementações.
O catálogo indica Windows, Android ou ambos, a versão mínima da API de fontes e se uma
fonte é adulta. Fontes adultas ficam ocultas no catálogo por padrão e exigem ativação
explícita; não misturam resultados com a busca comum e não enviam notificações. Os
plugins Python e wxPython são exclusivos do Windows; o exemplo oficial foi migrado à API modular 3.0.

## Contrato inicial `source_api: 1`

Um pacote futuro mantém o manifesto `keytune-plugin.json` e inclui a receita
`source.json`. O manifesto declara capacidade `media.source`, plataformas e
origens HTTPS exatas para requisições de listagem. URL pública de mídia e URL de
listagem são papéis diferentes; a fonte não ganha acesso à rede de mídia nem a cookies.

Operações propostas:

- `search(query, cursor?)` e `browse(categoryId, cursor?)`: retornam itens e cursor opaco.
- `details(itemId)`: retorna os mesmos campos públicos e, se disponível, descrição e duração.
- `media.open(itemId)`: entrega a URL pública para o player por ação explícita. Metadados
  sugeridos pela fonte não substituem a validação do player.
- O app cancela buscas antigas ao digitar ou sair, limita taxa, tamanho e tempo de resposta,
  e diferencia lista vazia de fonte indisponível, acesso negado e formato inesperado.

Um item tem ID estável no provedor, título, URL pública e, opcionalmente, autor, duração,
descrição e miniatura. Para persistência, a chave é `(pluginId, itemId)`, não a URL
temporária do stream. Cursores são criados pelo host para aquela fonte, consulta e
categoria; o app não aceita um cursor arbitrário como autorização para acessar outra URL.

### Duas formas de definir uma fonte

1. **Plugin com código, caminho principal**: o pacote contém `keytune-plugin.json`,
   `plugin.mjs` e módulos auxiliares. O plugin exporta `createPlugin(api)` e devolve
   as fontes e suas operações. Busca, detalhes, seleção de elementos e paginação
   são código do plugin, não do KeyTune; o autor usa JavaScript normal para essa lógica.
   A API é modular: `api.http`, `api.html`, `api.storage`, `api.media` e as
   operações expostas pela versão do host. Dados que cruzam o limite são JSON.
2. **Receita opcional**, para fontes simples: URL de busca, mapeamento de campos e paginação.
   Não é pré-requisito nem substitui o suporte ao código.

O host portátil não pode carregar Node, bibliotecas de sistema ou módulos nativos
do plugin. HTTP e leitura de HTML não executam scripts da página. Operações lentas
são canceláveis; CPU, memória, mensagens e armazenamento privado têm limites.
O processo Python do Windows não é sandbox e não será reaproveitado para executar
módulos portáteis não confiáveis. A API Python do próprio Windows também passa a usar
módulos na versão 3.0, sem compatibilidade com as chamadas planas da API 2.0.

### Regras para o host HTTP

GET anônimo, HTTPS, origem exata aprovada, sem autenticação ou cabeçalhos de credenciais.
Revalidar redirecionamentos e impedir destino local/privado no endereço efetivamente
usado para conectar, inclusive em IPv6. Erros de acesso e limites do site são finais
para aquela operação; não tentar abrir conteúdo privado, contornar verificação de idade,
CAPTCHA, DRM ou bloqueios geográficos. Não registrar a consulta ou URLs sensíveis em
diagnóstico padrão. Não consultar páginas, miniaturas ou mídia até a ação que requer isso.

## Protótipo de paridade

[Exemplo offline](../examples/plugins/portable-source): constrói uma busca, lê dois
formatos de listagem e devolve objetos iguais para as duas plataformas. Usa uma
origem fictícia reservada, não acessa a rede e não executa scripts. O extrator e o
formato dos dados são demonstráveis; instalação, transporte seguro, telas e streaming
são etapas separadas de integração. Antes de habilitar o recurso, Windows e Android
precisam rodar os mesmos casos de conformidade, preservar os plugins Windows antigos
e passar testes de leitura, foco, permissão e cancelamento.

Para uma fonte de um site real, buscar, listar e abrir são capacidades independentes.
Começar com páginas permitidas ou API autorizada; quando a fonte mostrar o título mas
o servidor recusar o stream, preservar essa distinção na mensagem do app.

## Ferramentas e compatibilidade em desenvolvimento

- [Console local do exemplo](../examples/plugins/portable-source/README.md): roda código
  confiável direto da pasta, oferece HTTP simulado e seleção de HTML, e distingue erro
  do site, ausência de resultados e erro do plugin. Não é o runtime do app.
- [Telas portáteis](plugin-views.md): mesma descrição e mesmos eventos nos dois hosts,
  renderizados com controles nativos; não recebem acesso às janelas do KeyTune.
- [Prova do runner](../runtime/portable_plugins/README.md): motor ECMAScript sem módulos
  de sistema, com limite de recursos e protocolo testado sem rede. O runner experimental
  não é distribuído nem ativado por esta mudança.
- O marketplace compara `runtime`, `platforms`, `api_version` e
  `minimum_keytune_version` com o pacote baixado antes de solicitar consentimento.
  Essas informações não habilitam runtimes. O player só anuncia os que passaram
  pelos testes de integração e isolamento da plataforma.
