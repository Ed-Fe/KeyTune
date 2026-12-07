import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.plugins.portable_views import ViewContractError, build_wx_view, parse_view


OPTIONS = [{"id": "first", "label": "Primeira faixa"}, {"id": "second", "label": "Segunda faixa"}]


def screen(controls):
    return {"version": 1, "id": "search", "title": "Busca", "controls": controls}


def control(kind, *, id="searchField", label="Pesquisar mídia", **values):
    return {"id": id, "kind": kind, "label": label, **values}


def parity_fixture():
    fixture_path = (Path(__file__).resolve().parents[1] / "android" / "app" / "src" /
                    "androidTest" / "assets" / "portable-view-parity.json")
    return json.loads(fixture_path.read_text(encoding="utf-8"))


class PortableViewTests(unittest.TestCase):
    def test_shared_android_windows_view_contract(self):
        fixture = parity_fixture()
        view = parse_view(fixture["view"])
        self.assertEqual([control.id for control in view.controls],
                         [control["id"] for control in fixture["view"]["controls"]])
        for event in fixture["events"]:
            with self.subTest(control=event["controlId"]):
                self.assertEqual(view.event(event["controlId"], event["type"], event.get("value")), event)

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


@unittest.skipUnless(sys.platform == "win32", "uses native Windows controls")
class PortableWxParityTest(unittest.TestCase):
    def test_native_controls_emit_same_actions_as_android(self):
        import wx

        fixture = parity_fixture()
        app = wx.App.Get() or wx.App()
        frame = wx.Frame(None)
        try:
            sizer = wx.BoxSizer(wx.VERTICAL)
            frame.SetSizer(sizer)
            events = []
            build_wx_view(frame, sizer, fixture["view"], events.append)
            widgets = [item.GetWindow() for item in sizer.GetChildren()]
            self.assertEqual([type(widget) for widget in widgets],
                             [wx.StaticText, wx.StaticText, wx.TextCtrl, wx.CheckBox, wx.Button])
            self.assertEqual(widgets[1].GetLabel(), "Pesquisar mídia")
            self.assertEqual(widgets[3].GetLabel(), "Somente áudio")
            self.assertEqual(events, [])

            text, checkbox, button = widgets[2:]
            text.SetValue("rádio")
            checkbox.SetValue(True)  # Programmatic initialization is not a user event.
            toggle = wx.CommandEvent(wx.wxEVT_CHECKBOX, checkbox.GetId())
            toggle.SetEventObject(checkbox)
            toggle.SetInt(1)
            checkbox.GetEventHandler().ProcessEvent(toggle)
            activate = wx.CommandEvent(wx.wxEVT_BUTTON, button.GetId())
            activate.SetEventObject(button)
            button.GetEventHandler().ProcessEvent(activate)
            self.assertEqual(events, fixture["events"])
        finally:
            frame.Destroy()
            app.ProcessPendingEvents()
