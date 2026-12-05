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
O manifesto `keytune-plugin.preview.json` documenta o formato; ele ainda não é instalável.
