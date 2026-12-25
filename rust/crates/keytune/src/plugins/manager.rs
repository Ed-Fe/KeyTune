//! O gerenciador de plugins ("Gerenciar plugins..." no menu Plugins).
//!
//! Tem a lista dos plugins instalados (Python e portáteis) e os botões de abrir, ativar,
//! ver permissões, instalar, remover e abrir o marketplace. Tudo que é lento (rede,
//! pacotes, processos) roda em segundo plano; a janela só mostra o resultado.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use keytune_core::constants::APP_VERSION;
use keytune_core::i18n::tr;
use keytune_core::tr;
use keytune_plugins::contract::windows_host;
use keytune_plugins::manifest::{Permission, PluginManifest};
use keytune_plugins::marketplace::MarketplaceEntry;
use keytune_plugins::portable_archive::{InactivePackage, list_inactive, supports_portable_view};
use keytune_plugins::portable_runtime::PortableRuntime;
use keytune_plugins::registry::InstalledPlugin;
use keytune_plugins::service::{PluginService, python_only_state, runs_only_in_python, unsupported_isolation};
use keytune_plugins::summary;
use keytune_plugins::workflow::{self, LocalPackage, PendingPython, PortableSource};
use wxdragon::prelude::*;

use super::consent;
use super::market::{self, Installed};
use super::message;
use super::view;
use crate::app::{App, Notice, select_row};
use crate::background::Release;
use crate::dialogs;

const MARGIN: i32 = 12;
/// A verificação de partida roda a cada 100 ms, por até 30 segundos.
const START_CHECKS: u32 = 300;

#[derive(Clone)]
enum Row {
    Installed(Box<InstalledPlugin>),
    Portable(Box<InactivePackage>),
}

impl Row {
    fn manifest(&self) -> &PluginManifest {
        match self {
            Self::Installed(plugin) => &plugin.manifest,
            Self::Portable(package) => &package.manifest,
        }
    }

    fn key(&self) -> (bool, String) {
        (matches!(self, Self::Portable(_)), self.manifest().id.clone())
    }
}

#[derive(Default)]
struct Catalog {
    entries: Vec<MarketplaceEntry>,
    warnings: Vec<String>,
}

/// Um plugin que acabou de ser ligado e ainda não disse que está pronto.
struct Watch {
    plugin_id: String,
    attempts: u32,
}

struct Manager {
    dialog: Dialog,
    list: ListCtrl,
    open_plugin: Button,
    toggle: Button,
    permissions: Button,
    install: Button,
    remove: Button,
    marketplace: Button,
    service: PluginService,
    store: PathBuf,
    runtime: PortableRuntime,
    runtime_available: bool,
    rows: RefCell<Vec<Row>>,
    catalog: RefCell<Catalog>,
    poll: Timer<Dialog>,
    watching: RefCell<Option<Watch>>,
    /// Há um trabalho em segundo plano (ou um plugin ligando): só um de cada vez.
    busy: Cell<bool>,
    closed: Cell<bool>,
}

fn name_of(row: &Row) -> String {
    match row {
        Row::Portable(package) => tr("{} (portátil)").replacen("{}", &package.manifest.name, 1),
        Row::Installed(plugin) => plugin.manifest.name.clone(),
    }
}

