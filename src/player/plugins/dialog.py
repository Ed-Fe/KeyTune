"""Keyboard-first plugin manager and permission consent dialogs."""

from __future__ import annotations

from pathlib import Path
import sys
import tempfile
import threading
import wx

from .. import interface_sounds
from ..constants import APP_VERSION
from ..i18n import _
from ..reading_dialog import add_reading_field, create_reading_field, show_reading_dialog
from .contract import WINDOWS_PLUGIN_HOST
from .installer import InstallationError, download_package, install_archive, uninstall_plugin, verify_archive
from .manifest import PERMISSION_DESCRIPTIONS, PluginPermission
from .marketplace import fetch_catalog
from .portable_archive import (
    MAX_ARCHIVE_BYTES as MAX_PORTABLE_ARCHIVE_BYTES, InactivePackage,
    inspect_package, list_inactive, remove_inactive, store_inactive,
)
from .portable_marketplace import download_for_review, fetch_portable_catalog, install_reviewed, plugin_matches, portable_compatibility, valid_portable_entry


_INSTALLATION_CANCELLED = object()

def _platform_names(platforms):
    return ", ".join(label for key, label in (("windows", "Windows"), ("android", "Android")) if key in platforms)


def _runtime_name(runtime):
    return "Python" if runtime == "python" else "JavaScript"


def _isolation_name(manifest):
    return {
        "process": _("Processo separado"),
        "in_process": _("No processo do player"),
        "sandbox": _("Sandbox"),
    }[manifest.isolation]



def permission_summary(manifest):
    if not manifest.permissions:
        return _("Nenhuma permissão especial.")
    return "\n".join(f"• {PERMISSION_DESCRIPTIONS[item]}" for item in sorted(manifest.permissions, key=lambda value: value.value))


def security_notice(manifest):
    if manifest.runtime == "javascript":
        return _("Este pacote requer o runtime JavaScript isolado e não é executado pelo host Python.")
    if manifest.isolation == "in_process":
        return _(
            "Este plugin será executado dentro do processo do KeyTune e terá o mesmo acesso do aplicativo ao computador. "
            "Ative somente código de um autor em quem você confia plenamente."
        )
    return _(
        "O processo separado evita que falhas comuns derrubem o player e não recebe variáveis de ambiente sensíveis. "
        "As permissões acima controlam a API do KeyTune, mas o plugin ainda pode usar Python normalmente e acessar o computador; "
        "este modo não é uma sandbox de segurança."
    )


def installation_summary(manifest, source):
    details = [
        _("Nome: {name}").format(name=manifest.name),
        _("Versão: {version}").format(version=manifest.version),
        _("Autor: {author}").format(author=manifest.author),
        _("Origem: {source}").format(source=source),
        _("Isolamento: {mode}").format(mode=_isolation_name(manifest)),
        _("Plataformas: {platforms}").format(platforms=_platform_names(manifest.platforms)),
        _("Runtime: {runtime}").format(runtime=_runtime_name(manifest.runtime)),
        _("API: {version}").format(version=manifest.api_version),
    ]
    if manifest.description:
        details.append(_("Descrição: {description}").format(description=manifest.description))
    if manifest.license:
        details.append(_("Licença: {license}").format(license=manifest.license))
    if manifest.homepage:
        details.append(_("Página: {homepage}").format(homepage=manifest.homepage))
    if manifest.network_origins:
        details.append(_("Origens de rede: {origins}").format(origins=", ".join(manifest.network_origins)))
    return _("{details}\n\nPermissões solicitadas:\n{permissions}\n\n{security_notice}").format(
        details="\n".join(details),
        permissions=permission_summary(manifest),
        security_notice=security_notice(manifest),
    )


