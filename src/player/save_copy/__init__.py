"""Salvar uma cópia da mídia local com os efeitos de som que estão tocando agora.

``effects`` descreve o que está ativo no player, ``snapshot`` tira esse retrato
da janela, ``labels`` dá os rótulos de cada efeito, ``naming`` o nome e o título
da cópia, ``plan`` monta o comando do FFmpeg, ``runner`` o executa,
``output_file`` grava num temporário e só no fim dá o nome, e ``ogg_cover``
devolve a capa dos arquivos Ogg. Esses módulos não abrem janelas nem chamam o
wx; mas ``effects``, ``labels``, ``filters`` e ``runner`` usam funções do
pacote ``player.equalizer``, e importá-lo carrega o wx (os testes contornam
isso carregando só os submódulos dele). O diálogo fica em ``dialog`` e o
comando da janela em ``frames/save_copy.py``.
"""
