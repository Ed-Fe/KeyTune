//! O registro de logs, igual ao de `src/player/log.py`.
//!
//! O arquivo é `logs/keytune.log`, na pasta de dados. Passa de 2 MB, vira
//! `keytune.log.1` e os antigos andam uma casa, até o `.3`. Cada linha é
//! `2026-12-24 23:18:12 [WARNING] keytune.módulo: texto`, em UTF-8.
//!
//! Quem quer registrar algo usa a biblioteca `log` (`log::warn!(...)`): só
//! entram os nomes que começam por `keytune`, como no Python, onde só existe a
//! raiz `keytune`. Desligado, nada é gravado e nenhum arquivo é criado.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use keytune_core::i18n::tr;
use log::{Level, LevelFilter, Log, Metadata, Record};

pub const LOG_FILE: &str = "keytune.log";
pub const LOG_DIR: &str = "logs";
/// Os níveis da janela de configuração, do mais ao menos detalhado.
pub const LEVELS: [&str; 4] = ["DEBUG", "INFO", "WARNING", "ERROR"];
pub const DEFAULT_LEVEL: &str = "WARNING";
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const BACKUP_COUNT: usize = 3;
const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// O nome de cada nível na tela de configurar os logs.
pub fn level_label(level: &str) -> String {
    match level {
        "DEBUG" => tr("Depuração (DEBUG)"),
        "INFO" => tr("Informativo (INFO)"),
        "ERROR" => tr("Apenas erros (ERROR)"),
        _ => tr("Avisos (WARNING)"),
    }
}

/// A pasta dos arquivos de log, dentro da pasta de dados.
pub fn log_dir(storage: &Path) -> PathBuf {
    storage.join(LOG_DIR)
}

/// O nível pedido. Um nome desconhecido vale `WARNING`.
pub fn parse_level(level: &str) -> LevelFilter {
    match level.trim().to_uppercase().as_str() {
        "DEBUG" => LevelFilter::Debug,
        "INFO" => LevelFilter::Info,
        "ERROR" => LevelFilter::Error,
        _ => LevelFilter::Warn,
    }
}

/// O nome do nível na linha do arquivo.
fn level_name(level: Level) -> &'static str {
    match level {
        Level::Error => "ERROR",
        Level::Warn => "WARNING",
        Level::Info => "INFO",
        Level::Debug | Level::Trace => "DEBUG",
    }
}

/// `keytune_net::youtube` vira `keytune.net.youtube`, como os nomes do Python.
pub fn logger_name(target: &str) -> String {
    let name = target.replace("::", ".");
    match name.strip_prefix("keytune_") {
        Some(rest) => format!("keytune.{rest}"),
        None => name,
    }
}

fn is_ours(target: &str) -> bool {
    target.starts_with("keytune")
}

/// Uma linha do arquivo, sem a quebra no fim.
pub fn format_line(time: &str, level: &str, name: &str, message: &str) -> String {
    format!("{time} [{level}] {name}: {message}")
}

/// Ano, mês, dia, hora, minuto e segundo.
type Clock = (i64, u32, u32, u32, u32, u32);

/// A data civil de um número de dias desde 1970-01-01.
#[cfg(any(test, not(windows)))]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(any(test, not(windows)))]
fn utc_clock(seconds: i64) -> Clock {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let in_day = seconds.rem_euclid(86_400) as u32;
    (year, month, day, in_day / 3600, in_day / 60 % 60, in_day % 60)
}

/// A hora do relógio do computador, como o Python (`time.localtime`).
#[cfg(windows)]
fn local_clock() -> Clock {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut time = SystemTime::default();
    // SAFETY: a função só escreve na estrutura, que tem o formato do Windows.
    unsafe { GetLocalTime(&mut time) };
    (
        i64::from(time.year),
        u32::from(time.month),
        u32::from(time.day),
        u32::from(time.hour),
        u32::from(time.minute),
        u32::from(time.second),
    )
}

/// Fora do Windows o relógio é o UTC: o programa de verdade só roda lá.
#[cfg(not(windows))]
fn local_clock() -> Clock {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    utc_clock(since.as_secs() as i64)
}