/// A janela "Gerenciador de plugins".
pub fn show(app: &Rc<App>) {
    let Some(service) = super::service() else {
        message::error(&app.ui.frame, &tr("O processo do plugin não está disponível."));
        return;
    };
    let dialog = dialogs::new_dialog(&app.ui.frame, &tr("Gerenciador de plugins"), 760, 520);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let caption = StaticText::builder(&dialog).with_label(&tr("P&lugins instalados:")).build();
    let list = ListCtrl::builder(&dialog).with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel).build();
    list.set_accessibility_label(&tr("Lista de plugins instalados"));
    for (index, (label, width)) in
        [("Plugin", 210), ("Versão", 90), ("Estado", 120), ("Isolamento", 120)].iter().enumerate()
    {
        list.insert_column(index as i64, &tr(label), ListColumnFormat::Left, *width);
    }
    sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, MARGIN);
    sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, MARGIN);
    let button = |label: &str| Button::builder(&dialog).with_label(&tr(label)).build();
    let open_plugin = button("Abrir plu&gin");
    let toggle = button("&Ativar ou desativar");
    let permissions = button("Ver &permissões");
    let install = button("&Instalar pacote...");
    let remove = button("&Remover");
    let marketplace = button("Abrir &marketplace");
    let actions = BoxSizer::builder(Orientation::Horizontal).build();
    for control in [&open_plugin, &toggle, &permissions, &install, &remove, &marketplace] {
        actions.add(control, 0, SizerFlag::Right, 8);
    }
    sizer.add_sizer(&actions, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, MARGIN);
    let close = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("&Fechar")).build();
    close.set_default();
    close.on_click(move |_| dialog.end_modal(ID_CANCEL));
    let bottom = BoxSizer::builder(Orientation::Horizontal).build();
    bottom.add_stretch_spacer(1);
    bottom.add(&close, 0, SizerFlag::Right, 8);
    sizer.add_sizer(&bottom, 0, SizerFlag::Expand | SizerFlag::All, MARGIN);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);

    let runtime = PortableRuntime::discover();
    let manager = Rc::new(Manager {
        dialog,
        list,
        open_plugin,
        toggle,
        permissions,
        install,
        remove,
        marketplace,
        service,
        store: app.storage.join("portable-plugin-archives"),
        runtime_available: runtime.available(),
        runtime,
        rows: RefCell::new(Vec::new()),
        catalog: RefCell::new(Catalog::default()),
        poll: Timer::new(&dialog),
        watching: RefCell::new(None),
        busy: Cell::new(false),
        closed: Cell::new(false),
    });
    manager.bind();
    manager.refresh(None);
    manager.list.set_focus();
    dialog.centre();
    super::with_state(|state| state.manager_open = true);
    dialog.show_modal();
    super::with_state(|state| state.manager_open = false);
    manager.closed.set(true);
    manager.poll.stop();
    dialog.destroy();
}

impl Manager {
    fn bind(self: &Rc<Self>) {
        let on = |action: fn(&Rc<Manager>)| {
            let manager = self.clone();
            move |_| action(&manager)
        };
        self.open_plugin.on_click(on(Manager::open_selected));
        self.toggle.on_click(on(Manager::toggle_selected));
        self.permissions.on_click(on(Manager::show_permissions));
        self.install.on_click(on(Manager::install_package));
        self.remove.on_click(on(Manager::remove_selected));
        self.marketplace.on_click(on(Manager::open_marketplace));
        let changed = self.clone();
        self.list.on_item_selected(move |_| changed.update_buttons());
        let changed = self.clone();
        self.list.on_item_deselected(move |_| changed.update_buttons());
        let activated = self.clone();
        self.list.on_item_activated(move |_| activated.activate_selected());
        let weak = Rc::downgrade(self);
        self.poll.on_tick(move |_| {
            if let Some(manager) = weak.upgrade() {
                manager.check_start();
            }
        });
    }

    fn app(&self) -> Option<Rc<App>> {
        crate::app::current()
    }

    /// Se já há um trabalho em andamento, avisa para esperar. `true` quando deve parar.
    fn occupied(&self) -> bool {
        if !self.busy.get() {
            return false;
        }
        if let Some(app) = self.app() {
            app.announce(tr("Aguarde um momento."), Notice::Progress);
        }
        true
    }

