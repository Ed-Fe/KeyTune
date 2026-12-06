"""Bounded native view descriptions. This is not a plugin executor or permission API."""

from dataclasses import dataclass
import re
import unicodedata

_MAX_CONTROLS = 32
_MAX_OPTIONS = 30
_MAX_LABEL = 120
_MAX_TEXT = 512
_MAX_TOTAL_TEXT = 8192
_ID = re.compile(r"[A-Za-z][A-Za-z0-9_-]{0,47}", re.ASCII)
_KINDS = {"heading", "label", "text", "checkbox", "button", "select", "list"}


class ViewContractError(ValueError):
    """The sender supplied a malformed view or event; do not render any of it."""


def _require(condition, reason):
    if not condition:
        raise ViewContractError(reason)


def _identifier(value):
    _require(isinstance(value, str) and _ID.fullmatch(value), "Invalid view identifier")
    return value


def _units(value):
    return len(value.encode("utf-16-le", errors="surrogatepass")) // 2


def _visible(value, maximum, *, nonempty=True):
    _require(
        isinstance(value, str) and _units(value) <= maximum
        and not any(unicodedata.category(c) in {"Cc", "Cs", "Zl", "Zp"}
                    or 0x202A <= ord(c) <= 0x202E or 0x2066 <= ord(c) <= 0x2069
                    for c in value),
        "Invalid visible text",
    )
    if nonempty:
        _require(any(not c.isspace() and unicodedata.category(c) != "Cf" for c in value),
                 "Missing accessible label")
    return value


def _shape(value, required, allowed=()):
    _require(isinstance(value, dict) and required <= value.keys() <= required.union(allowed),
             "Unknown or missing view field")


@dataclass(frozen=True)
class Option:
    id: str
    label: str


@dataclass(frozen=True)
class Control:
    id: str
    kind: str
    label: str
    enabled: bool = True
    value: str | bool | None = None
    options: tuple[Option, ...] = ()


@dataclass(frozen=True)
class PortableView:
    id: str
    title: str
    controls: tuple[Control, ...]

    def event(self, control_id, kind, value=None):
        """Generate a JSON-compatible action belonging to this installed view."""
        control = next((c for c in self.controls if c.id == control_id), None)
        _require(control is not None and control.enabled, "Control is unavailable")
        if kind == "activate":
            _require(control.kind == "button" and value is None, "Invalid activation")
            return {"viewId": self.id, "controlId": control.id, "type": kind}
        _require(kind == "change", "Invalid event type")
        if control.kind == "text":
            value = _visible(value, _MAX_TEXT, nonempty=False)
        elif control.kind == "checkbox":
            _require(type(value) is bool, "Invalid checkbox value")
        elif control.kind in {"select", "list"}:
            _require(isinstance(value, str) and any(o.id == value for o in control.options),
                     "Unknown option")
        else:
            raise ViewContractError("Control does not accept changes")
        return {"viewId": self.id, "controlId": control.id, "type": kind, "value": value}


def parse_view(raw: object) -> PortableView:
    """Validate a decoded JSON tree on the host before constructing any controls."""
    _shape(raw, {"version", "id", "title", "controls"})
    _require(type(raw["version"]) is int and raw["version"] == 1, "Unsupported view version")
    view_id = _identifier(raw["id"])
    title = _visible(raw["title"], _MAX_LABEL)
    budget = _units(title)
    controls = raw["controls"]
    _require(isinstance(controls, list) and 0 < len(controls) <= _MAX_CONTROLS, "Invalid control count")
    parsed = []
    seen = set()
    for item in controls:
        required = {"id", "kind", "label"}
        _shape(item, required, {"enabled", "value", "options"})
        kind = item["kind"]
        _require(isinstance(kind, str) and kind in _KINDS, "Unsupported control kind")
        allowed = {
            "heading": set(), "label": set(), "button": {"enabled"},
            "checkbox": {"enabled", "value"}, "text": {"enabled", "value"},
            "select": {"enabled", "value", "options"}, "list": {"enabled", "value", "options"},
        }[kind]
        _shape(item, required, allowed)
        control_id = _identifier(item["id"])
        _require(control_id not in seen, "Duplicate control ID")
        seen.add(control_id)
        label = _visible(item["label"], _MAX_LABEL)
        budget += _units(label)
        enabled = item.get("enabled", True)
        _require(type(enabled) is bool, "Invalid enabled state")
        value = item.get("value")
        options = []
        if kind == "text":
            value = _visible(item.get("value", ""), _MAX_TEXT, nonempty=False)
            budget += _units(value)
        elif kind == "checkbox":
            value = item.get("value", False)
            _require(type(value) is bool, "Invalid checkbox value")
        elif kind in {"select", "list"}:
            raw_options = item.get("options")
            _require(isinstance(raw_options, list) and 0 < len(raw_options) <= _MAX_OPTIONS,
                     "Invalid option count")
            option_ids = set()
            for entry in raw_options:
                _shape(entry, {"id", "label"})
                key = _identifier(entry["id"])
                _require(key not in option_ids, "Duplicate option ID")
                option_ids.add(key)
                option_label = _visible(entry["label"], _MAX_LABEL)
                budget += _units(option_label)
                options.append(Option(key, option_label))
            _require(
                (kind == "list" and value is None)
                or (isinstance(value, str) and value in option_ids),
                "Invalid selection",
            )
        _require(budget <= _MAX_TOTAL_TEXT, "View text budget exceeded")
        parsed.append(Control(control_id, kind, label, enabled, value, tuple(options)))
    return PortableView(view_id, title, tuple(parsed))


