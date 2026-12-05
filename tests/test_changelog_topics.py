import pathlib
import sys
import unittest


SRC_ROOT = pathlib.Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.changelog_topics import parse_topics


class ChangelogTopicsTests(unittest.TestCase):
    def test_groups_use_heading_level_and_keep_their_own_text(self):
        topics = parse_topics(
            "Notas de teste.\n\n## [3.0.0] - 2026-12-05\n\n"
            "Introdução.\n\n### Adicionado\n\nNota geral.\n\n"
            "#### Reprodução\n- Mude uma opção.\n  Continue por aqui.\n\n"
            "#### KeyTube\n- Outro item.\n\n### Corrigido\n- Uma falha."
        )
        self.assertIn("Notas de teste.\n\n", topics.body)
        self.assertIn("Introdução.", topics.body)
        self.assertNotIn("3.0.0", topics.body)
        added, fixed = topics.children
        self.assertEqual((added.title, added.body), ("Adicionado", "Nota geral."))
        self.assertEqual([child.title for child in added.children], ["Reprodução", "KeyTube"])
        self.assertIn("\n  Continue por aqui.", added.children[0].body)
        self.assertEqual((fixed.title, fixed.body), ("Corrigido", "- Uma falha."))

    def test_flat_notes_still_read_as_plain_notes(self):
        markdown = "Resumo antigo.\n\n- Primeira mudança.\n- Segunda mudança."
        topics = parse_topics(markdown)
        self.assertEqual(topics.body, markdown)
        self.assertEqual(topics.children, [])

    def test_fenced_headings_do_not_create_topics(self):
        topics = parse_topics("### Código C#\n~~~markdown\n### Literal\n~~~\n\n### A seguir ###\nTexto")
        self.assertEqual([topic.title for topic in topics.children], ["Código C#", "A seguir"])
        self.assertIn("### Literal", topics.children[0].body)


if __name__ == "__main__":
    unittest.main()
