"""Salvar uma cópia da mídia local com os efeitos de som que estão tocando agora.

``effects`` descreve o que está ativo no player, ``snapshot`` tira esse retrato
da janela, ``labels`` dá os rótulos de cada efeito, ``plan`` monta o comando do
FFmpeg e ``runner`` o executa; nada disso usa o wx. O diálogo fica em
``dialog`` e o comando da janela em ``frames/save_copy.py``.
"""
