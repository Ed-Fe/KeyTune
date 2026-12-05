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
