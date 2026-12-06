"""Native, host-owned window for a consented installed portable plugin view."""

from __future__ import annotations

import threading

import wx
import wx.lib.scrolledpanel

from ..i18n import _
from .portable_view_session import playback_view_snapshot, render_installed_view
from .portable_views import build_wx_view


class PortableViewDialog(wx.Dialog):
    def __init__(self, parent, runtime, store, package, *, frame, playback_allowed):
        super().__init__(parent, title=package.manifest.name, style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        self.runtime = runtime
        self.store = store
        self.package = package
        self.frame = frame
        self.playback_allowed = playback_allowed
        self.stopped = threading.Event()
        self.busy = False
        self.started = False
        self.values = {}
        self.display_labels = {}
        self.generation = 0
        self.panel = wx.Panel(self)
        self.layout = wx.BoxSizer(wx.VERTICAL)
        self.status = wx.StaticText(self.panel, label=_("Abrindo plugin…"))
        self.layout.Add(self.status, 0, wx.EXPAND | wx.ALL, 12)
        self.scroll = None
        self.close_button = wx.Button(self.panel, wx.ID_CLOSE, _("&Fechar"))
        self.close_button.Bind(wx.EVT_BUTTON, self._close)
        self.layout.Add(self.close_button, 0, wx.ALL | wx.ALIGN_RIGHT, 12)
        self.panel.SetSizer(self.layout)
        sizer = wx.BoxSizer(wx.VERTICAL)
        sizer.Add(self.panel, 1, wx.EXPAND)
        self.SetSizer(sizer)
        self.SetEscapeId(wx.ID_CLOSE)
        self.SetMinSize(self.FromDIP((480, 320)))
        self.SetSize(self.FromDIP((630, 450)))
        self.CentreOnParent()
        self.Bind(wx.EVT_CLOSE, self._close)
        self.close_button.SetFocus()
        self.Bind(wx.EVT_SHOW, self._on_show)

    def _on_show(self, event):
        if event.IsShown() and not self.started:
            self.started = True
            wx.CallAfter(self._render, None)
        event.Skip()

    def _close(self, _event):
        self.stopped.set()
        if self.IsModal():
            self.EndModal(wx.ID_CLOSE)

    def _render(self, event):
        if self.stopped.is_set() or self.busy:
            return
        self.busy = True
        self.status.SetLabel(_("Atualizando plugin…") if event else _("Abrindo plugin…"))
        self.status.Show()
        if self.scroll is not None:
            self.close_button.SetFocus()
            self.scroll.Disable()
        self.panel.Layout()
        try:
            playback = playback_view_snapshot(self.frame) if self.playback_allowed else None
        except Exception:
            playback = None
        state = {"event": event, "values": self.values.copy(), "playback": playback}
        threading.Thread(target=self._run, args=(state,), daemon=True).start()

    def _run(self, state):
        try:
            raw = render_installed_view(
                self.runtime, self.store, self.package, state,
                playback_allowed=self.playback_allowed, stopped=self.stopped,
            )
        except Exception:
            raw = None
        if not self.stopped.is_set():
            focus = state["event"]["controlId"] if state["event"] else None
            wx.CallAfter(self._finish, raw, focus)

    def _finish(self, raw, focus):
        if self.stopped.is_set():
            return
        self.busy = False
        if raw is None:
            self._show_failure()
            return
        self.generation += 1
        generation = self.generation
        widgets = {}
        scroll = wx.lib.scrolledpanel.ScrolledPanel(self.panel, style=wx.TAB_TRAVERSAL | wx.VSCROLL)
        column = wx.BoxSizer(wx.VERTICAL)
        scroll.SetSizer(column)
        try:
            view = build_wx_view(scroll, column, raw, lambda e: self._dispatch(generation, e),
                                 control_widgets=widgets, keyboard_labels=True)
        except Exception:
            scroll.Destroy()
            self._show_failure()
            return
        if self.scroll is not None:
            self.layout.Detach(self.scroll)
            self.scroll.Destroy()
        self.scroll = scroll
        self.layout.Insert(1, scroll, 1, wx.EXPAND | wx.LEFT | wx.RIGHT, self.FromDIP(12))
        self.values = {control.id: control.value for control in view.controls if control.value is not None}
        self.SetTitle(view.title)
        self.status.Hide()
        self.panel.Layout()
        scroll.SetupScrolling(scroll_x=False)
        labels = {c.id: c.label for c in view.controls if c.kind in {"heading", "label"}}
        changed_label = next((key for key, label in labels.items()
                              if key in self.display_labels and self.display_labels[key] != label), None)
        self.display_labels = labels
        target = widgets.get(changed_label or focus)
        if target is None or not target.IsEnabled():
            target = next((widget for widget in widgets.values() if widget.IsEnabled()), self.close_button)
        target.SetFocus()

    def _show_failure(self):
        self.status.SetLabel(_("Não foi possível abrir o plugin. O pacote pode ter mudado ou o runtime isolado pode estar indisponível."))
        self.status.Wrap(self.FromDIP(525))
        self.panel.Layout()
        self.close_button.SetFocus()
        wx.MessageBox(self.status.GetLabel(), _("Plugins"), wx.OK | wx.ICON_WARNING, self)

    def _dispatch(self, generation, event):
        if self.busy or self.stopped.is_set() or generation != self.generation:
            return
        if event["type"] == "change":
            self.values[event["controlId"]] = event["value"]
        elif event["type"] == "activate":
            self._render(event)
