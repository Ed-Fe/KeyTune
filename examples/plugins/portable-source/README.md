# Fonte de mídia portátil: exemplo offline

Execute `python examples/plugins/portable-source/demo.py` na raiz do repositório.
Para rodar os testes: `python -m unittest discover -s examples/plugins/portable-source -v`.

O mesmo exemplo de catálogo aparece como HTML na busca e como JSON na navegação.
O programa gera as URLs de listagem e normaliza as duas respostas; não faz requisições
nem instala plugins. O HTML de demonstração usa seletores simples de classe e atributo; um host futuro
pode adicionar seletores mais ricos e mapeamento JSON mediante versão do contrato.

As URLs produzidas usam uma origem fictícia. Em produção, o host precisa validar
rede e redirecionamentos independentemente das validações de dados deste exemplo.
Veja [a proposta](../../../docs/plugin-sources.md).

## Plugin com código

`plugin.mjs` é a segunda forma: o mesmo módulo JavaScript seria instalado no
Windows e no Android. Ele decide URLs, seletores, paginação e o formato do resultado;
o host fornece HTTP e leitura do HTML. Rode o teste do contrato com
`node --test examples/plugins/portable-source/plugin.test.mjs`. O Node serve só
como banco de testes com respostas simuladas, não como sandbox nem runtime do app.
O manifesto `keytune-plugin.preview.json` documenta o formato. Para criar o mesmo pacote
de teste nos dois hosts, rode:

```sh
python scripts/package_portable_fixture.py arquivo.ktplugin
```

O comando imprime o SHA-256 do pacote reproduzível. Ele não assina nem publica
o arquivo. O pacote serve para testar a inspeção sem ativar código.

## Console de desenvolvimento: sem empacotar

Com Node.js 22+ e Python 3.10+ no PATH, rode na raiz do repositório (uma linha):

```sh
node scripts/plugin_dev.mjs run --plugin examples/plugins/portable-source/plugin.mjs --source archive --operation search --query "música" --fixture /search examples/plugins/portable-source/fixtures/search.html
```

Para testar navegação, use `--operation browse --category history` em vez de
`--operation search --query "música"` e mapeie `/category` para `fixtures/browse.json`.
Use `--cursor 2` para simular a próxima página e, se necessário, mapeie uma rota
com a consulta exata, por exemplo `"/search?q=teste&page=2"`. O arquivo da rota
é um caminho local; a ferramenta não baixa a página.

Para ver os valores que um seletor retorna antes de mexer no plugin:

```sh
node scripts/plugin_dev.mjs select --html examples/plugins/portable-source/fixtures/search.html --selector "a.media-card[href^='/watch/']" --field title=text --field link=attr:href
```

O seletor suporta tags, classes, IDs, atributos, descendentes, filhos diretos e
listas separadas por vírgula. Ainda não cobre pseudoclasses ou seletores de irmãos.
O HTML é tratado como dados: scripts, estilos e templates não são executados.

Adicione `--status /search 412` para simular a recusa do servidor. O resultado
distingue `HTTP_STATUS`, `FIXTURE_MISSING`, `NO_MATCHES`, `SELECTOR`,
`PLUGIN_RESULT` e `PLUGIN_ERROR`. O rastro mostra os códigos HTTP e a quantidade
de elementos encontrados, sem imprimir consultas ou URLs de requisição. A lista
de itens mostra os links devolvidos pelo próprio plugin. `NOT_TESTED` quer dizer
que não houve tentativa de reprodução.

O console executa JavaScript local no Node, então **só carregue código que você
confia**. O HTTP fornecido pelo console só lê os arquivos de teste e o
`fetch` global é desabilitado; isso não torna o Node uma sandbox para
código não confiável. Este teste não instala plugins no KeyTune, não valida o
runtime de Windows/Android e não depende do site real.
