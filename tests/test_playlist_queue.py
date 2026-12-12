from __future__ import annotations

import pathlib
import sys
import unittest
import unittest.mock


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.playlists.models import PlaylistState


def _state(paths):
    state = PlaylistState(title="Teste")
    state.set_items(list(paths), start_index=0)
    return state


class PlaylistQueueTests(unittest.TestCase):
    def test_enqueue_plays_before_sequential_next(self):
        state = _state(["A", "B", "C", "D"])
        # Tocando A; enfileira D.
        self.assertTrue(state.enqueue_item("D"))
        # Próxima deve ser a enfileirada (D), não a sequencial (B).
        self.assertEqual(state.move_next(), "D")
        # Fila esvaziada: volta ao fluxo sequencial a partir de D.
        self.assertEqual(state.peek_in_playback_order(1), None)

    def test_queue_survives_item_removal_by_resolving_path(self):
        state = _state(["A", "B", "C", "D", "E"])
        self.assertTrue(state.enqueue_item("D"))
        # Remove A: os índices deslocam, mas a fila guarda o caminho.
        state.items.pop(0)
        state.refresh_browser_item_labels()
        state.current_index = 0
        state.current_media_path = state.items[0]
        self.assertEqual(state.move_next(), "D")

    def test_queue_survives_reorder(self):
        state = _state(["A", "B", "C", "D"])
        self.assertTrue(state.enqueue_item("D"))
        # Move D para o topo (pop + insert), como faz _move_current_item.
        moved = state.items.pop(3)
        state.items.insert(0, moved)
        state.refresh_browser_item_labels()
        self.assertEqual(state.move_next(), "D")

    def test_enqueue_is_deduplicated(self):
        state = _state(["A", "B", "C"])
        self.assertTrue(state.enqueue_item("C"))
        self.assertFalse(state.enqueue_item("C"))
        self.assertEqual(state.custom_queue, ["C"])

    def test_enqueue_new_path_appends_to_playlist(self):
        state = _state(["A", "B"])
        self.assertTrue(state.enqueue_item("Z"))
        self.assertIn("Z", state.items)
        self.assertEqual(state.move_next(), "Z")

    def test_clear_queue_reports_state(self):
        state = _state(["A", "B", "C"])
        state.enqueue_item("C")
        self.assertTrue(state.clear_queue())
        self.assertEqual(state.custom_queue, [])
        self.assertFalse(state.clear_queue())

    def test_persistence_round_trip_keeps_paths_and_drops_stale(self):
        state = _state(["A", "B", "C"])
        state.enqueue_item("C")
        payload = state.to_dict()
        self.assertEqual(payload["custom_queue"], ["C"])
        # Simula uma sessão salva com um caminho que não existe mais.
        payload["custom_queue"] = ["C", "GHOST"]
        restored = PlaylistState.from_dict(payload)
        self.assertEqual(restored.custom_queue, ["C"])

    def test_autodj_session_round_trip_preserves_source_and_dynamic_queue(self):
        state = _state(["A", "C"])
        state.autodj_session = True
        state.autodj_source_title = "Origem"
        state.autodj_source_items = ["A", "B", "C", "D"]
        state.autodj_source_labels = ["Artista A — A", "Artista B — B", "Artista C — C", "Artista D — D"]
        state.autodj_remaining_items = ["B", "D"]
        state.autodj_history = ["A"]
        state.autodj_preparation_paused = True
        state.playback_gain_db = -3.5

        restored = PlaylistState.from_dict(state.to_dict())

        self.assertTrue(restored.autodj_session)
        self.assertEqual(restored.autodj_source_title, "Origem")
        self.assertEqual(restored.autodj_remaining_items, ["B", "D"])
        self.assertEqual(restored.autodj_history, ["A"])
        self.assertTrue(restored.autodj_preparation_paused)
        self.assertEqual(restored.playback_gain_db, -3.5)

    def test_queue_paths_prunes_stale_entries(self):
        state = _state(["A", "B", "C"])
        state.enqueue_item("B")
        state.enqueue_item("C")
        # B some da playlist sem passar pela API da fila.
        state.items.remove("B")
        state.refresh_browser_item_labels()
        self.assertEqual(state.queue_paths(), ["C"])
        self.assertEqual(state.custom_queue, ["C"])

    def test_remove_queue_entry(self):
        state = _state(["A", "B", "C"])
        state.enqueue_item("B")
        state.enqueue_item("C")
        self.assertEqual(state.remove_queue_entry(0), "B")
        self.assertEqual(state.custom_queue, ["C"])
        self.assertIsNone(state.remove_queue_entry(5))

    def test_dequeue_item_toggles_off(self):
        state = _state(["A", "B", "C"])
        state.enqueue_item("B")
        self.assertTrue(state.is_queued("B"))
        self.assertTrue(state.dequeue_item("B"))
        self.assertFalse(state.is_queued("B"))
        self.assertEqual(state.custom_queue, [])
        # Remover algo que não está na fila é no-op.
        self.assertFalse(state.dequeue_item("B"))

    def test_move_queue_entry(self):
        state = _state(["A", "B", "C", "D"])
        state.enqueue_item("B")
        state.enqueue_item("C")
        state.enqueue_item("D")
        # Desce o primeiro (B) para a posição 1.
        self.assertEqual(state.move_queue_entry(0, 1), 1)
        self.assertEqual(state.custom_queue, ["C", "B", "D"])
        # Sobe o último (D) para a posição 1.
        self.assertEqual(state.move_queue_entry(2, -1), 1)
        self.assertEqual(state.custom_queue, ["C", "D", "B"])
        # Fora dos limites não faz nada.
        self.assertIsNone(state.move_queue_entry(0, -1))
        self.assertIsNone(state.move_queue_entry(2, 1))

    def test_enqueue_does_not_reshuffle_remaining_order(self):
        state = _state(["A", "B", "C", "D"])
        state.shuffle_enabled = True
        state.reset_playback_order(preferred_index=0)
        order_before = list(state.playback_order)
        # Enfileira um item novo (força append) e confere que a ordem existente
        # é preservada, apenas estendida com o novo índice.
        state.enqueue_item("Z")
        self.assertEqual(state.playback_order[: len(order_before)], order_before)
        self.assertEqual(len(state.playback_order), len(state.items))

    def test_shuffle_history_supports_backward_and_forward_navigation(self):
        state = _state(["A", "B", "C", "D"])
        state.shuffle_enabled = True
        state.reset_playback_order(preferred_index=0)
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0

        second = state.move_in_playback_order(1)
        third = state.move_in_playback_order(1)
        self.assertIsNotNone(second)
        self.assertIsNotNone(third)
        self.assertNotEqual(second, "A")
        self.assertNotEqual(third, second)

        # Volta duas vezes pelo histórico real do aleatório (sem travar no índice 0).
        self.assertEqual(state.move_in_playback_order(-1), second)
        self.assertEqual(state.move_in_playback_order(-1), "A")
        self.assertIsNone(state.move_in_playback_order(-1))

        # Avança de volta pelo histórico já tocado antes de pegar a 4ª faixa inédita.
        self.assertEqual(state.move_in_playback_order(1), second)
        self.assertEqual(state.move_in_playback_order(1), third)
        fourth = state.move_in_playback_order(1)
        self.assertEqual({ "A", second, third, fourth }, {"A", "B", "C", "D"})

    def _shuffled_state(self, paths):
        state = _state(paths)
        state.shuffle_enabled = True
        state.playback_order = list(range(len(paths)))
        state.playback_order_position = 0
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0
        return state

    def test_shuffle_previous_goes_back_to_the_track_heard_before(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")

    def test_shuffle_previous_skips_the_track_that_failed_to_play(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        # A tocou; B foi escolhida e falhou; o programa pulou para C.
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertTrue(state.forget_failed_shuffle_entry("B", 1))
        self.assertEqual(state.move_in_playback_order(1), "C")

        # Anterior volta para o que foi ouvido (A), não para B.
        self.assertEqual(state.move_in_playback_order(-1), "A")
        # E Próximo refaz o mesmo caminho ouvido.
        self.assertEqual(state.move_in_playback_order(1), "C")

    def test_shuffle_failure_while_going_back_keeps_going_back(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        for expected in ("B", "C", "D"):
            self.assertEqual(state.move_in_playback_order(1), expected)
        # Em D, Anterior escolhe C, que agora falha: o recuo continua até B.
        self.assertEqual(state.move_in_playback_order(-1), "C")
        self.assertTrue(state.forget_failed_shuffle_entry("C", -1))
        self.assertEqual(state.move_in_playback_order(-1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")
        # Avançando de novo, o caminho ouvido segue sem a faixa que falhou.
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.move_in_playback_order(1), "D")

    def test_shuffle_failure_while_going_forward_through_history(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        for expected in ("B", "C"):
            self.assertEqual(state.move_in_playback_order(1), expected)
        self.assertEqual(state.move_in_playback_order(-1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")
        # Refazendo o caminho, B falha: o avanço segue para C.
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertTrue(state.forget_failed_shuffle_entry("B", 1))
        self.assertEqual(state.move_in_playback_order(1), "C")
        self.assertEqual(state.move_in_playback_order(-1), "A")

    def test_shuffle_previous_at_the_first_heard_track_does_not_jump_to_a_random_one(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")
        # Sem repetir tudo, não há nada ouvido antes de A.
        self.assertIsNone(state.peek_in_playback_order(-1))
        self.assertIsNone(state.move_in_playback_order(-1))
        self.assertEqual(state.current_media_path, "A")
        self.assertEqual(state.shuffle_history, ["A", "B"])

    def test_shuffle_previous_at_the_start_wraps_to_the_end_with_repeat_all(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")

        # Repetindo tudo, Anterior no começo do histórico vai à última da ordem.
        self.assertEqual(state.peek_in_playback_order(-1, wrap=True), "D")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "D")
        self.assertEqual(state.playback_order_position, 3)
        # E segue recuando pela ordem aleatória.
        self.assertEqual(state.peek_in_playback_order(-1, wrap=True), "C")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "C")
        # Próximo refaz o caminho de volta até onde se estava.
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "D")
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "A")
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "B")

    def test_shuffle_previous_wraps_with_repeat_all_after_the_history_limit(self):
        paths = [f"T{number:03d}" for number in range(250)]
        state = self._shuffled_state(paths)
        for expected in paths[1:]:
            self.assertEqual(state.move_in_playback_order(1), expected)
        self.assertEqual(len(state.shuffle_history), 200)
        for _step in range(199):
            state.move_in_playback_order(-1)
        self.assertEqual(state.shuffle_history_cursor, 0)
        self.assertEqual(state.current_media_path, "T050")

        # Sem repetir tudo, o começo do histórico é o limite.
        self.assertIsNone(state.peek_in_playback_order(-1))
        # Repetindo tudo, recua pela ordem: a faixa antes desta, que já tocou.
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "T049")
        self.assertEqual(state.shuffle_history_cursor, 0)
        self.assertEqual(len(state.shuffle_history), 200)
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "T050")

    def test_shuffle_previous_past_an_earlier_lap_wraps_to_the_last_track_of_the_current_order(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        for expected in ("B", "C", "D"):
            self.assertEqual(state.move_in_playback_order(1, wrap=True), expected)
        # A segunda volta sai embaralhada como C, A, D, B.
        with unittest.mock.patch(
            "player.playlists.models.random.shuffle",
            side_effect=lambda indices: indices.__setitem__(slice(None), [2, 0, 3, 1]),
        ):
            self.assertEqual(state.move_in_playback_order(1, wrap=True), "C")
        for expected in ("A", "D", "B"):
            self.assertEqual(state.move_in_playback_order(1, wrap=True), expected)
        for _step in range(7):
            state.move_in_playback_order(-1, wrap=True)
        self.assertEqual(state.shuffle_history_cursor, 0)
        self.assertEqual(state.current_media_path, "A")

        # Este A foi ouvido na primeira volta: o lugar dele na ordem de agora
        # não diz nada. Anterior vai à última da ordem atual.
        self.assertEqual(state.peek_in_playback_order(-1, wrap=True), "B")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "B")
        self.assertEqual(state.shuffle_history_cursor, 0)
        # Daí, recua pela ordem atual.
        self.assertEqual(state.peek_in_playback_order(-1, wrap=True), "D")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "D")
        # E Próximo refaz o caminho até o começo do histórico.
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "B")
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "A")

    def test_shuffle_previous_after_picking_a_track_wraps_to_the_last_track_of_the_new_order(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "B")
        self.assertEqual(state.move_in_playback_order(1, wrap=True), "C")
        # Escolher D na lista refaz a ordem a partir dele: D, A, B, C.
        with unittest.mock.patch("player.playlists.models.random.shuffle", side_effect=lambda _indices: None):
            self.assertEqual(state.select_index(3), "D")
        for expected in ("C", "B", "A"):
            self.assertEqual(state.move_in_playback_order(-1, wrap=True), expected)
        self.assertEqual(state.shuffle_history_cursor, 0)

        self.assertEqual(state.peek_in_playback_order(-1, wrap=True), "C")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "C")
        self.assertEqual(state.playback_order_position, 3)

    def test_shuffle_previous_from_the_track_that_opened_the_current_order_wraps_to_its_end(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        with unittest.mock.patch("player.playlists.models.random.shuffle", side_effect=lambda _indices: None):
            self.assertEqual(state.select_index(2), "C")
        # O histórico guarda A e C; volta-se até A, ouvido na ordem anterior.
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "A")
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "D")
        # D entrou na ordem atual (C, A, B, D): recua por ela.
        self.assertEqual(state.move_in_playback_order(-1, wrap=True), "B")

    def test_forgetting_ignores_a_track_that_is_not_the_current_history_entry(self):
        state = self._shuffled_state(["A", "B", "C"])
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertFalse(state.forget_failed_shuffle_entry("C", 1))
        self.assertEqual(state.shuffle_history, ["A", "B"])
        state.shuffle_enabled = False
        self.assertFalse(state.forget_failed_shuffle_entry("B", 1))

    def test_autodj_next_in_shuffle_reorders_locally_without_skipping_tracks(self):
        state = _state(["A", "B", "C", "D", "E"])
        state.shuffle_enabled = True
        state.playback_order = [0, 1, 2, 3, 4]
        state.playback_order_position = 0
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0

        # AutoDJ escolheu a última faixa ("E", índice 4); ela deve ser trazida
        # para logo depois da atual, sem pular B, C e D.
        self.assertTrue(state.set_autodj_next("E"))
        self.assertEqual(state.move_in_playback_order(1), "E")
        remaining = {
            state.move_in_playback_order(1),
            state.move_in_playback_order(1),
            state.move_in_playback_order(1),
        }
        self.assertEqual(remaining, {"B", "C", "D"})
        self.assertIsNone(state.move_in_playback_order(1))

    def test_shuffle_wrap_does_not_repeat_current_track_when_multiple_items(self):
        state = _state(["A", "B"])
        state.shuffle_enabled = True
        state.playback_order = [0, 1]
        state.playback_order_position = 1
        state.current_index = 1
        state.current_media_path = "B"

        with unittest.mock.patch("player.playlists.models.random.shuffle", side_effect=lambda seq: seq.reverse()):
            # Se seq era [0, 1], reverse() deixa [1, 0], colocando a atual ("B") em 0;
            # a proteção deve trocar com a segunda posição para avançar para "A".
            next_track = state.move_in_playback_order(1, wrap=True)
        self.assertEqual(next_track, "A")

    def test_peek_in_playback_order_follows_shuffle_history(self):
        state = _state(["A", "B", "C", "D"])
        state.shuffle_enabled = True
        state.playback_order = [0, 2, 1, 3]
        state.playback_order_position = 0
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0

        self.assertEqual(state.move_in_playback_order(1), "C")
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.peek_in_playback_order(-1), "C")
        self.assertEqual(state.move_in_playback_order(-1), "C")
        # Estando de volta em "C", o próximo esperado pelo histórico deve ser "B".
        self.assertEqual(state.peek_in_playback_order(1), "B")
        self.assertEqual(state.peek_in_playback_order(-1), "A")
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.peek_in_playback_order(1), "D")

    def test_custom_queue_in_shuffle_reorders_locally_without_skipping_tracks(self):
        state = _state(["A", "B", "C", "D", "E"])
        state.shuffle_enabled = True
        state.playback_order = [0, 1, 2, 3, 4]
        state.playback_order_position = 0
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0

        # Enfileira "E" (no fim do sorteio); ela toca em seguida, mas B, C e D não são puladas.
        self.assertTrue(state.enqueue_item("E"))
        self.assertEqual(state.peek_in_playback_order(1), "E")
        self.assertEqual(state.move_in_playback_order(1), "E")
        remaining = {
            state.move_in_playback_order(1),
            state.move_in_playback_order(1),
            state.move_in_playback_order(1),
        }
        self.assertEqual(remaining, {"B", "C", "D"})
        self.assertIsNone(state.move_in_playback_order(1))


    def _remove_item(self, state, index):
        # O mesmo que a remoção da interface faz com a lista.
        state.items.pop(index)
        state.browser_item_labels.pop(index)
        state.refresh_browser_item_labels()

    def test_shuffle_previous_still_goes_to_the_heard_track_after_removing_an_earlier_item(self):
        state = self._shuffled_state(["A", "B", "C", "D", "E"])
        for expected in ("B", "C", "D"):
            self.assertEqual(state.move_in_playback_order(1), expected)
        # Remover "A" desloca as posições de B, C e D na lista.
        self._remove_item(state, 0)
        self.assertEqual(state.peek_in_playback_order(-1), "C")
        self.assertEqual(state.move_in_playback_order(-1), "C")
        self.assertEqual(state.move_in_playback_order(-1), "B")
        # A faixa removida sai do histórico: não há nada ouvido antes de B.
        self.assertIsNone(state.move_in_playback_order(-1))

    def test_shuffle_history_drops_a_removed_track_and_keeps_the_cursor_on_its_entry(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        for expected in ("B", "C"):
            self.assertEqual(state.move_in_playback_order(1), expected)
        self._remove_item(state, state.items.index("B"))
        self.assertEqual(state.move_in_playback_order(-1), "A")
        self.assertEqual(state.move_in_playback_order(1), "C")

    def test_shuffle_history_survives_moving_items(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        self.assertEqual(state.move_in_playback_order(1), "B")
        self.assertEqual(state.move_in_playback_order(1), "C")
        # Troca A e B de lugar, como "mover item" faz.
        state.items[0], state.items[1] = state.items[1], state.items[0]
        state.refresh_browser_item_labels()
        self.assertEqual(state.move_in_playback_order(-1), "B")
        self.assertEqual(state.move_in_playback_order(-1), "A")

    def test_reorder_items_keeps_the_shuffle_history_cursor(self):
        state = self._shuffled_state(["A", "B", "C", "D"])
        for expected in ("B", "C"):
            self.assertEqual(state.move_in_playback_order(1), expected)
        self.assertEqual(state.move_in_playback_order(-1), "B")
        state.reorder_items(["D", "C", "B", "A"])
        self.assertEqual(state.shuffle_history, ["A", "B", "C"])
        self.assertEqual(state.peek_in_playback_order(1), "C")
        self.assertEqual(state.peek_in_playback_order(-1), "A")


if __name__ == "__main__":
    unittest.main()