class PermissionDialog(wx.Dialog):
    def __init__(self, parent, manifest):
        super().__init__(parent, title=_("Permissões do plugin"), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        panel = wx.Panel(self)
        root = wx.BoxSizer(wx.VERTICAL)
        warning = _("{name}, de {author}, solicita:\n\n{permissions}\n\n{security_notice}").format(
            name=manifest.name,
            author=manifest.author,
            permissions=permission_summary(manifest),
            security_notice=security_notice(manifest),
        )
        add_reading_field(
            panel, root, _("&Permissões solicitadas e aviso de segurança"), warning, border=12
        )
        buttons = wx.StdDialogButtonSizer()
        ok_button = wx.Button(panel, wx.ID_OK, _("&Ativar"))
        cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        ok_button.SetDefault()
        buttons.AddButton(ok_button)
        buttons.AddButton(cancel_button)
        buttons.Realize()
        root.Add(buttons, 0, wx.ALL | wx.EXPAND, 12)
        panel.SetSizer(root)
        frame = wx.BoxSizer(wx.VERTICAL)
        frame.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame); self.SetMinSize((620, 420)); self.SetEscapeId(wx.ID_CANCEL); self.CentreOnParent()


class InstallationConfirmationDialog(wx.Dialog):
    def __init__(self, parent, manifest, source, *, activate=True):
        super().__init__(parent, title=_("Confirmar instalação do plugin"), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        panel = wx.Panel(self)
        root = wx.BoxSizer(wx.VERTICAL)
        add_reading_field(
            panel, root, _("&Detalhes do plugin"), installation_summary(manifest, source), border=12
        )
        buttons = wx.StdDialogButtonSizer()
        install_button = wx.Button(panel, wx.ID_OK, _("&Instalar e ativar") if activate else _("&Instalar"))
        cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        install_button.SetDefault()
        buttons.AddButton(install_button)
        buttons.AddButton(cancel_button)
        buttons.Realize()
        root.Add(buttons, 0, wx.ALL | wx.EXPAND, 12)
        panel.SetSizer(root)
        frame = wx.BoxSizer(wx.VERTICAL)
        frame.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame); self.SetMinSize((660, 460)); self.SetEscapeId(wx.ID_CANCEL); self.CentreOnParent()


def marketplace_details(entry, installed_version=None, *, host=WINDOWS_PLUGIN_HOST, portable_runtime_available=False):
    status = (
        _("Atualização disponível (versão instalada: {version})").format(version=installed_version)
        if installed_version and installed_version != entry.version
        else (_("Já instalado") if installed_version else _("Disponível para instalar"))
    )
    error = _entry_issue(entry, host)
    if error:
        status = _("Incompatível: {reason}").format(reason=error)
    details = [
        _("Versão: {version}").format(version=entry.version),
        _("Autor: {author}").format(author=entry.author),
        _("Plataformas: {platforms}").format(platforms=_platform_names(entry.platforms)),
        _("Runtime: {runtime}").format(runtime=_runtime_name(entry.runtime)),
    ]
    if entry.api_version is not None:
        details.append(_("API: {version}").format(version=entry.api_version))
    if entry.minimum_keytune_version is not None:
        details.append(_("KeyTune mínimo: {version}").format(version=entry.minimum_keytune_version))
    if entry.description:
        details.append(_("Descrição: {description}").format(description=entry.description))
    if entry.runtime == "javascript" and not error and not portable_runtime_available:
        status += " " + _("O runtime portátil ainda não está disponível nesta versão do Windows.")
    details.extend((
        _("Status: {status}").format(status=status),
        _("Revisão do catálogo: {review}").format(review=_("Revisado") if entry.verified else _("Ainda não revisado")),
    ))
    return "\n".join(details)


def _entry_issue(entry, host=WINDOWS_PLUGIN_HOST):
    if entry.runtime != "javascript":
        return entry.compatibility_error(**host)
    if not valid_portable_entry(entry):
        return _("A entrada não pertence ao catálogo de plugins portáteis.")
    return portable_compatibility(entry)


