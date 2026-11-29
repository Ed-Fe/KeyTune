"""Uma posição dentro da mídia como o relógio do player a mostra ("1:02:03", "4:05")."""


def format_position(milliseconds):
    """Texto da posição; posições negativas ou inválidas contam como o início."""
    try:
        total_seconds = max(0, int(milliseconds) // 1000)
    except (TypeError, ValueError):
        total_seconds = 0
    hours, remainder = divmod(total_seconds, 3600)
    minutes, seconds = divmod(remainder, 60)
    if hours:
        return f"{hours}:{minutes:02}:{seconds:02}"
    return f"{minutes}:{seconds:02}"
