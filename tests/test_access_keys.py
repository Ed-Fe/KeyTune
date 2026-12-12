"""Access keys (``&`` in a label) must not clash on the same screen, in any language.

wx runs Alt+letter on the first visible control with that key, and a button is
pressed right away, so two controls sharing a key on one screen make one of
them unreachable (or press the wrong button). The labels are checked straight
from the translation catalogs, which is where an English or Spanish clash would
appear. Each screen lists the labels with an access key that are visible
together; the main window's tabs also share the window with the menu bar and
the lyrics panel.
"""

import importlib.util
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]


def _load_catalogs():
    spec = importlib.util.spec_from_file_location("keytune_i18n_tool", REPO_ROOT / "scripts" / "i18n.py")
    tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tool)
    catalogs = {"pt_BR": None}
    for language in ("en", "es"):
        path = REPO_ROOT / "locale" / language / "LC_MESSAGES" / "keytune.po"
        catalogs[language] = tool._parse_po(path.read_text(encoding="utf-8"))
    return catalogs


def access_key(label):
    """The letter after a single ``&`` (``&&`` is a literal ampersand), lowercased."""
    index = 0
    while index < len(label) - 1:
        if label[index] == "&":
            if label[index + 1] == "&":
                index += 2
                continue
            return label[index + 1].casefold()
        index += 1
    return None


MENU_BAR = ["&Arquivo", "&Reprodução", "&Exibir", "&Biblioteca", "A&bas", "Con&figurações", "A&juda"]
LYRICS_PANEL = ["&Copiar letra completa", "Ler a &linha atual"]
HISTORY_DIALOG = ["&Ver", "&Filtrar por texto", "&Reproduzir", "&Limpar histórico", "F&echar"]
AUTODJ_PANEL = ["Trocar pró&xima", "&Recalcular sequência", "&Pausar preparação", "&Encerrar AutoDJ"]

# (screen, labels added by the shortcut pass, other labels with a key on that screen)
SCREENS = [
    (
        "Rádios",
        ["B&uscar rádio ou colar endereço:", "&Onde buscar:"],
        ["Adicionar rádio &manualmente...", "Adicionar rádio ao &diretório...", "&Ações..."] + MENU_BAR + LYRICS_PANEL,
    ),
    (
        "KeyTube",
        ["B&uscar ou colar link:", "&Onde buscar:", "&Tipo:"],
        [
            # The connect button reads one of the first two, depending on the account.
            "&Conectar conta...",
            "Atualizar ace&sso...",
            "&Desconectar conta",
            "Atuali&zar biblioteca",
            "&Nova playlist...",
            "&Ações...",
        ]
        + MENU_BAR
        + LYRICS_PANEL,
    ),
    (
        "Equalizador",
        ["Prese&t:", "Descr&ição do preset:", "Replay&Gain"],
        [
            "Usar um equalizador só para esta a&ba",
            "Ativar &equalizador",
            "&Novo...",
            "&Editar...",
            "&Salvar cópia...",
            "&Duplicar...",
            "E&xcluir",
            "Efeito es&pecial",
            "&Compressor",
            "Nor&malizar volume",
            "P&ular silêncio",
        ]
        + MENU_BAR
        + LYRICS_PANEL,
    ),
    (
        "Podcasts",
        ["B&uscar podcast ou colar endereço do feed:", "Buscar &por:"],
        [
            "&Importar assinaturas (OPML)...",
            "E&xportar assinaturas (OPML)...",
            "&Ações...",
        ]
        + MENU_BAR
        + LYRICS_PANEL,
    ),
    ("Editor de preset", ["&Pré-amplificação:"], ["&Salvar", "&Cancelar"]),
    (
        "Conectar ao YouTube",
        ["Entrar pelo navegador do &KeyTune", "Como &funciona"],
        [
            "&Informar manualmente (arquivo ou texto)",
            "&Exportar do navegador instalado",
            "&Navegador:",
            "&Dados copiados do navegador (opcional):",
            "&Arquivo de conexão:",
            "&Procurar...",
            "Co&mo exportar os cookies...",
            "&Conectar",
        ],
    ),
    (
        "Editor de tags",
        [
            "&Título",
            "&Artista",
            "Ál&bum",
            "&Número da faixa",
            "Numerar as faixas na &ordem da lista",
            "&Capa:",
            "Escolher &imagem...",
        ],
        ["&Salvar"],
    ),
    (
        "Preferências > Acessibilidade",
        ["O&uvir o som", "Escolher um a&rquivo para o som...", "&Voltar ao som original"],
        [
            "Ativar a&núncios de acessibilidade",
            "&Interromper a fala do leitor de tela",
            "Falar os avisos de &eventos com o KeyTune ativo",
            "&Avisos que falam:",
            "T&ocar sons de aviso",
            "Vo&lume dos sons de aviso",
            "Sons que &tocam:",
            "&Salvar",
            "&Cancelar",
        ],
    ),
    # The remove button reads "Re&mover do histórico" in Recentes and Mais
    # tocadas and "Re&mover entrada" in Todas as reproduções.
    (
        "Histórico de reprodução (Recentes, Mais tocadas)",
        ["&Adicionar à fila", "Re&mover do histórico"] + HISTORY_DIALOG,
        [],
    ),
    (
        "Histórico de reprodução (Todas as reproduções)",
        ["&Adicionar à fila", "Re&mover entrada"] + HISTORY_DIALOG,
        [],
    ),
    (
        "Painel de letras",
        ["Ler a &linha atual"],
        ["&Copiar letra completa"]
        + MENU_BAR
        + AUTODJ_PANEL
        + [
            # Any tab can be on screen next to the lyrics panel.
            "B&uscar rádio ou colar endereço:",
            "&Onde buscar:",
            "Adicionar rádio &manualmente...",
            "B&uscar ou colar link:",
            "&Tipo:",
            "Prese&t:",
            "Descr&ição do preset:",
        ],
    ),
]


class AccessKeyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.catalogs = _load_catalogs()

    def _label(self, language, msgid):
        catalog = self.catalogs[language]
        if catalog is None:
            return msgid
        translated = catalog.get(msgid)
        self.assertTrue(translated, f"{msgid!r} has no {language} translation")
        return translated

    def test_new_labels_have_an_access_key_in_every_language(self):
        for screen, new_labels, _others in SCREENS:
            for language in self.catalogs:
                for msgid in new_labels:
                    with self.subTest(screen=screen, language=language, label=msgid):
                        self.assertIsNotNone(access_key(self._label(language, msgid)))

    def test_new_access_keys_do_not_clash(self):
        for screen, new_labels, others in SCREENS:
            for language in self.catalogs:
                with self.subTest(screen=screen, language=language):
                    new_keys = [access_key(self._label(language, msgid)) for msgid in new_labels]
                    self.assertEqual(len(new_keys), len(set(new_keys)), new_keys)
                    other_keys = {
                        access_key(self._label(language, msgid)) for msgid in others if msgid not in new_labels
                    }
                    self.assertFalse(set(new_keys) & other_keys, (new_keys, sorted(k for k in other_keys if k)))

    def test_access_key_parsing(self):
        self.assertEqual(access_key("B&uscar"), "u")
        self.assertEqual(access_key("Rock && &Roll"), "r")
        self.assertIsNone(access_key("Sem atalho"))


if __name__ == "__main__":
    unittest.main()
