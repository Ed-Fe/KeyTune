//! O editor de tags (Ctrl+I): título, artista, álbum, número da faixa e capa.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use keytune_core::i18n::{tr, trn};
use keytune_core::paths::display_name;
use keytune_core::playlist::Playlist;
use keytune_core::tr;
use keytune_tasks::tags::{self, ARTIST, Changes, Cover, CoverChange, Edited, TITLE, TRACK, Tags};
use wxdragon::prelude::*;

use crate::app::{App, Attempt, Notice, current};
use crate::background::Release;
use crate::dialogs;
use crate::tasks::Chosen;
use crate::tasks::offer_failures;

/// O que tocava e foi solto para o arquivo ser gravado.
struct Paused {
    path: String,
    position_ms: i64,
    paused: bool,
}

/// Quanto a saída espera pelo arquivo que está sendo gravado (`TAG_WRITE_SHUTDOWN_WAIT_S`).
const SHUTDOWN_WAIT: Duration = Duration::from_secs(10);

/// A gravação em andamento, que qualquer thread consulta.
struct Writing {
    paths: Vec<String>,
    /// Pede à gravação que não comece outro arquivo.
    stop: Arc<AtomicBool>,
    /// A thread da gravação acabou.
    done: Arc<AtomicBool>,
}

static WRITING: Mutex<Option<Writing>> = Mutex::new(None);

fn writing() -> MutexGuard<'static, Option<Writing>> {
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Marca a thread da gravação como acabada, mesmo que ela quebre.
struct Finished(Arc<AtomicBool>);