def build_wx_view(parent, sizer, raw, dispatch, *, control_widgets=None, keyboard_labels=False):
    """Render into a host-owned wx window/sizer on the UI thread; never load code.

    `dispatch` is a host callback that queues or coalesces events; it must not call a
    plugin interpreter synchronously on this thread. The host owns layout and focus.
    """
    import wx
    from ..accessibility import attach_named_accessible
    from ..i18n import _
    from ..reading_dialog import create_reading_field
    from ..widgets import ROW_BORDER

    view = parse_view(raw)

    def literal(value):
        # Plugin '&' is literal text, not a shortcut in the host's window.
        return value.replace("&", "&&")

    def append(widget):
        sizer.Add(widget, 0, wx.EXPAND | wx.BOTTOM, parent.FromDIP(ROW_BORDER))

    def emit(control, event_kind, value=None):
        try:
            event = view.event(control.id, event_kind, value)
        except ViewContractError:
            return  # Invalid control text (e.g. a paste with control characters).
        dispatch(event)

    for control in view.controls:
        caption = literal(control.label)
        if control.kind in {"heading", "label"}:
            if keyboard_labels:
                # NVDA users can reach and reread plugin output without screen review mode.
                name = _("Título da seção") if control.kind == "heading" else _("Texto do plugin")
                widget = create_reading_field(parent, name, control.label)
                widget.SetMinSize((-1, widget.GetCharHeight() + parent.FromDIP(20)))
                attach_named_accessible(widget, name=name, value_provider=widget.GetValue)
            else:
                widget = wx.StaticText(parent, label=caption)
            if control.kind == "heading":
                widget.SetFont(widget.GetFont().Bold())
        elif control.kind == "button":
            widget = wx.Button(parent, label=caption)
            widget.Bind(wx.EVT_BUTTON, lambda _event, c=control: emit(c, "activate"))
        elif control.kind == "checkbox":
            widget = wx.CheckBox(parent, label=caption)
            widget.SetValue(control.value)
            widget.Bind(wx.EVT_CHECKBOX, lambda e, c=control: emit(c, "change", e.IsChecked()))
        elif control.kind == "text":
            append(wx.StaticText(parent, label=caption))
            widget = wx.TextCtrl(parent, value=control.value)
            widget.SetMaxLength(_MAX_TEXT)
            widget.Bind(wx.EVT_TEXT, lambda e, c=control: emit(c, "change", e.GetString()))
        else:
            # On Windows, create the visible name immediately before its native input (MSAA).
            append(wx.StaticText(parent, label=caption))
            if control.kind == "select":
                widget = wx.Choice(parent, choices=[o.label for o in control.options])
                select_event = wx.EVT_CHOICE
            else:
                widget = wx.ListBox(parent, choices=[o.label for o in control.options], style=wx.LB_SINGLE)
                select_event = wx.EVT_LISTBOX
            position = next((i for i, o in enumerate(control.options) if o.id == control.value), None)
            if position is not None:
                widget.SetSelection(position)

            def selected(e, c=control):
                position = e.GetSelection()
                if 0 <= position < len(c.options):
                    emit(c, "change", c.options[position].id)

            widget.Bind(select_event, selected)
        widget.Enable(control.enabled)
        if control.kind not in {"heading", "label"}:
            widget.SetName(control.label)
            if control.kind in {"text", "select", "list"}:
                attach_named_accessible(widget, name=control.label)
        if control_widgets is not None and (keyboard_labels or control.kind not in {"heading", "label"}):
            control_widgets[control.id] = widget
        append(widget)
    return view
