"""Uma lista só a partir de várias buscas do diretório, como se fosse uma.

Um idioma junta várias grafias, e o diretório só busca uma por vez. O paginador
pede um pedaço de cada grafia, intercala tudo pela audiência (o mesmo critério
de cada busca) e tira as rádios repetidas. Para a tela, é uma lista paginada
comum: a página seguinte continua de onde a anterior parou.
"""

import threading
from collections import deque
from concurrent.futures import ThreadPoolExecutor

from .client import RadioBrowserError
from .models import RadioResultPage

# Quantas buscas podem estar no ar ao mesmo tempo; o resto espera a vez.
_PARALLEL_FETCHES = 6


class _Source:
    def __init__(self, fetch_page, chunk_size):
        self.fetch_page = fetch_page
        self.chunk_size = chunk_size
        self.buffer = deque()
        self.next_start = 0
        self.has_more = True
        self.returned_keys = set()


class MergedStationPager:
    """``page(start, count)`` sobre várias fontes ``fetch_page(start, count)``.

    As fontes devolvem RadioResultPage com rádios em ordem decrescente de
    audiência. Se uma busca falha, a página inteira falha e a fonte fica como
    estava, para o próximo pedido tentar de novo: seguir sem ela deixaria a
    lista incompleta, ou fora de ordem quando ela voltasse.

    *chunk_sizes*, quando dado, é o tamanho do pedaço de cada fonte; uma grafia
    com poucas rádios pede só essas, em vez de um pedaço inteiro.
    """

    def __init__(self, sources, *, chunk_size=50, chunk_sizes=None):
        default_chunk = max(1, int(chunk_size))
        sources = list(sources)
        chunk_sizes = list(chunk_sizes or ())
        self._sources = [
            _Source(
                fetch_page,
                max(1, min(default_chunk, int(chunk_sizes[index]))) if index < len(chunk_sizes) else default_chunk,
            )
            for index, fetch_page in enumerate(sources)
        ]
        self._produced = []
        self._seen_keys = set()
        self._lock = threading.Lock()

    def page(self, start, count):
        start = max(0, int(start))
        count = max(1, int(count))
        with self._lock:
            wanted = start + count
            # Uma falha sobe daqui; o que já entrou na lista fica guardado para a próxima vez.
            while len(self._produced) < wanted and self._take_next():
                pass
            results = self._produced[start:wanted]
            has_more = len(self._produced) > wanted or self._can_produce_more()
            return RadioResultPage(results=list(results), has_more=has_more)

    def _can_produce_more(self):
        return any(source.buffer or source.has_more for source in self._sources)

    def _refill(self):
        """Busca o próximo pedaço de toda fonte vazia que ainda tem o que dar."""
        empty = [source for source in self._sources if not source.buffer and source.has_more]
        if not empty:
            return

        def fetch(source):
            try:
                return source, source.fetch_page(source.next_start, source.chunk_size), None
            except Exception as exc:
                return source, None, exc

        if len(empty) == 1:
            outcomes = [fetch(empty[0])]
        else:
            with ThreadPoolExecutor(max_workers=min(_PARALLEL_FETCHES, len(empty))) as executor:
                outcomes = list(executor.map(fetch, empty))

        first_error = None
        for source, page, error in outcomes:
            if error is not None:
                # A fonte continua com o que tinha: o próximo pedido tenta de novo.
                first_error = first_error or error
                continue
            results = list(page.results or [])
            keys = {getattr(station, "key", None) or id(station) for station in results}
            # Uma página que só repete o que a própria fonte já deu não leva a nada:
            # a fonte acabou, mesmo dizendo que há mais.
            repeats_itself = bool(results) and keys <= source.returned_keys
            source.returned_keys |= keys
            source.buffer.extend(results)
            source.next_start += source.chunk_size
            source.has_more = bool(page.has_more and results and not repeats_itself)
        if first_error is not None:
            if isinstance(first_error, RadioBrowserError):
                raise first_error
            raise RadioBrowserError(str(first_error)) from first_error

    def _take_next(self):
        """Põe na lista a próxima rádio inédita; ``False`` quando não há mais nenhuma."""
        while True:
            # Toda fonte precisa ter a cabeça à vista antes da escolha, senão a
            # ordem por audiência se perderia na emenda entre pedaços.
            self._refill()
            ready = [source for source in self._sources if source.buffer]
            if not ready:
                return False
            best = max(ready, key=lambda source: getattr(source.buffer[0], "click_count", 0))
            station = best.buffer.popleft()
            key = getattr(station, "key", None) or id(station)
            if key in self._seen_keys:
                continue
            self._seen_keys.add(key)
            self._produced.append(station)
            return True