impl Drop for Finished {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Um pedido de reprodução que espera a gravação das tags do arquivo dele terminar.
struct Held {
    tab: usize,
    start_ms: i64,
    paused: bool,
    attempt: Attempt,
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// O mesmo arquivo, escrito com outra caixa ou com `/` no lugar de `\` (`_media_paths_match`).
fn same_path(first: &str, second: &str) -> bool {
    let key = |path: &str| {
        let path = path.trim();
        if path.contains("://") { path.to_lowercase() } else { path.replace('/', "\\").to_lowercase() }
    };
    !first.trim().is_empty() && key(first) == key(second)
}

/// Começa uma gravação: a partir daqui nada da reprodução abre estes arquivos até ela terminar.
fn begin_writing(paths: Vec<String>) -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    *writing() = Some(Writing { paths, stop: stop.clone(), done: done.clone() });
    (stop, done)
}

fn end_writing() {
    *writing() = None;
}

/// Se as tags de `path` estão sendo gravadas agora (`_tags_being_written`).
pub fn being_written(path: &str) -> bool {
    let guard = writing();
    let busy = |writing: &Writing| {
        !writing.done.load(Ordering::SeqCst) && writing.paths.iter().any(|target| same_path(target, path))
    };
    guard.as_ref().is_some_and(busy)
}

/// Ao fechar: a gravação não começa outro arquivo; o que está sendo gravado termina.
pub fn stop_writing() {
    if let Some(writing) = writing().as_ref() {
        writing.stop.store(true, Ordering::SeqCst);
    }
}

/// Ao fechar: espera o arquivo em gravação terminar, para não deixá-lo pela metade.
pub fn wait_for_writing() {
    let done = writing().as_ref().map(|writing| writing.done.clone());
    let Some(done) = done.filter(|done| !done.load(Ordering::SeqCst)) else { return };
    log::info!("Waiting for the tag writer to finish the current file.");
    let limit = Instant::now() + SHUTDOWN_WAIT;
    while !done.load(Ordering::SeqCst) && Instant::now() < limit {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Chamado antes de tocar uma faixa: se as tags dela estão sendo gravadas, o pedido espera e `None`
/// é devolvido. O Python espera na thread de reprodução (`_wait_until_tags_written`); um pedido mais
/// novo toma o lugar do que espera.
pub fn hold_playback(app: &App, tab: usize, start_ms: i64, paused: bool, attempt: Attempt) -> Option<Attempt> {
    let path = app.state.borrow().tabs.get(tab).and_then(|tab| tab.playlist.current_path().map(str::to_owned));
    if path.is_some_and(|path| being_written(&path)) {
        HELD.replace(Some(Held { tab, start_ms, paused, attempt }));
        return None;
    }
    HELD.take();
    Some(attempt)
}

/// Parar, fechar a aba que toca ou tirar a faixa da playlist desfaz o pedido que esperava a
/// gravação: o Python larga o pedido que espera ao parar.
pub fn cancel_held() {
    HELD.take();
}

/// A mensagem de quem pede o editor com ele ocupado: lendo ou gravando.
fn busy_text(writing: bool) -> String {
    if writing {
        tr("Aguarde: as tags ainda estão sendo gravadas.")
    } else {
        tr("Aguarde: as tags ainda estão sendo lidas.")
    }
}

/// Os caminhos sem repetição, na ordem em que vieram; o mesmo arquivo selecionado duas vezes conta
/// uma só.
fn unique(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    paths.into_iter().filter(|path| !path.is_empty() && seen.insert(path.clone())).collect()
}

/// O que dizer quando nenhum arquivo pôde ser lido: o motivo, se foi um só.
fn unreadable_text(failures: &[String]) -> String {
    match failures {
        [reason] => reason.clone(),
        _ => tr("Não foi possível ler as tags dos arquivos selecionados."),
    }
}

/// Uma playlist de um item só, que não veio de um arquivo nem de uma pasta aberta, leva o nome dele
/// (`_apply_media_display_metadata`). `false` se não há o que mudar.
fn name_after_item(playlist: &mut Playlist, path: &str, label: &str) -> bool {
    let alone = playlist.len() == 1
        && playlist.index_of(path).is_some()
        && playlist.source_path.as_deref().is_none_or(str::is_empty)
        && !playlist.standalone_tab;
    if !alone || playlist.title == label {
        return false;
    }
    label.clone_into(&mut playlist.title);
    true
}

const FIELDS: [(&str, &str); 4] = [
    ("&Título", "Limpar título"),
    ("A&rtista", "Limpar artista"),
    ("Ál&bum", "Limpar álbum"),
    ("&Número da faixa", "Limpar número da faixa"),
];

/// Um campo de texto do editor, com o rótulo e o "Limpar" dele.
#[derive(Clone, Copy)]
struct Row {
    caption: StaticText,
    control: TextCtrl,
    clear: CheckBox,
}

impl Row {
    /// Põe no campo o que os arquivos têm: o valor comum ou, se diferem, o aviso.
    fn load(&self, field: usize, files: &[Tags]) {
        let common = tags::common(files, field);
        let label = FIELDS[field].0;
        let label = match common {
            Some(_) => tr(label),
            None => tr!("{field} (valores diferentes)", field = tr(label)),
        };
        self.caption.set_label(&format!("{label}:"));
        self.control.change_value(&common.unwrap_or_default());
        self.clear.set_value(false);
        let keep = tr("Vazio mantém o valor de cada faixa.");
        let help = tr("Um número, como 3, ou o número e o total, como 3/12.");
        let help = if field == TRACK { format!("{help} {keep}") } else { keep };
        self.control.set_accessibility_label(&label.replace('&', ""));
        self.control.set_tooltip(&help);
        self.control.set_accessibility_description(&help);
    }
}

/// O título da janela: o nome do arquivo, ou quantos são.
fn dialog_title(files: &[Tags]) -> String {
    match files {
        [file] => tr!("Editar tags de {name}", name = display_name(&file.path)),
        _ => tr!("Editar tags de {count} arquivos", count = files.len()),
    }
}

/// O que a janela pede, lido dos controles.
#[derive(Clone)]
struct Editor {
    rows: [Row; 4],
    numbering: Option<CheckBox>,
    cover_choice: Choice,
    cover: Rc<RefCell<Option<Cover>>>,
}

impl Editor {
    fn numbering(&self) -> bool {
        self.numbering.is_some_and(|numbering| numbering.get_value())
    }

    fn edited(&self) -> Edited {
        let mut edited = Edited { number_in_order: self.numbering(), ..Edited::default() };
        for (field, row) in self.rows.iter().enumerate() {
            edited.fields[field] = row.control.get_value().trim().to_owned();
            edited.clear[field] = row.clear.get_value();
        }
        edited.cover = match self.cover_choice.get_selection() {
            Some(0) | None => CoverChange::Keep,
            Some(1) => CoverChange::Remove,
            Some(_) => self.cover.borrow().clone().map_or(CoverChange::Keep, CoverChange::Replace),
        };
        edited
    }

    /// Se o número da faixa digitado vale: um número, ou nada a gravar nele.
    fn track_is_valid(&self, files: &[Tags]) -> bool {
        let edited = self.edited();
        let track = &edited.fields[TRACK];
        let ignored = edited.number_in_order || edited.clear[TRACK] || track.is_empty();
        ignored || tags::common(files, TRACK).as_ref() == Some(track) || tags::parse_track(track).is_some()
    }

    /// Liga e desliga os campos conforme o que está marcado.
    fn refresh(&self) {
        for (field, row) in self.rows.iter().enumerate() {
            let editable = field != TRACK || !self.numbering();
            row.clear.enable(editable);
            row.control.enable(editable && !row.clear.get_value());
        }
    }

    /// Descreve a capa dos arquivos que a janela mostra.
    fn describe_cover(&self, files: &[Tags]) {
        let summary = tags::cover_summary(files);
        let help = format!("{summary} {}", tr("Trocar ou remover vale para todas as imagens do arquivo."));
        self.cover_choice.set_accessibility_label(&tr("Capa"));
        self.cover_choice.set_tooltip(&help);
        self.cover_choice.set_accessibility_description(&help);
    }
}

/// Os arquivos de uma escolha de "Aplicar a": 0 são todos; do 1 em diante, só o da posição.
fn scope_files(batch: &[Tags], index: usize) -> Vec<Tags> {
    match index.checked_sub(1).and_then(|position| batch.get(position)) {
        Some(file) => vec![file.clone()],
        None => batch.to_vec(),
    }
}

/// O que a pessoa pediu e os arquivos a que vale: todos ou só um.
pub struct Request {
    pub edited: Edited,
    pub files: Vec<Tags>,
}

/// Pergunta o que mudar. `None` se a pessoa desistir.
fn ask(parent: &dyn WxWidget, batch: &[Tags]) -> Option<Request> {
    let dialog = dialogs::new_dialog(parent, &dialog_title(batch), 580, 640);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let side = SizerFlag::All | SizerFlag::Expand;
    // Os arquivos a que a janela vale: todos, ou o que a pessoa escolheu em "Aplicar a".
    let scope = Rc::new(Cell::new(0usize));
    let scoped: Rc<RefCell<Vec<Tags>>> = Rc::new(RefCell::new(batch.to_vec()));
    let scope_choice = (batch.len() > 1).then(|| {
        let caption = StaticText::builder(&dialog).with_label(&tr("&Aplicar a:")).build();
        let mut names = vec![tr("Todas as faixas selecionadas")];
        names.extend(
            batch
                .iter()
                .enumerate()
                .map(|(index, file)| tr!("{position}. {name}", position = index + 1, name = display_name(&file.path))),
        );
        let choice = Choice::builder(&dialog).with_choices(names).build();
        choice.set_selection(0);
        let help = tr("Edite todas as faixas ou escolha uma faixa específica.");
        choice.set_accessibility_label(&tr("Aplicar a"));
        choice.set_tooltip(&help);
        choice.set_accessibility_description(&help);
        sizer.add(&caption, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
        sizer.add(&choice, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top | SizerFlag::Expand, 10);
        choice
    });
    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, &dialog, &tr("Tags")).build();
    let inside = section.get_static_box()?;
    let rows: Vec<Row> = (0..FIELDS.len())
        .map(|field| {
            let caption = StaticText::builder(&inside).with_label("").build();
            let control = TextCtrl::builder(&inside).build();
            let clear = CheckBox::builder(&inside).with_label(&tr(FIELDS[field].1)).build();
            let row = Row { caption, control, clear };
            row.load(field, batch);
            // Como no Python, o campo e o "Limpar" dele dividem a linha; a ordem do Tab é a mesma.
            let line = BoxSizer::builder(Orientation::Horizontal).build();
            line.add(&control, 1, SizerFlag::AlignCenterVertical | SizerFlag::Right, 8);
            line.add(&clear, 0, SizerFlag::AlignCenterVertical, 0);
            section.add(&caption, 0, side, 4);
            section.add_sizer(&line, 0, side, 4);
            row
        })
        .collect();
    let numbering = (batch.len() > 1).then(|| {
        let control = CheckBox::builder(&inside).with_label(&tr("Numerar as faixas na &ordem da lista")).build();
        let help = tr("O primeiro arquivo da lista vira a faixa 1, o segundo a 2, e assim por diante.");
        control.set_accessibility_label(&tr("Numerar as faixas na ordem da lista"));
        control.set_tooltip(&help);
        control.set_accessibility_description(&help);
        section.add(&control, 0, side, 4);
        control
    });
    sizer.add_sizer(&section, 0, side, 8);

    let section = StaticBoxSizerBuilder::new_with_label(Orientation::Vertical, &dialog, &tr("Capa")).build();
    let inside = section.get_static_box()?;
    let caption = StaticText::builder(&inside).with_label(&tr("&Capa:")).build();
    let cover_choice =
        Choice::builder(&inside).with_choices(vec![tr("Manter como está"), tr("Remover a capa")]).build();
    cover_choice.set_selection(0);
    let cover_button = Button::builder(&inside).with_label(&tr("Escolher &imagem...")).build();
    let help = tr("Uma imagem JPEG ou PNG para a capa.");
    cover_button.set_accessibility_label(&tr("Escolher imagem"));
    cover_button.set_tooltip(&help);
    cover_button.set_accessibility_description(&help);
    section.add(&caption, 0, side, 4);
    section.add(&cover_choice, 0, side, 4);
    section.add(&cover_button, 0, SizerFlag::All, 4);
    sizer.add_sizer(&section, 0, side, 8);
    // O Salvar confere o número da faixa sem fechar a janela: com um número inválido ela segue aberta.
    let save = Button::builder(&dialog).with_id(ID_OK).with_label(&tr("&Salvar")).build();
    let cancel = Button::builder(&dialog).with_id(ID_CANCEL).with_label(&tr("Cancelar")).build();
    save.set_default();
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add_stretch_spacer(1);
    buttons.add(&save, 0, SizerFlag::Right, 8);
    buttons.add(&cancel, 0, SizerFlag::Left, 0);
    sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, 10);
    dialog.set_sizer(sizer, true);
    dialog.set_escape_id(ID_CANCEL);
    dialog.set_affirmative_id(ID_OK);
    cancel.on_click(move |_| dialog.end_modal(ID_CANCEL));

    let cover: Rc<RefCell<Option<Cover>>> = Rc::default();
    let rows: [Row; 4] = rows.try_into().ok()?;
    let editor = Editor { rows, numbering, cover_choice, cover: cover.clone() };
    editor.describe_cover(batch);
    for row in &editor.rows {
        let editor = editor.clone();
        row.clear.on_toggled(move |_| editor.refresh());
    }
    if let Some(control) = numbering {
        let editor = editor.clone();
        control.on_toggled(move |_| {
            // Desligado, não escondido: o campo volta a valer ao desmarcar.
            editor.refresh();
            if editor.numbering() {
                if let Some(app) = crate::app::current() {
                    app.announce(tr("Cada arquivo recebe o número da sua posição na lista."), Notice::Confirmations);
                }
            }
        });
    }
    if let Some(scope_choice) = scope_choice {
        let (editor, scope, scoped) = (editor.clone(), scope.clone(), scoped.clone());
        let batch = batch.to_vec();
        scope_choice.on_selection_changed(move |_| {
            let Some(index) = scope_choice.get_selection().map(|index| index as usize) else { return };
            if index == scope.get() {
                return;
            }
            let files = scoped.borrow().clone();
            let unsaved = !tags::plan(&files, &editor.edited()).is_empty() || !editor.track_is_valid(&files);
            if unsaved {
                let text = tr("Trocar de faixa descarta as alterações ainda não salvas. Continuar?");
                if !dialogs::confirm_no(&dialog, &tr("Aplicar a"), &text) {
                    scope_choice.set_selection(scope.get() as u32);
                    return;
                }
            }
            scope.set(index);
            let files = scope_files(&batch, index);
            dialog.set_label(&dialog_title(&files));
            for (field, row) in editor.rows.iter().enumerate() {
                row.load(field, &files);
            }
            if let Some(numbering) = editor.numbering {
                numbering.set_value(false);
                numbering.enable(index == 0);
            }
            editor.cover_choice.set_selection(0);
            editor.describe_cover(&files);
            editor.refresh();
            scoped.replace(files);
            dialog.layout();
        });
    }
    let chosen = cover;
    cover_button.on_click(move |_| {
        let wildcard = format!("{} (*.jpg;*.jpeg;*.png)|*.jpg;*.jpeg;*.png", tr("Imagens JPEG ou PNG"));
        let Some(path) = dialogs::open_file(&dialog, &tr("Escolher a imagem da capa"), &wildcard) else { return };
        match Cover::load(&path) {
            Ok(cover) => {
                // Só há uma imagem na lista: a última escolhida.
                cover_choice.clear();
                for text in [tr("Manter como está"), tr("Remover a capa")] {
                    cover_choice.append(&text);
                }
                cover_choice.append(&tr!("Usar a imagem {name}", name = display_name(&path)));
                cover_choice.set_selection(2);
                let (kind, size) = cover.describe();
                chosen.replace(Some(cover));
                let text = "Capa escolhida: {name}, {kind} de {size}. Ela é gravada ao salvar.";
                let text = tr!(text, name = display_name(&path), kind = kind, size = size);
                if let Some(app) = crate::app::current() {
                    app.announce(text, Notice::Confirmations);
                }
            }
            Err(reason) => dialogs::warn(&dialog, &tr("Capa"), &reason),
        }
    });
    editor.refresh();
    // O Python não escolhe o foco: o da janela cai no primeiro controle, o "Aplicar a", quando há.
    match scope_choice {
        Some(choice) => choice.set_focus(),
        None => editor.rows[TITLE].control.set_focus(),
    }
    dialog.centre();
    let asked = (editor.clone(), scoped.clone());
    save.on_click(move |event| {
        // O clique é todo daqui: passando adiante, a janela se fecharia sozinha, como num OK comum.
        event.event.skip(false);
        let (editor, scoped) = &asked;
        if editor.track_is_valid(&scoped.borrow()) {
            dialog.end_modal(ID_OK);
            return;
        }
        let text = tr("O número da faixa precisa ser um número, como 3 ou 3/12.");
        dialogs::warn(&dialog, &tr("Número da faixa"), &text);
        editor.rows[TRACK].control.set_focus();
    });
    let saved = dialog.show_modal() == ID_OK;
    let request = saved.then(|| Request { edited: editor.edited(), files: scoped.borrow().clone() });
    dialog.destroy();
    request
}

impl App {
    /// Com o foco numa lista, edita a seleção dela; fora, o que toca.
    pub fn edit_tags(self: &Rc<Self>) {
        let in_list = self.is_list_focused();
        let chosen = if in_list { self.chosen_in_list() } else { self.chosen_in_player() };
        if chosen.is_empty() && !in_list {
            self.announce(tr("Nenhuma mídia está aberta para editar as tags."), Notice::Errors);
            return;
        }
        self.edit_tags_of(chosen);
    }

    pub fn edit_tags_of(self: &Rc<Self>, chosen: Vec<Chosen>) {
        if self.editing_tags.get() {
            self.announce(busy_text(writing().is_some()), Notice::Errors);
            return;
        }
        let paths = unique(chosen.into_iter().map(|item| item.path));
        let accepted: Vec<String> = paths.iter().filter(|path| tags::is_taggable(path)).cloned().collect();
        if accepted.is_empty() {
            let remote = !paths.is_empty() && paths.iter().all(|path| path.contains("://"));
            let text = if remote {
                "O editor de tags funciona com arquivos do computador."
            } else {
                "Nenhum arquivo selecionado aceita tags. O editor aceita MP3, FLAC, Ogg, Opus e M4A."
            };
            self.announce(tr(text), Notice::Errors);
            return;
        }
        let left_out = paths.len() - accepted.len();
        if accepted.len() > 1 {
            self.announce(tr("Lendo as tags..."), Notice::Progress);
        }
        self.editing_tags.set(true);
        let work = move || accepted.iter().map(|path| tags::read(path)).collect::<Vec<_>>();
        let release = Release::app(|app| app.editing_tags.set(false));
        self.in_background("tags", work, move |app, found| {
            // Daqui em diante quem solta a marca é o que vem abaixo.
            release.cancel();
            let (mut files, mut failures) = (Vec::new(), Vec::new());
            for result in found {
                match result {
                    Ok(tags) => files.push(tags),
                    Err(reason) => failures.push(reason),
                }
            }
            if !app.edit_read_tags(files, &failures, left_out) {
                app.editing_tags.set(false);
            }
        });
    }

    /// Mostra o editor e começa a gravar. `false` se não há o que gravar. `left_out` conta os
    /// arquivos que nem foram lidos; os que falharam na leitura se somam a eles.
    fn edit_read_tags(self: &Rc<Self>, files: Vec<Tags>, failures: &[String], left_out: usize) -> bool {
        if files.is_empty() {
            self.announce(unreadable_text(failures), Notice::Errors);
            return false;
        }
        let left_out = left_out + failures.len();
        if left_out > 0 {
            let text = trn(
                "{count} arquivo ficou de fora: não aceita tags ou não pôde ser lido.",
                "{count} arquivos ficaram de fora: não aceitam tags ou não puderam ser lidos.",
                left_out as i64,
            );
            self.announce(text.replace("{count}", &left_out.to_string()), Notice::Errors);
        }
        let Some(request) = ask(&self.ui.frame, &files) else { return false };
        let plan = tags::plan(&request.files, &request.edited);
        if plan.is_empty() {
            self.announce(tr("Nada mudou nas tags."), Notice::Confirmations);
            return false;
        }
        // Antes de soltar o arquivo: daqui em diante nada da reprodução o abre de novo, nem o
        // pré-carregamento da faixa seguinte, até a gravação terminar.
        let (stop, done) = begin_writing(plan.iter().map(|(path, _)| path.clone()).collect());
        let resume = self.release_for_writing(&plan);
        if plan.len() > 1 {
            self.announce(tr("Gravando as tags..."), Notice::Progress);
        }
        let work = move || {
            // Ao acabar, ou quebrar, quem espera pela gravação (a reprodução, a saída) é liberado.
            let _finished = Finished(done);
            let write = |(path, changes): (String, Changes)| {
                let result = tags::write(&path, &changes);
                (path, changes, result)
            };
            // Um arquivo começado é gravado até o fim; ao fechar, só os que faltam são deixados.
            let go = |_: &(String, Changes)| !stop.load(Ordering::SeqCst);
            plan.into_iter().take_while(go).map(write).collect::<Vec<_>>()
        };
        let release = Release::app(|app| {
            end_writing();
            app.editing_tags.set(false);
        });
        // Se a gravação quebrar, a resposta é solta sem rodar e o guarda ainda põe a faixa de volta.
        let finish = Release::new(move || {
            if let Some(app) = current() {
                app.continue_playback(resume.as_ref());
            }
        });
        self.in_background("tags", work, move |app, results| {
            release.now();
            app.finish_tags(files, results);
            finish.now();
        });
        true
    }

    /// Depois da gravação: toca o que a pessoa pediu enquanto esperava; sem pedido, devolve ao
    /// player a faixa que foi solta.
    fn continue_playback(self: &Rc<Self>, resume: Option<&Paused>) {
        end_writing();
        if let Some(held) = HELD.take() {
            self.play_current(held.tab, held.start_ms, held.paused, held.attempt);
        } else if let Some(resume) = resume {
            self.resume_after_writing(resume);
        }
    }

    /// Solta do player os arquivos que vão ser regravados: o que toca e o que vem a seguir.
    fn release_for_writing(&self, plan: &[(String, Changes)]) -> Option<Paused> {
        let is_target = |path: &str| plan.iter().any(|(changed, _)| same_path(changed, path));
        let mut state = self.state.borrow_mut();
        // Com uma passagem preparada, a próxima faixa também está aberta.
        state.drop_next_track();
        let deck = state.deck.as_mut()?;
        deck.settle();
        if deck.preload_target().is_some_and(|(path, _)| is_target(path)) {
            deck.discard_preload();
        }
        let player = deck.active().state();
        let path = player.path.clone().filter(|path| is_target(path))?;
        deck.stop();
        let position_ms = player.position_ms.unwrap_or(0);
        state.playing_mut().remember_position(position_ms, !player.paused);
        Some(Paused { path, position_ms, paused: player.paused })
    }

    fn resume_after_writing(self: &Rc<Self>, resume: &Paused) {
        let tab = {
            let state = self.state.borrow();
            // A pessoa pode ter trocado de faixa enquanto as tags eram gravadas.
            let same = state.playing().current_path() == Some(resume.path.as_str());
            if !same || state.has_media() {
                return;
            }
            state.playing_tab
        };
        self.play_current(tab, resume.position_ms, resume.paused, Attempt::default());
    }

    fn finish_tags(self: &Rc<Self>, files: Vec<Tags>, results: Vec<(String, Changes, Result<(), String>)>) {
        let total = results.len();
        let mut renamed = Vec::new();
        let mut failures = Vec::new();
        for (path, changes, result) in results {
            match result {
                Err(reason) => failures.push((display_name(&path).to_owned(), reason)),
                Ok(()) if changes.fields[TITLE].is_some() || changes.fields[ARTIST].is_some() => {
                    let known = files.iter().find(|tags| tags.path == path).map(|tags| tags.fields.clone());
                    let known = known.unwrap_or_default();
                    let now = |field: usize| changes.fields[field].as_deref().unwrap_or(&known[field]);
                    renamed.push((path.clone(), tags::label(&path, now(TITLE), now(ARTIST))));
                }
                Ok(()) => {}
            }
        }
        self.rename_items(renamed);
        let written = total - failures.len();
        let (text, notice) = match (written, failures.as_slice()) {
            (_, []) => {
                let text = trn("Tags salvas.", "Tags salvas em {count} arquivos.", written as i64);
                (text.replace("{count}", &written.to_string()), Notice::Confirmations)
            }
            (0, [(_, reason)]) => (reason.clone(), Notice::Errors),
            (0, _) => (tr("Nenhum arquivo foi gravado."), Notice::Errors),
            _ => {
                let text = "Tags salvas em {written} de {total} arquivos.";
                (tr!(text, written = written, total = total), Notice::Errors)
            }
        };
        self.announce(text, notice);
        if total > 1 {
            offer_failures(self, &tr("Editar tags"), &failures);
        }
    }

    /// Troca o nome dos itens em todas as abas e na biblioteca.
    fn rename_items(&self, renamed: Vec<(String, String)>) {
        if renamed.is_empty() {
            return;
        }
        let changed: Vec<(usize, bool)> = {
            let mut state = self.state.borrow_mut();
            let tabs = state.tabs.iter_mut().enumerate();
            let rename = |(index, tab): (usize, &mut crate::app::Tab)| {
                let (mut any, mut retitled) = (false, false);
                for (path, label) in &renamed {
                    any |= tab.playlist.rename(path, label);
                    retitled |= name_after_item(&mut tab.playlist, path, label);
                }
                (any || retitled).then_some((index, retitled))
            };
            tabs.filter_map(rename).collect()
        };
        for (tab, retitled) in changed {
            self.refresh_list(tab);
            if retitled {
                self.refresh_tab_title(tab);
            }
        }
        self.refresh_title();
        self.register_in_library(renamed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, title: &str) -> Tags {
        Tags {
            path: name.to_owned(),
            fields: [title.to_owned(), String::new(), String::new(), String::new()],
            cover: None,
        }
    }

    #[test]
    fn the_same_file_selected_twice_counts_once() {
        let paths = ["a.mp3", "b.mp3", "a.mp3", "", "c.mp3", "b.mp3"].map(String::from);
        assert_eq!(unique(paths), ["a.mp3", "b.mp3", "c.mp3"]);
    }

    #[test]
    fn the_busy_message_says_whether_the_tags_are_being_read_or_written() {
        assert_eq!(busy_text(false), "Aguarde: as tags ainda estão sendo lidas.");
        assert_eq!(busy_text(true), "Aguarde: as tags ainda estão sendo gravadas.");
    }

    #[test]
    fn a_single_unreadable_file_explains_itself() {
        let one = ["O arquivo não foi encontrado.".to_owned()];
        assert_eq!(unreadable_text(&one), "O arquivo não foi encontrado.");
        let two = ["a".to_owned(), "b".to_owned()];
        assert_eq!(unreadable_text(&two), "Não foi possível ler as tags dos arquivos selecionados.");
        assert_eq!(unreadable_text(&[]), "Não foi possível ler as tags dos arquivos selecionados.");
    }

    #[test]
    fn paths_match_like_the_python_comparison() {
        assert!(same_path("C:/Musicas/A.mp3", "c:\\musicas\\a.MP3"));
        assert!(same_path("https://x.com/A", "HTTPS://X.COM/a"));
        assert!(!same_path("C:/Musicas/a.mp3", "C:/Musicas/b.mp3"));
        assert!(!same_path("", ""));
    }

    #[test]
    fn a_file_is_only_held_back_while_it_is_being_written() {
        let (stop, done) = begin_writing(vec!["C:/Musicas/A.mp3".to_owned()]);
        assert!(being_written("c:\\musicas\\a.mp3"));
        assert!(!being_written("C:/Musicas/b.mp3"));
        assert!(!stop.load(Ordering::SeqCst));
        stop_writing();
        assert!(stop.load(Ordering::SeqCst), "ao fechar, a gravação não começa outro arquivo");
        done.store(true, Ordering::SeqCst);
        assert!(!being_written("C:/Musicas/A.mp3"), "acabou: a reprodução pode abrir o arquivo");
        end_writing();
        assert!(writing().is_none());
    }

    #[test]
    fn a_playlist_of_one_file_takes_its_name() {
        let mut playlist = Playlist::new("Antigo");
        playlist.set_items(vec!["a.mp3".to_owned()], None, Some(0));
        assert!(name_after_item(&mut playlist, "a.mp3", "Ana — Novo"));
        assert_eq!(playlist.title, "Ana — Novo");
        assert!(!name_after_item(&mut playlist, "a.mp3", "Ana — Novo"), "já tem esse nome");
        // Nem com vários itens, nem de uma pasta aberta, nem de um arquivo de playlist.
        playlist.set_items(vec!["a.mp3".to_owned(), "b.mp3".to_owned()], None, Some(0));
        assert!(!name_after_item(&mut playlist, "a.mp3", "Outro"));
        playlist.set_items(vec!["a.mp3".to_owned()], None, Some(0));
        playlist.source_path = Some("C:/listas/a.m3u".to_owned());
        assert!(!name_after_item(&mut playlist, "a.mp3", "Outro"));
        playlist.source_path = None;
        playlist.standalone_tab = true;
        assert!(!name_after_item(&mut playlist, "a.mp3", "Outro"));
        assert_eq!(playlist.title, "Ana — Novo");
    }

    #[test]
    fn the_scope_is_all_files_or_one_of_them() {
        let batch = [file("a.mp3", "Um"), file("b.mp3", "Dois"), file("c.mp3", "Três")];
        assert_eq!(scope_files(&batch, 0).len(), 3);
        assert_eq!(scope_files(&batch, 2)[0].path, "b.mp3");
        // Uma posição que não existe volta a valer para todos.
        assert_eq!(scope_files(&batch, 9).len(), 3);
    }

    #[test]
    fn one_file_of_the_batch_gets_its_own_values() {
        let batch = [file("a.mp3", "Um"), file("b.mp3", "Dois")];
        assert_eq!(tags::common(&batch, TITLE), None);
        assert_eq!(tags::common(&scope_files(&batch, 1), TITLE).as_deref(), Some("Um"));
        let edited =
            Edited { fields: ["Novo".into(), String::new(), String::new(), String::new()], ..Edited::default() };
        let plan = tags::plan(&scope_files(&batch, 2), &edited);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].0, "b.mp3");
    }
}