class MarketplaceDialog(wx.Dialog):
    def __init__(self, parent, entries, installed_versions, *, selected_plugin_id=None, load_warnings=(), portable_runtime_available=False):
        super().__init__(parent, title=_("Marketplace de plugins"), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        self.catalog_entries = list(entries)
        self.portable_runtime_available = portable_runtime_available
        self.entries = []
        self.installed_versions = dict(installed_versions)

        panel = wx.Panel(self)
        root = wx.BoxSizer(wx.VERTICAL)
        for warning in load_warnings:
            root.Add(wx.StaticText(panel, label=warning), 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        root.Add(wx.StaticText(panel, label=_("&Buscar plugins:")), 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        self.search = wx.TextCtrl(panel)
        self.search.SetName(_("Buscar plugins no marketplace"))
        root.Add(self.search, 0, wx.ALL | wx.EXPAND, 12)
        root.Add(wx.StaticText(panel, label=_("&Plugins disponíveis:")), 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        self.items = wx.ListBox(panel, choices=[], style=wx.LB_SINGLE)
        self.items.SetName(_("Plugins disponíveis no marketplace"))
        root.Add(self.items, 1, wx.ALL | wx.EXPAND, 12)
        root.Add(wx.StaticText(panel, label=_("&Detalhes do plugin:")), 0, wx.LEFT | wx.RIGHT, 12)
        self.details = create_reading_field(panel, _("Detalhes do plugin selecionado"))
        self.details.SetMinSize((600, 130))
        root.Add(self.details, 0, wx.ALL | wx.EXPAND, 12)

        buttons = wx.StdDialogButtonSizer()
        install_button = wx.Button(panel, wx.ID_OK, _("&Instalar e ativar"))
        cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        install_button.SetDefault()
        self.install_button = install_button
        install_button.Disable()
        buttons.AddButton(install_button)
        buttons.AddButton(cancel_button)
        buttons.Realize()
        root.Add(buttons, 0, wx.ALL | wx.EXPAND, 12)

        panel.SetSizer(root)
        frame = wx.BoxSizer(wx.VERTICAL)
        frame.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame); self.SetMinSize((640, 460)); self.SetEscapeId(wx.ID_CANCEL); self.CentreOnParent()
        self.items.Bind(wx.EVT_LISTBOX, self._on_selection_changed)
        self.search.Bind(wx.EVT_TEXT, lambda _event: self._filter())
        self._filter(selected_plugin_id)

    def _filter(self, preferred_id=None):
        previous = self.selected_entry()
        wanted = preferred_id or ((previous.runtime, previous.id) if previous else None)
        self.entries = [entry for entry in self.catalog_entries if plugin_matches(entry, self.search.GetValue())]
        self.items.Set([f"{entry.name} {entry.version} ({_runtime_name(entry.runtime)})" for entry in self.entries])
        if self.entries:
            self.items.SetSelection(next((i for i, entry in enumerate(self.entries) if (entry.runtime, entry.id) == wanted or entry.id == wanted), 0))
        self._update_details()

    def selected_entry(self):
        selection = self.items.GetSelection()
        return self.entries[selection] if 0 <= selection < len(self.entries) else None

    def _on_selection_changed(self, _event):
        self._update_details()

    def _update_details(self):
        entry = self.selected_entry()
        empty = _("Nenhum plugin corresponde à busca.") if self.catalog_entries else _("Nenhum plugin disponível no catálogo.")
        self.details.SetValue(marketplace_details(entry, self.installed_versions.get((entry.runtime, entry.id)), portable_runtime_available=self.portable_runtime_available) if entry else empty)
        self.install_button.SetLabel(_("&Instalar") if entry and entry.runtime == "javascript" else _("&Instalar e ativar"))
        self.install_button.Enable(entry is not None and not _entry_issue(entry))


class PluginManagerDialog(wx.Dialog):
    def __init__(self, parent, service):
        super().__init__(parent, title=_("Gerenciador de plugins"), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        self.service = service
        self._marketplace_entries = []
        self._marketplace_warnings = []
        self.portable_store = self.service.plugins_dir.parent / "portable-plugin-archives"
        from .portable_windows_runtime import PortableWindowsViewRuntime
        self.portable_runtime = PortableWindowsViewRuntime()
        self.portable_runtime_available = self.portable_runtime.available()
        panel = wx.Panel(self)
        root = wx.BoxSizer(wx.VERTICAL)
        root.Add(wx.StaticText(panel, label=_("P&lugins instalados:")), 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        self.items = wx.ListCtrl(panel, style=wx.LC_REPORT | wx.LC_SINGLE_SEL)
        self.items.SetName(_("Lista de plugins instalados"))
        for index, (label, width) in enumerate(((_("Plugin"), 210), (_("Versão"), 90), (_("Estado"), 120), (_("Isolamento"), 120))):
            self.items.InsertColumn(index, label, width=width)
        root.Add(self.items, 1, wx.ALL | wx.EXPAND, 12)
        actions = wx.BoxSizer(wx.HORIZONTAL)
        self.open_plugin = wx.Button(panel, label=_("Abrir plu&gin"))
        self.toggle = wx.Button(panel, label=_("&Ativar ou desativar"))
        self.permissions = wx.Button(panel, label=_("Ver &permissões"))
        self.install = wx.Button(panel, label=_("&Instalar pacote..."))
        self.remove = wx.Button(panel, label=_("&Remover"))
        self.marketplace = wx.Button(panel, label=_("Abrir &marketplace"))
        for button in (self.open_plugin, self.toggle, self.permissions, self.install, self.remove, self.marketplace): actions.Add(button, 0, wx.RIGHT, 8)
        root.Add(actions, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 12)
        close_button = wx.Button(panel, wx.ID_CLOSE, _("&Fechar"))
        close_button.SetDefault()
        root.Add(close_button, 0, wx.ALL | wx.ALIGN_RIGHT, 12)
        panel.SetSizer(root)
        frame = wx.BoxSizer(wx.VERTICAL)
        frame.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame); self.SetMinSize((760, 520)); self.SetEscapeId(wx.ID_CLOSE); self.CentreOnParent()
        self.open_plugin.Bind(wx.EVT_BUTTON, self._on_open_plugin)
        self.toggle.Bind(wx.EVT_BUTTON, self._on_toggle)
        self.permissions.Bind(wx.EVT_BUTTON, self._on_permissions)
        self.install.Bind(wx.EVT_BUTTON, self._on_install)
        self.remove.Bind(wx.EVT_BUTTON, self._on_remove)
        self.marketplace.Bind(wx.EVT_BUTTON, self._on_marketplace)
        close_button.Bind(wx.EVT_BUTTON, lambda _event: self.EndModal(wx.ID_CLOSE))
        self.items.Bind(wx.EVT_LIST_ITEM_SELECTED, self._selection_changed)
        self.items.Bind(wx.EVT_LIST_ITEM_DESELECTED, self._selection_changed)
        self.items.Bind(wx.EVT_LIST_ITEM_ACTIVATED, self._on_open_plugin)
        self._refresh()

    def _selection_changed(self, event):
        plugin = self._selected()
        self.open_plugin.Enable(self._can_open_portable(plugin))
        self.toggle.Enable(plugin is not None and not isinstance(plugin, InactivePackage))
        self.permissions.Enable(plugin is not None)
        self.remove.Enable(plugin is not None)
        if event:
            event.Skip()

    def _refresh(self):
        self._plugins = list(self.service.discover()); self.items.DeleteAllItems()
        try:
            self._plugins.extend(list_inactive(self.portable_store, keytune_version=APP_VERSION))
        except (OSError, ValueError):
            pass
        for plugin in self._plugins:
            name = _("{} (portátil)").format(plugin.manifest.name) if isinstance(plugin, InactivePackage) else plugin.manifest.name
            row = self.items.InsertItem(self.items.GetItemCount(), name)
            self.items.SetItem(row, 1, plugin.manifest.version)
            if isinstance(plugin, InactivePackage):
                self.items.SetItem(row, 2, _("Disponível para abrir") if self._can_open_portable(plugin) else _("Instalado, inativo"))
                self.items.SetItem(row, 3, _("Sandbox"))
                continue
            runtime = self.service.runtimes.get(plugin.manifest.id)
            if runtime is not None and runtime.error:
                state = _("Falhou")
            elif runtime is not None and runtime.process is not None and not runtime.ready.is_set():
                state = _("Inicializando")
            else:
                state = _("Ativado") if plugin.enabled else _("Desativado")
            self.items.SetItem(row, 2, state)
            self.items.SetItem(row, 3, _isolation_name(plugin.manifest))
        self._selection_changed(None)

    def _selected(self):
        index = self.items.GetFirstSelected()
        return self._plugins[index] if 0 <= index < len(self._plugins) else None

    def _can_open_portable(self, package):
        if not self.portable_runtime_available or not isinstance(package, InactivePackage):
            return False
        from .portable_archive import supports_portable_view
        return supports_portable_view(package.manifest)

    def _on_open_plugin(self, _event):
        package = self._selected()
        if not self._can_open_portable(package):
            return
        allowed = PluginPermission.PLAYBACK_READ in package.manifest.permissions
        if allowed:
            interface_sounds.play_for(self.GetParent(), interface_sounds.SOUND_QUESTION)
            answer = wx.MessageBox(
                _("{name} pode ler o título, o artista e se a mídia está tocando enquanto esta tela estiver aberta. Nenhum caminho ou endereço é compartilhado. Abrir o plugin?").format(name=package.manifest.name),
                _("Permissão de leitura da reprodução"), wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION, self,
            )
            if answer != wx.YES:
                return
        from .portable_view_dialog import PortableViewDialog
        dialog = PortableViewDialog(self, self.portable_runtime, self.portable_store, package,
                                    frame=self.GetParent(), playback_allowed=allowed)
        try:
            dialog.ShowModal()
        finally:
            dialog.stopped.set()
            dialog.Destroy()

    def _has_open_plugin_screen(self, plugin_id):
        prefix = f"plugin:{plugin_id}:"
        return any(str(getattr(state, "screen_id", "")).startswith(prefix) for state in self.GetParent().playlists)

    def _require_closed_plugin_screens(self, plugin_id):
        if not self._has_open_plugin_screen(plugin_id):
            return True
        wx.MessageBox(
            _("Feche as abas ou telas abertas por este plugin antes de desativá-lo, atualizá-lo ou removê-lo."),
            _("Plugin em uso"), wx.OK | wx.ICON_WARNING, self,
        )
        return False

    def _on_toggle(self, _event):
        plugin = self._selected()
        if not plugin or isinstance(plugin, InactivePackage): return
        enable = not plugin.enabled
        if not enable and not self._require_closed_plugin_screens(plugin.manifest.id):
            return
        if enable:
            error = plugin.manifest.compatibility_error(**WINDOWS_PLUGIN_HOST)
            if error:
                wx.MessageBox(error, _("Plugins"), wx.OK | wx.ICON_WARNING, self)
                return
            dialog = PermissionDialog(self, plugin.manifest)
            try:
                if dialog.ShowModal() != wx.ID_OK: return
            finally: dialog.Destroy()
        self.service.registry.update(plugin.manifest.id, enabled=enable, granted_permissions=plugin.manifest.permissions if enable else plugin.granted_permissions)
        self._refresh()
        if enable:
            updated = next((item for item in self._plugins if not isinstance(item, InactivePackage) and item.manifest.id == plugin.manifest.id), None)
            runtime = self.service.start(updated) if updated else None
            if runtime is not None and runtime.error:
                self._handle_start_failure(plugin.manifest.id, runtime.error)
                return
            if runtime is not None and runtime.process is not None:
                self._refresh()
                wx.CallLater(100, self._poll_process_startup, plugin.manifest.id, runtime, 300)
                return
        else:
            self.service.stop(plugin.manifest.id)
        wx.MessageBox(_("A alteração foi aplicada."), _("Plugins"), wx.OK | wx.ICON_INFORMATION, self)

    def _poll_process_startup(self, plugin_id, runtime, attempts):
        try:
            if not self.IsShown():
                return
        except RuntimeError:
            return
        if runtime.ready.is_set():
            self._refresh()
            wx.MessageBox(_("O plugin foi ativado."), _("Plugins"), wx.OK | wx.ICON_INFORMATION, self)
            return
        if runtime.error or runtime.process is None or runtime.process.poll() is not None:
            self._handle_start_failure(plugin_id, runtime.error or _("O processo terminou durante a inicialização."))
            return
        if attempts <= 0:
            self._handle_start_failure(plugin_id, _("O plugin não concluiu a inicialização em 30 segundos."))
            return
        wx.CallLater(100, self._poll_process_startup, plugin_id, runtime, attempts - 1)

    def _handle_start_failure(self, plugin_id, error):
        self.service.stop(plugin_id)
        self.service.registry.update(plugin_id, enabled=False, granted_permissions=())
        self._refresh()
        wx.MessageBox(
            _("O plugin não iniciou e voltou a ficar desativado: {error}").format(error=error),
            _("Plugins"), wx.OK | wx.ICON_ERROR, self,
        )

    def _confirm_installation(self, manifest, source):
        dialog = InstallationConfirmationDialog(self, manifest, source)
        try:
            return dialog.ShowModal() == wx.ID_OK
        finally:
            dialog.Destroy()

    def _install_and_activate(self, package, *, source, entry=None):
        pending_manifest, digest = verify_archive(package, expected_sha256=entry.sha256 if entry else None)
        if entry:
            entry.validate_manifest(pending_manifest)
        error = pending_manifest.compatibility_error(**WINDOWS_PLUGIN_HOST)
        if error:
            raise InstallationError(error)
        if not self._require_closed_plugin_screens(pending_manifest.id):
            return None
        if not self._confirm_installation(pending_manifest, source):
            return _INSTALLATION_CANCELLED
        self.service.stop(pending_manifest.id)
        manifest = install_archive(
            package,
            self.service.plugins_dir,
            expected_sha256=digest,
            expected_plugin_id=pending_manifest.id,
            expected_version=pending_manifest.version,
        )
        self.service.registry.update(manifest.id, enabled=True, granted_permissions=manifest.permissions)
        self._refresh()
        installed = next((item for item in self._plugins if not isinstance(item, InactivePackage) and item.manifest.id == manifest.id), None)
        runtime = self.service.start(installed) if installed else None
        if runtime is not None and runtime.error:
            self._handle_start_failure(manifest.id, runtime.error)
            return None
        if runtime is not None and runtime.process is not None:
            self._refresh()
            wx.CallLater(100, self._poll_process_startup, manifest.id, runtime, 300)
            return manifest
        wx.MessageBox(
            _("{name} foi instalado e ativado.").format(name=manifest.name),
            _("Plugins"), wx.OK | wx.ICON_INFORMATION, self,
        )
        return manifest

    def _on_permissions(self, _event):
        plugin = self._selected()
        if not plugin:
            return
        show_reading_dialog(
            self,
            title=_("Permissões do plugin"),
            label=_("&Permissões solicitadas e aviso de segurança"),
            text=f"{plugin.manifest.name}\n\n{permission_summary(plugin.manifest)}\n\n{security_notice(plugin.manifest)}",
        )

    def _on_install(self, _event):
        chooser = wx.FileDialog(self, _("Instalar pacote de plugin"), wildcard=_("Plugin do KeyTune (*.ktplugin)|*.ktplugin|Todos os arquivos|*.*"), style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST)
        try:
            if chooser.ShowModal() != wx.ID_OK:
                return
            path = chooser.GetPath()
        finally:
            chooser.Destroy()
        source = _("Pacote local selecionado")
        try:
            manifest, digest = verify_archive(path)
            if manifest.runtime != "javascript":
                self._install_and_activate(path, source=source)
                return
            with Path(path).open("rb") as handle:
                payload = handle.read(MAX_PORTABLE_ARCHIVE_BYTES + 1)
            package = inspect_package(payload, keytune_version=APP_VERSION)
            if package.sha256 != digest:
                raise InstallationError(_("O pacote mudou antes da confirmação."))
            self._review_portable_install(
                package, source,
                lambda old: store_inactive(payload, self.portable_store, approved_sha256=package.sha256,
                                           keytune_version=APP_VERSION, replace_sha256=old),
            )
        except Exception as exc:
            wx.MessageBox(_("Não foi possível instalar o plugin: {error}").format(error=exc), _("Plugins"), wx.OK | wx.ICON_ERROR, self)

    def _on_marketplace(self, _event):
        self.marketplace.Disable()
        threading.Thread(target=self._load_marketplace, daemon=True).start()

    def _on_remove(self, _event):
        plugin = self._selected()
        if not plugin:
            return
        if not isinstance(plugin, InactivePackage) and not self._require_closed_plugin_screens(plugin.manifest.id):
            return
        answer = wx.MessageBox(
            _("Remover o plugin {name}? Os dados e ajustes privados serão preservados.").format(name=plugin.manifest.name),
            _("Remover plugin"), wx.YES_NO | wx.NO_DEFAULT | wx.ICON_WARNING, self,
        )
        if answer != wx.YES:
            return
        try:
            if isinstance(plugin, InactivePackage):
                remove_inactive(self.portable_store, plugin.manifest.id, approved_sha256=plugin.sha256)
            else:
                self.service.stop(plugin.manifest.id)
                uninstall_plugin(plugin.manifest.id, self.service.plugins_dir)
                self.service.registry.remove(plugin.manifest.id)
        except Exception as exc:
            wx.MessageBox(_("Não foi possível remover o plugin: {error}").format(error=exc), _("Plugins"), wx.OK | wx.ICON_ERROR, self)
            return
        self._refresh()

    def _load_marketplace(self):
        entries, warnings = [], []
        for fetch, warning in (
            (fetch_catalog, _("Não foi possível carregar o catálogo de plugins para Windows.")),
            (fetch_portable_catalog, _("Não foi possível carregar o catálogo de plugins portáteis.")),
        ):
            try:
                entries.extend(entry for entry in fetch() if fetch is not fetch_catalog or entry.runtime == "python")
            except Exception:
                warnings.append(warning)
        wx.CallAfter(self._present_marketplace, entries, warnings)

    def _can_present(self):
        try:
            return self.IsShown()
        except RuntimeError:
            return False

    def _present_marketplace(self, entries, warnings):
        if not self._can_present():
            return
        self._marketplace_warnings = warnings
        self._show_marketplace(entries)

    def _show_marketplace_error(self, error):
        if not self._can_present():
            return
        self.marketplace.Enable(); wx.MessageBox(_("Não foi possível carregar o marketplace: {error}").format(error=error), _("Marketplace de plugins"), wx.OK | wx.ICON_ERROR, self)

    def _show_marketplace(self, entries=None, *, selected_plugin_id=None):
        self.marketplace.Enable()
        if entries is not None:
            self._marketplace_entries = list(entries)
        entries = self._marketplace_entries
        installed_versions = {(plugin.manifest.runtime, plugin.manifest.id): plugin.manifest.version for plugin in self._plugins}
        dialog = MarketplaceDialog(self, entries, installed_versions, selected_plugin_id=selected_plugin_id, load_warnings=self._marketplace_warnings,
                                   portable_runtime_available=self.portable_runtime_available)
        try:
            if dialog.ShowModal() != wx.ID_OK: return
            entry = dialog.selected_entry()
        finally: dialog.Destroy()
        if entry is None:
            return
        error = _entry_issue(entry)
        if error:
            wx.MessageBox(error, _("Marketplace de plugins"), wx.OK | wx.ICON_WARNING, self)
            return
        if entry.runtime != "javascript" and not self._require_closed_plugin_screens(entry.id):
            return
        self.marketplace.Disable()
        target = self._download_portable_entry if entry.runtime == "javascript" else self._download_entry
        threading.Thread(target=target, args=(entry,), daemon=True).start()

    def _download_portable_entry(self, entry):
        try:
            review = download_for_review(entry)
        except Exception as exc:
            wx.CallAfter(self._show_marketplace_error, str(exc))
            return
        wx.CallAfter(self._confirm_portable_install, review)

    def _confirm_portable_install(self, review):
        if not self._can_present():
            return
        self.marketplace.Enable()
        self._review_portable_install(
            review.package, _("Marketplace de plugins portáteis"),
            lambda old: install_reviewed(review, self.portable_store, replace_sha256=old),
            reopen_catalog_on_cancel=True,
        )

    def _review_portable_install(self, package, source, install, *, reopen_catalog_on_cancel=False):
        old = next((plugin for plugin in self._plugins if isinstance(plugin, InactivePackage)
                    and plugin.manifest.id == package.manifest.id), None)
        if old and old.sha256 == package.sha256:
            wx.MessageBox(_("Este pacote já está instalado."), _("Plugins"), wx.OK | wx.ICON_INFORMATION, self)
            return
        source += "\n" + _("SHA-256: {digest}").format(digest=package.sha256)
        if old:
            source += "\n" + _("Substitui a versão instalada {version}.").format(version=old.manifest.version)
        dialog = InstallationConfirmationDialog(self, package.manifest, source, activate=False)
        try:
            accepted = dialog.ShowModal() == wx.ID_OK
        finally:
            dialog.Destroy()
        if not accepted:
            if reopen_catalog_on_cancel:
                self._show_marketplace(selected_plugin_id=("javascript", package.manifest.id))
            return
        try:
            installed = install(old.sha256 if old else None)
        except Exception as exc:
            wx.MessageBox(_("Não foi possível instalar o plugin: {error}").format(error=exc), _("Plugins"), wx.OK | wx.ICON_ERROR, self)
            return
        self._refresh()
        if self._can_open_portable(installed):
            message = _("Plugin instalado. Use Abrir plugin no Gerenciador de plugins.")
        elif not self.portable_runtime_available:
            if getattr(sys, "frozen", False):
                message = _("Plugin instalado. O runtime portátil não está disponível nesta versão do Windows.")
            else:
                message = _(
                    "Plugin instalado. Para usar pelo código-fonte, prepare o runtime isolado uma vez e reabra o gerenciador: "
                    "uv run python scripts/build_portable_plugin_runtime.py develop"
                )
        else:
            message = _("Plugin instalado, mas ainda não pode ser aberto nesta versão do KeyTune.")
        wx.MessageBox(message, _("Marketplace de plugins"), wx.OK | wx.ICON_INFORMATION, self)

    def _download_entry(self, entry):
        package = None
        try:
            error = entry.compatibility_error(**WINDOWS_PLUGIN_HOST)
            if error:
                raise InstallationError(error)
            with tempfile.NamedTemporaryFile(prefix="keytune-plugin-", suffix=".ktplugin", delete=False) as stream:
                package = Path(stream.name)
            download_package(entry.download_url, package)
            manifest, _digest = verify_archive(package, expected_sha256=entry.sha256)
            entry.validate_manifest(manifest)
            error = manifest.compatibility_error(**WINDOWS_PLUGIN_HOST)
            if error:
                raise InstallationError(error)
        except Exception as exc:
            if package is not None:
                package.unlink(missing_ok=True)
            wx.CallAfter(self._show_marketplace_error, str(exc)); return
        wx.CallAfter(self._confirm_marketplace_install, entry, package)

    def _confirm_marketplace_install(self, entry, package):
        if not self._can_present():
            package.unlink(missing_ok=True)
            return
        source = _("Marketplace — revisão do catálogo: revisado") if entry.verified else _("Marketplace — revisão do catálogo: pendente")
        cancelled = False
        try:
            result = self._install_and_activate(
                package,
                source=source,
                entry=entry,
            )
            cancelled = result is _INSTALLATION_CANCELLED
        except Exception as exc:
            wx.MessageBox(_("Não foi possível instalar o plugin: {error}").format(error=exc), _("Marketplace de plugins"), wx.OK | wx.ICON_ERROR, self)
        finally:
            package.unlink(missing_ok=True)
            self.marketplace.Enable()
        if cancelled:
            self._show_marketplace(selected_plugin_id=entry.id)