    /// Roda `job` em segundo plano e entrega o resultado a `done`, na tela. Se a janela
    /// já foi fechada, o resultado é descartado.
    fn work<R: Send + 'static>(
        self: &Rc<Self>,
        name: &str,
        job: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&Rc<Manager>, R) + 'static,
    ) {
        let Some(app) = self.app() else { return };
        self.busy.set(true);
        let manager = self.clone();
        // Se o trabalho quebrar, a janela não pode ficar ocupada para sempre.
        let release = Release::new({
            let manager = manager.clone();
            move || manager.busy.set(false)
        });
        app.in_background(name, job, move |_, result| {
            release.now();
            if !manager.closed.get() {
                done(&manager, result);
            }
        });
    }

    /// Diz em voz alta que algo demorado começou.
    fn announce_wait(&self) {
        if let Some(app) = self.app() {
            app.announce(tr("Aguarde um momento."), Notice::Progress);
        }
    }

    fn selected_row(&self) -> Option<Row> {
        let index = usize::try_from(self.list.get_first_selected_item()).ok()?;
        self.rows.borrow().get(index).cloned()
    }

    fn can_open(&self, row: &Row) -> bool {
        matches!(row, Row::Portable(package) if self.runtime_available && supports_portable_view(&package.manifest))
    }

    fn update_buttons(&self) {
        let row = self.selected_row();
        self.open_plugin.enable(row.as_ref().is_some_and(|row| self.can_open(row)));
        self.toggle.enable(matches!(row, Some(Row::Installed(_))));
        self.permissions.enable(row.is_some());
        self.remove.enable(row.is_some());
    }

    /// A coluna "Estado" de um plugin.
    fn state_of(&self, row: &Row) -> String {
        let plugin = match row {
            Row::Portable(_) => {
                return if self.can_open(row) { tr("Disponível para abrir") } else { tr("Instalado, inativo") };
            }
            Row::Installed(plugin) => plugin,
        };
        if plugin.enabled && runs_only_in_python(&plugin.manifest) {
            return python_only_state();
        }
        match self.service.status(&plugin.manifest.id) {
            Some(status) if !status.error.is_empty() => tr("Falhou"),
            Some(status) if status.has_process && !status.ready => tr("Inicializando"),
            _ if plugin.enabled => tr("Ativado"),
            _ => tr("Desativado"),
        }
    }

    /// Refaz a lista. O foco fica no mesmo plugin (ou no `wanted`, se houver).
    fn refresh(&self, wanted: Option<(bool, String)>) {
        let previous = wanted.or_else(|| self.selected_row().map(|row| row.key()));
        let previous_index = usize::try_from(self.list.get_first_selected_item()).unwrap_or(0);
        let mut rows: Vec<Row> =
            self.service.discover().into_iter().map(|plugin| Row::Installed(Box::new(plugin))).collect();
        // Um pacote guardado que não confere mais some da lista, como no Python.
        if let Ok(packages) = list_inactive(&self.store, APP_VERSION) {
            rows.extend(packages.into_iter().map(|package| Row::Portable(Box::new(package))));
        }
        let cells: Vec<[String; 4]> = rows
            .iter()
            .map(|row| {
                let isolation = match row {
                    Row::Portable(_) => tr("Sandbox"),
                    Row::Installed(plugin) => summary::isolation_name(&plugin.manifest),
                };
                [name_of(row), row.manifest().version.clone(), self.state_of(row), isolation]
            })
            .collect();
        let target = previous
            .and_then(|key| rows.iter().position(|row| row.key() == key))
            .unwrap_or_else(|| previous_index.min(rows.len().saturating_sub(1)));
        self.list.delete_all_items();
        *self.rows.borrow_mut() = rows;
        for (index, row) in cells.iter().enumerate() {
            self.list.insert_item(index as i64, &row[0], None);
            for (column, text) in row.iter().enumerate().skip(1) {
                self.list.set_item_text_by_column(index as i64, column as i32, text);
            }
        }
        if !cells.is_empty() {
            select_row(&self.list, target);
        }
        self.update_buttons();
    }

    /// Enter na lista: abre o plugin; se não der para abrir, diz por quê.
    fn activate_selected(self: &Rc<Self>) {
        let Some(row @ Row::Portable(_)) = self.selected_row() else { return };
        if self.can_open(&row) {
            return self.open_selected();
        }
        let reason = if self.runtime_available {
            tr("Plugin instalado, mas ainda não pode ser aberto nesta versão do KeyTune.")
        } else {
            tr("Plugin instalado. O runtime portátil não está disponível nesta versão do Windows.")
        };
        message::info(&self.dialog, &reason);
    }

    fn open_selected(self: &Rc<Self>) {
        if self.occupied() {
            return;
        }
        let Some(row) = self.selected_row() else { return };
        if !self.can_open(&row) {
            return;
        }
        let Row::Portable(package) = row else { return };
        let allowed = package.manifest.permissions.contains(&Permission::PlaybackRead);
        if allowed {
            let text = tr!(
                "{name} pode ler o título, o artista e se a mídia está tocando enquanto esta tela estiver aberta. Nenhum caminho ou endereço é compartilhado. Abrir o plugin?",
                name = package.manifest.name
            );
            if !message::ask_no_default(
                &self.dialog,
                &tr("Permissão de leitura da reprodução"),
                &text,
                MessageDialogStyle::IconQuestion,
            ) {
                return;
            }
        }
        view::open(&self.dialog, self.runtime.clone(), self.store.clone(), *package, allowed);
    }

    fn show_permissions(self: &Rc<Self>) {
        let Some(row) = self.selected_row() else { return };
        let label = format!("{}:", tr("&Permissões solicitadas e aviso de segurança"));
        dialogs::read_text(
            &self.dialog,
            &tr("Permissões do plugin"),
            &label,
            &summary::permission_view_in_rust(row.manifest()),
        );
    }

    // --- Ativar e desativar -------------------------------------------------------------

    fn toggle_selected(self: &Rc<Self>) {
        if self.occupied() {
            return;
        }
        let Some(Row::Installed(plugin)) = self.selected_row() else { return };
        let enable = !plugin.enabled;
        if enable {
            // Só roda na versão em Python: nada é gravado, para ele continuar ativado lá.
            if plugin.manifest.isolation != "process" {
                message::warning(&self.dialog, &unsupported_isolation(&plugin.manifest.name));
                return;
            }
            if let Some(error) = plugin.manifest.compatibility_error(&windows_host()) {
                message::warning(&self.dialog, &error);
                return;
            }
            if !consent::confirm_permissions(&self.dialog, &plugin.manifest) {
                return;
            }
        }
        let granted = if enable { &plugin.manifest.permissions } else { &plugin.granted_permissions };
        if let Err(error) = self.service.registry().update(&plugin.manifest.id, enable, granted) {
            message::error(&self.dialog, &error.to_string());
            return;
        }
        self.refresh(None);
        if enable {
            self.start_plugin(plugin.manifest.id.clone());
            return;
        }
        let (service, id) = (self.service.clone(), plugin.manifest.id.clone());
        self.work(
            "plugin-stop",
            move || service.stop(&id),
            |manager, ()| {
                manager.refresh(None);
                message::info(&manager.dialog, &tr("A alteração foi aplicada."));
            },
        );
    }

    /// Liga o plugin em segundo plano e acompanha até ele ficar pronto ou falhar.
    fn start_plugin(self: &Rc<Self>, plugin_id: String) {
        let service = self.service.clone();
        let id = plugin_id.clone();
        let job = move || {
            service.discover().into_iter().find(|plugin| plugin.manifest.id == id).map(|plugin| service.start(&plugin))
        };
        self.work("plugin-start", job, move |manager, status| {
            let Some(status) = status else { return manager.refresh(None) };
            if status.unsupported() {
                // Fica ativado para a versão em Python; aqui só se avisa.
                manager.refresh(None);
                return message::info(&manager.dialog, &status.error);
            }
            if !status.error.is_empty() {
                return manager.fail_start(&plugin_id, &status.error);
            }
            manager.refresh(None);
            if status.has_process {
                // Segue ocupado até o plugin dizer que está pronto (ou falhar).
                manager.busy.set(true);
                *manager.watching.borrow_mut() = Some(Watch { plugin_id, attempts: START_CHECKS });
                manager.poll.start(100, false);
            } else {
                message::info(&manager.dialog, &tr("A alteração foi aplicada."));
            }
        });
    }

    /// Chamada a cada 100 ms enquanto um plugin recém-ligado não diz que está pronto.
    fn check_start(self: &Rc<Self>) {
        let Some(mut watch) = self.watching.borrow_mut().take() else {
            self.busy.set(false);
            return self.poll.stop();
        };
        let status = self.service.status(&watch.plugin_id);
        let error = match &status {
            Some(status) if status.ready => {
                self.poll.stop();
                self.busy.set(false);
                self.refresh(None);
                message::info(&self.dialog, &tr("O plugin foi ativado."));
                return;
            }
            Some(status) if !status.error.is_empty() => Some(status.error.clone()),
            None => Some(tr("O processo terminou durante a inicialização.")),
            Some(_) if watch.attempts == 0 => Some(tr("O plugin não concluiu a inicialização em 30 segundos.")),
            Some(_) => None,
        };
        match error {
            Some(error) => {
                self.poll.stop();
                self.busy.set(false);
                self.fail_start(&watch.plugin_id, &error);
            }
            None => {
                watch.attempts -= 1;
                *self.watching.borrow_mut() = Some(watch);
            }
        }
    }

    /// O plugin não ligou: para o processo, desativa e tira as permissões dadas.
    fn fail_start(self: &Rc<Self>, plugin_id: &str, error: &str) {
        let (service, id, error) = (self.service.clone(), plugin_id.to_owned(), error.to_owned());
        let job = move || {
            service.stop(&id);
            let _ = service.registry().update(&id, false, &Default::default());
        };
        self.work("plugin-stop", job, move |manager, ()| {
            manager.refresh(None);
            let text = tr!("O plugin não iniciou e voltou a ficar desativado: {error}", error = error);
            message::error(&manager.dialog, &text);
        });
    }

    // --- Instalar -----------------------------------------------------------------------

    fn install_failed(&self, title: &str, error: &str) {
        let text = tr!("Não foi possível instalar o plugin: {error}", error = error);
        message::error_titled(&self.dialog, title, &text);
    }

    fn install_package(self: &Rc<Self>) {
        if self.occupied() {
            return;
        }
        let wildcard = tr("Plugin do KeyTune (*.ktplugin)|*.ktplugin|Todos os arquivos|*.*");
        let Some(path) = dialogs::open_file(&self.dialog, &tr("Instalar pacote de plugin"), &wildcard) else { return };
        self.announce_wait();
        self.work(
            "plugin-inspect",
            move || workflow::inspect_local(path.as_ref()),
            move |manager, result| {
                let source = tr("Pacote local selecionado");
                match result {
                    Ok(LocalPackage::Python(pending)) => manager.confirm_python(pending, source, None),
                    Ok(LocalPackage::Portable { payload, package }) => {
                        manager.review_portable(package, source, PortableSource::Payload(payload), None)
                    }
                    Err(error) => manager.install_failed(&message::title(), &error),
                }
            },
        );
    }

    /// Pede a aprovação da instalação de um plugin Python e, com ela, instala e liga.
    /// `reopen` é o plugin do catálogo a voltar selecionado se a pessoa desistir.
    fn confirm_python(self: &Rc<Self>, pending: PendingPython, source: String, reopen: Option<(String, String)>) {
        if !consent::confirm_installation(&self.dialog, &pending.manifest, &source, true) {
            pending.discard();
            if let Some(selected) = reopen {
                self.present_marketplace(Some(selected));
            }
            return;
        }
        self.announce_wait();
        let service = self.service.clone();
        let title = if reopen.is_some() { tr("Marketplace de plugins") } else { message::title() };
        let job = move || {
            let result = workflow::install_python(&service, &pending);
            pending.discard();
            result
        };
        self.work("plugin-install", job, move |manager, result| match result {
            Ok(manifest) => {
                manager.refresh(Some((false, manifest.id.clone())));
                manager.start_plugin(manifest.id);
            }
            Err(error) => manager.install_failed(&title, &error),
        });
    }

    /// Mostra o que há no pacote portátil e, aprovado, guarda sem ativar nada.
    fn review_portable(
        self: &Rc<Self>,
        package: InactivePackage,
        source: String,
        from: PortableSource,
        reopen: Option<(String, String)>,
    ) {
        let old = self.rows.borrow().iter().find_map(|row| match row {
            Row::Portable(old) if old.manifest.id == package.manifest.id => Some((**old).clone()),
            _ => None,
        });
        if old.as_ref().is_some_and(|old| old.sha256 == package.sha256) {
            return message::info(&self.dialog, &tr("Este pacote já está instalado."));
        }
        let mut source = format!("{source}\n{}", tr!("SHA-256: {digest}", digest = package.sha256));
        if let Some(old) = &old {
            source.push_str(&format!(
                "\n{}",
                tr!("Substitui a versão instalada {version}.", version = old.manifest.version)
            ));
        }
        if !consent::confirm_installation(&self.dialog, &package.manifest, &source, false) {
            if let Some(selected) = reopen {
                self.present_marketplace(Some(selected));
            }
            return;
        }
        let (store, replace) = (self.store.clone(), old.map(|old| old.sha256));
        let marketplace = reopen.is_some();
        let job = move || workflow::store_portable(&from, &store, &package, replace.as_deref());
        self.work("plugin-install", job, move |manager, result| {
            manager.refresh(None);
            match result {
                Ok(installed) => manager.portable_installed(&installed),
                Err(error) => {
                    let title = if marketplace { tr("Marketplace de plugins") } else { message::title() };
                    manager.install_failed(&title, &error)
                }
            }
        });
    }

    fn portable_installed(&self, installed: &InactivePackage) {
        let openable = self.can_open(&Row::Portable(Box::new(installed.clone())));
        let text = if openable {
            tr("Plugin instalado. Use Abrir plugin no Gerenciador de plugins.")
        } else if !self.runtime_available && cfg!(debug_assertions) {
            tr(
                "Plugin instalado. Para usar pelo código-fonte, prepare o runtime isolado uma vez e reabra o gerenciador: uv run python scripts/build_portable_plugin_runtime.py develop",
            )
        } else if !self.runtime_available {
            tr("Plugin instalado. O runtime portátil não está disponível nesta versão do Windows.")
        } else {
            tr("Plugin instalado, mas ainda não pode ser aberto nesta versão do KeyTune.")
        };
        message::info_titled(&self.dialog, &tr("Marketplace de plugins"), &text);
    }

    // --- Remover ------------------------------------------------------------------------

    fn remove_selected(self: &Rc<Self>) {
        if self.occupied() {
            return;
        }
        let Some(row) = self.selected_row() else { return };
        let question =
            tr!("Remover o plugin {name}? Os dados e ajustes privados serão preservados.", name = row.manifest().name);
        if !message::ask_no_default(&self.dialog, &tr("Remover plugin"), &question, MessageDialogStyle::IconWarning) {
            return;
        }
        let (service, store) = (self.service.clone(), self.store.clone());
        let job = move || match &row {
            Row::Portable(package) => workflow::remove_portable(&store, package),
            Row::Installed(plugin) => workflow::remove_plugin(&service, &plugin.manifest.id),
        };
        self.work("plugin-remove", job, |manager, result| {
            if let Err(error) = result {
                let text = tr!("Não foi possível remover o plugin: {error}", error = error);
                message::error(&manager.dialog, &text);
            }
            manager.refresh(None);
        });
    }

    // --- Marketplace --------------------------------------------------------------------

    fn open_marketplace(self: &Rc<Self>) {
        if self.occupied() {
            return;
        }
        self.announce_wait();
        self.work("plugin-catalog", workflow::load_catalogs, |manager, (entries, warnings)| {
            *manager.catalog.borrow_mut() = Catalog { entries, warnings };
            manager.present_marketplace(None);
        });
    }

    fn installed_versions(&self) -> Installed {
        self.rows
            .borrow()
            .iter()
            .map(|row| {
                let manifest = row.manifest();
                ((manifest.runtime.clone(), manifest.id.clone()), manifest.version.clone())
            })
            .collect()
    }

    /// Mostra o catálogo já carregado. `selected` é o plugin que já vem marcado.
    fn present_marketplace(self: &Rc<Self>, selected: Option<(String, String)>) {
        let (entries, warnings) = {
            let catalog = self.catalog.borrow();
            (catalog.entries.clone(), catalog.warnings.clone())
        };
        let chosen = market::choose(
            &self.dialog,
            &entries,
            self.installed_versions(),
            selected,
            &warnings,
            self.runtime_available,
        );
        let Some(entry) = chosen else { return };
        if let Some(error) = summary::windows_entry_issue(&entry) {
            return message::warning_titled(&self.dialog, &tr("Marketplace de plugins"), &error);
        }
        if let Some(app) = self.app() {
            app.announce(tr("Baixando..."), Notice::Progress);
        }
        if entry.runtime == "javascript" {
            self.work(
                "plugin-download",
                move || workflow::download_portable(&entry),
                |manager, result| match result {
                    Ok(review) => {
                        let selected = Some(("javascript".to_owned(), review.package.manifest.id.clone()));
                        let (package, source) = (review.package.clone(), tr("Marketplace de plugins portáteis"));
                        manager.review_portable(package, source, PortableSource::Review(Box::new(review)), selected);
                    }
                    Err(error) => manager.marketplace_failed(&error),
                },
            );
            return;
        }
        let verified = entry.verified;
        let selected = Some((entry.runtime.clone(), entry.id.clone()));
        self.work(
            "plugin-download",
            move || workflow::download_python(&entry),
            move |manager, result| match result {
                Ok(pending) => {
                    let source = if verified {
                        tr("Marketplace — revisão do catálogo: revisado")
                    } else {
                        tr("Marketplace — revisão do catálogo: pendente")
                    };
                    manager.confirm_python(pending, source, selected);
                }
                Err(error) => manager.marketplace_failed(&error),
            },
        );
    }

    fn marketplace_failed(&self, error: &str) {
        let text = tr!("Não foi possível carregar o marketplace: {error}", error = error);
        message::error_titled(&self.dialog, &tr("Marketplace de plugins"), &text);
    }
}