fn timestamp() -> String {
    let (year, month, day, hour, minute, second) = local_clock();
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

struct Sink {
    path: PathBuf,
    file: File,
    size: u64,
}

struct Inner {
    sink: Option<Sink>,
    filter: LevelFilter,
}

/// O registro. Só existe um em uso, mas os testes criam outros.
pub struct Logger {
    inner: Mutex<Inner>,
    max_bytes: u64,
    backups: usize,
}

impl Logger {
    pub const fn new() -> Self {
        Self::with_limits(MAX_BYTES, BACKUP_COUNT)
    }

    pub const fn with_limits(max_bytes: u64, backups: usize) -> Self {
        Self { inner: Mutex::new(Inner { sink: None, filter: LevelFilter::Off }), max_bytes, backups }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Liga ou desliga o registro. Pode ser repetida à vontade.
    ///
    /// Com erro (a pasta não pode ser criada, por exemplo), o registro fica
    /// desligado e quem chamou decide o que fazer.
    pub fn configure(&self, folder: &Path, enabled: bool, level: &str) -> io::Result<LevelFilter> {
        let mut inner = self.lock();
        inner.sink = None;
        inner.filter = LevelFilter::Off;
        if !enabled {
            return Ok(LevelFilter::Off);
        }
        fs::create_dir_all(folder)?;
        let path = folder.join(LOG_FILE);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        inner.sink = Some(Sink { path, file, size });
        inner.filter = parse_level(level);
        Ok(inner.filter)
    }

    /// Escreve uma linha, girando os arquivos se o atual encheu.
    pub fn write(&self, level: Level, name: &str, message: &str) {
        let mut inner = self.lock();
        if level > inner.filter {
            return;
        }
        let line = format_line(&timestamp(), level_name(level), name, message) + NEWLINE;
        let Some(sink) = inner.sink.as_mut() else { return };
        if sink.size + line.len() as u64 >= self.max_bytes {
            self.rotate(sink);
        }
        // Um disco cheio não derruba o programa.
        if sink.file.write_all(line.as_bytes()).is_ok() {
            sink.size += line.len() as u64;
        }
    }

    /// `keytune.log.2` vira `.3`, `.1` vira `.2` e o atual vira `.1`.
    fn rotate(&self, sink: &mut Sink) {
        let numbered = |number: usize| {
            let mut name = sink.path.clone().into_os_string();
            name.push(format!(".{number}"));
            PathBuf::from(name)
        };
        if self.backups > 0 {
            for number in (1..self.backups).rev() {
                let (from, to) = (numbered(number), numbered(number + 1));
                if from.exists() {
                    let _ = fs::remove_file(&to);
                    let _ = fs::rename(&from, &to);
                }
            }
            let first = numbered(1);
            let _ = fs::remove_file(&first);
            let _ = fs::rename(&sink.path, &first);
        }
        // Sem cópias, ou se a troca falhou, recomeça o arquivo do zero.
        let reopened = OpenOptions::new().create(true).append(true).open(&sink.path);
        if let Ok(file) = reopened {
            sink.size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
            sink.file = file;
        }
    }
}

impl Default for Logger {
    fn default() -> Self {
        Self::new()
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        is_ours(metadata.target()) && metadata.level() <= self.lock().filter
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            self.write(record.level(), &logger_name(record.target()), &record.args().to_string());
        }
    }

    fn flush(&self) {
        if let Some(sink) = self.lock().sink.as_mut() {
            let _ = sink.file.flush();
        }
    }
}

/// O registro do programa.
static LOGGER: Logger = Logger::new();

/// Liga o registro do programa à biblioteca `log`. Sem `setup`, nada é gravado.
pub fn install() {
    // Só o primeiro pedido vale; os outros já estão atendidos.
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(LevelFilter::Off);
}

/// Configura o registro do programa, como `setup_logging` do Python.
pub fn setup(storage: &Path, enabled: bool, level: &str) -> io::Result<()> {
    install();
    let result = LOGGER.configure(&log_dir(storage), enabled, level);
    log::set_max_level(*result.as_ref().unwrap_or(&LevelFilter::Off));
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(folder: &Path) -> String {
        fs::read_to_string(folder.join(LOG_FILE)).unwrap_or_default()
    }

    fn record(logger: &Logger, level: Level, target: &str, message: &str) {
        logger.log(&Record::builder().args(format_args!("{message}")).level(level).target(target).build());
    }

    #[test]
    fn every_level_has_a_label() {
        let labels: Vec<String> = LEVELS.iter().map(|level| level_label(level)).collect();
        assert_eq!(labels, ["Depuração (DEBUG)", "Informativo (INFO)", "Avisos (WARNING)", "Apenas erros (ERROR)"]);
        assert_eq!(level_label("outro"), "Avisos (WARNING)");
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_088), (2024, 12, 31));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(utc_clock(1_798_154_292), (2026, 12, 24, 23, 18, 12));
    }

    #[test]
    fn line_has_the_same_shape_as_python() {
        assert_eq!(
            format_line("2026-12-24 23:18:12", "WARNING", "keytune.help", "uma coisa"),
            "2026-12-24 23:18:12 [WARNING] keytune.help: uma coisa"
        );
        assert_eq!(timestamp().len(), "2026-12-24 23:18:12".len());
    }

    #[test]
    fn names_follow_the_module_path() {
        assert_eq!(logger_name("keytune::help::diagnostics"), "keytune.help.diagnostics");
        assert_eq!(logger_name("keytune_net::youtube"), "keytune.net.youtube");
        assert_eq!(logger_name("keytune"), "keytune");
    }

    #[test]
    fn unknown_levels_are_warnings() {
        assert_eq!(parse_level("debug"), LevelFilter::Debug);
        assert_eq!(parse_level(" INFO "), LevelFilter::Info);
        assert_eq!(parse_level("ERROR"), LevelFilter::Error);
        assert_eq!(parse_level("WARNING"), LevelFilter::Warn);
        assert_eq!(parse_level("barulhento"), LevelFilter::Warn);
        assert_eq!(parse_level(""), LevelFilter::Warn);
    }

    #[test]
    fn disabled_creates_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let logs = folder.path().join("logs");
        let logger = Logger::new();
        assert_eq!(logger.configure(&logs, false, "DEBUG").unwrap(), LevelFilter::Off);
        record(&logger, Level::Error, "keytune::x", "nada");
        assert!(!logs.exists());
    }

    #[test]
    fn writes_only_what_the_level_allows() {
        let folder = tempfile::tempdir().unwrap();
        let logger = Logger::new();
        logger.configure(folder.path(), true, "WARNING").unwrap();
        record(&logger, Level::Info, "keytune::x", "informação");
        record(&logger, Level::Warn, "keytune::x", "aviso");
        record(&logger, Level::Error, "keytune_net::y", "erro com acentuação: çãé");
        // Outras bibliotecas não entram, qualquer que seja o nível.
        record(&logger, Level::Error, "ureq::run", "de fora");
        let written = text(folder.path());
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(lines.len(), 2, "{written}");
        assert!(lines[0].ends_with("[WARNING] keytune.x: aviso"), "{}", lines[0]);
        assert!(lines[1].ends_with("[ERROR] keytune.net.y: erro com acentuação: çãé"), "{}", lines[1]);
        let stamp = &lines[0][..19];
        assert!(stamp.chars().filter(char::is_ascii_digit).count() == 14 && &stamp[4..5] == "-", "{stamp}");
    }

    #[test]
    fn debug_level_lets_everything_through() {
        let folder = tempfile::tempdir().unwrap();
        let logger = Logger::new();
        logger.configure(folder.path(), true, "DEBUG").unwrap();
        record(&logger, Level::Debug, "keytune::x", "detalhe");
        record(&logger, Level::Trace, "keytune::x", "fino demais");
        assert_eq!(text(folder.path()).lines().count(), 1);
    }

    #[test]
    fn reconfiguring_keeps_the_same_file() {
        let folder = tempfile::tempdir().unwrap();
        let logger = Logger::new();
        logger.configure(folder.path(), true, "INFO").unwrap();
        record(&logger, Level::Info, "keytune::x", "primeira");
        logger.configure(folder.path(), false, "INFO").unwrap();
        record(&logger, Level::Error, "keytune::x", "com o registro desligado");
        logger.configure(folder.path(), true, "ERROR").unwrap();
        record(&logger, Level::Warn, "keytune::x", "abaixo do nível");
        record(&logger, Level::Error, "keytune::x", "segunda");
        let written = text(folder.path());
        assert_eq!(written.lines().count(), 2, "{written}");
        assert!(written.contains("primeira") && written.contains("segunda"));
    }

    #[test]
    fn full_file_rotates_and_keeps_three_copies() {
        let folder = tempfile::tempdir().unwrap();
        let logger = Logger::with_limits(300, 3);
        logger.configure(folder.path(), true, "WARNING").unwrap();
        for number in 0..40 {
            record(&logger, Level::Warn, "keytune::x", &format!("linha número {number:02} com algum texto"));
        }
        let names: std::collections::BTreeSet<String> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let expected = ["keytune.log", "keytune.log.1", "keytune.log.2", "keytune.log.3"];
        assert_eq!(names.iter().map(String::as_str).collect::<Vec<_>>(), expected);
        // O mais novo está no arquivo atual e nenhum passa do limite.
        assert!(text(folder.path()).contains("número 39"));
        for name in expected {
            assert!(fs::metadata(folder.path().join(name)).unwrap().len() < 300 + 100, "{name}");
        }
        assert!(fs::read_to_string(folder.path().join("keytune.log.1")).unwrap().contains("número 3"));
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let blocker = folder.path().join("arquivo");
        fs::write(&blocker, "x").unwrap();
        let logger = Logger::new();
        assert!(logger.configure(&blocker.join("logs"), true, "INFO").is_err());
        // Sem registro, não grava e não quebra.
        record(&logger, Level::Error, "keytune::x", "perdido");
    }
}
