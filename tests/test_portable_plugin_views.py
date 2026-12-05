import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.plugins.portable_views import ViewContractError, parse_view


OPTIONS = [{"id": "first", "label": "Primeira faixa"}, {"id": "second", "label": "Segunda faixa"}]


def screen(controls):
    return {"version": 1, "id": "search", "title": "Busca", "controls": controls}


def control(kind, *, id="searchField", label="Pesquisar mídia", **values):
    return {"id": id, "kind": kind, "label": label, **values}


class PortableViewTests(unittest.TestCase):
    def test_layout_order_and_typed_event_values(self):
        view = parse_view(screen([
            control("heading", id="heading"), control("text"), control("checkbox", id="filter"),
            control("select", id="sort", value="first", options=OPTIONS),
            control("list", id="results", options=OPTIONS), control("button", id="go"),
        ]))
        self.assertEqual([c.id for c in view.controls], ["heading", "searchField", "filter", "sort", "results", "go"])
        self.assertEqual(view.event("go", "activate"), {"viewId": "search", "controlId": "go", "type": "activate"})
        self.assertEqual(view.event("searchField", "change", "rádio")["value"], "rádio")
        self.assertIs(view.event("filter", "change", False)["value"], False)
        self.assertEqual(view.event("sort", "change", "second")["value"], "second")
        self.assertIsNone(view.controls[4].value)

    def test_backend_rejects_wrong_kind_unknown_control_and_disabled_action(self):
        view = parse_view(screen([control("checkbox", id="flag"), control("button", id="go", enabled=False)]))
        for action in [("flag", "change", 1), ("flag", "activate", None), ("go", "activate", None),
                       ("missing", "change", False)]:
            with self.subTest(action=action), self.assertRaises(ViewContractError):
                view.event(*action)

    def test_rejects_embedded_native_access_unknown_fields_and_bad_labels(self):
        for invalid in [control("html"), control("external", url="https://example.invalid"),
                        control("button", onClick="runArbitraryCode"), control("text", enabled=1),
                        control("text", value=None), control("label", label=" "),
                        control("button", label="\u202eOpen"), control("text", label="\u200b")]:
            with self.subTest(invalid=invalid), self.assertRaises(ViewContractError):
                parse_view(screen([invalid]))

    def test_bounds_and_unique_option_and_control_ids(self):
        view = parse_view(screen([control("select", value="first", options=OPTIONS)]))
        with self.assertRaises(ViewContractError):
            view.event("searchField", "change", "unknown")
        for controls in [
            [control("text"), control("button")],
            [control("text", value="🙂" * 257)],
            [control("list", options=OPTIONS + OPTIONS)],
            [control("select", options=OPTIONS)],
            [control("label", id=f"label{i}") for i in range(33)],
            [control("list", id=f"list{i}", options=[{"id": f"row{j}", "label": "a" * 120}
                                                  for j in range(30)]) for i in range(3)],
        ]:
            with self.subTest(count=len(controls)), self.assertRaises(ViewContractError):
                parse_view(screen(controls))
