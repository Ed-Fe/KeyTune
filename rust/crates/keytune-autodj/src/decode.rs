//! A leitura do áudio pelo FFmpeg: amostras mono a 22050 Hz, no máximo 15 minutos.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use keytune_core::i18n::tr;

use crate::analyzer::{MAX_DURATION_SECONDS, SAMPLE_RATE};

/// Por que o áudio não foi lido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Quem pediu não precisa mais do resultado.
    Cancelled,
    /// O motivo, já em texto para quem ouve.
    Failed(String),
}

/// De onde vem o áudio: um arquivo, ou um endereço com os cabeçalhos que ele exige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub input: String,
    pub headers: Vec<(String, String)>,
}

impl Source {
    pub fn file(path: &str) -> Self {
        Self { input: path.to_owned(), headers: Vec::new() }
    }

    fn is_remote(&self) -> bool {
        let lowered = self.input.to_lowercase();
        lowered.starts_with("http://") || lowered.starts_with("https://")
    }
}

/// Os argumentos do FFmpeg que entregam o áudio cru (f32 little endian) na saída.
pub fn arguments(source: &Source, maximum_seconds: usize) -> Vec<String> {
    let mut arguments: Vec<String> = ["-nostdin", "-v", "error", "-nostats"].map(str::to_owned).into();
    if source.is_remote() {
        arguments.extend(
            ["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "3", "-rw_timeout", "30000000"]
                .map(str::to_owned),
        );
        if !source.headers.is_empty() {
            let block: String = source.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
            arguments.extend(["-headers".to_owned(), block]);
        }
    }
    arguments.extend(["-i".to_owned(), source.input.clone()]);
    arguments.extend(["-vn", "-sn", "-dn", "-map", "0:a:0", "-ac", "1", "-ar"].map(str::to_owned));
    arguments.push(SAMPLE_RATE.to_string());
    arguments.extend(["-t".to_owned(), maximum_seconds.to_string()]);
    arguments.extend(["-f", "f32le", "-"].map(str::to_owned));
    arguments
}

fn command(ffmpeg: &Path, arguments: &[String]) -> Command {
    let mut command = Command::new(ffmpeg);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

/// Os bytes de uma sequência de f32 little endian; o que sobra fica em `rest`.
fn push_samples(samples: &mut Vec<f32>, rest: &mut Vec<u8>, chunk: &[u8], limit: usize) {
    rest.extend_from_slice(chunk);
    let usable = rest.len() / 4 * 4;
    for bytes in rest[..usable].chunks_exact(4) {
        if samples.len() >= limit {
            break;
        }
        let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        samples.push(if value.is_finite() { value } else { 0.0 });
    }
    rest.drain(..usable);
}

/// Lê até 15 minutos de áudio. O segundo valor diz se o áudio foi cortado.
pub fn decode(ffmpeg: &Path, source: &Source, cancelled: &dyn Fn() -> bool) -> Result<(Vec<f32>, bool), DecodeError> {
    let limit = SAMPLE_RATE * MAX_DURATION_SECONDS;
    let arguments = arguments(source, MAX_DURATION_SECONDS);
    let mut child = command(ffmpeg, &arguments)
        .spawn()
        .map_err(|error| DecodeError::Failed(format!("{} {error}", tr("Não foi possível iniciar o FFmpeg."))))?;
    let mut stdout = child.stdout.take().ok_or_else(|| DecodeError::Failed(tr("Não foi possível ler o áudio.")))?;
    let mut stderr = child.stderr.take();
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    let reader = std::thread::spawn(move || {
        let mut buffer = vec![0u8; 256 * 1024];
        while let Ok(count) = stdout.read(&mut buffer) {
            if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let diagnostics = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stream) = stderr.as_mut() {
            let mut bytes = Vec::new();
            let _ = stream.take(8 * 1024).read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        text
    });

    let mut samples = Vec::new();
    let mut rest = Vec::new();
    let mut stopped = None;
    loop {
        if cancelled() {
            stopped = Some(DecodeError::Cancelled);
            break;
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) => {
                push_samples(&mut samples, &mut rest, &chunk, limit);
                if samples.len() >= limit {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let early = stopped.is_some() || samples.len() >= limit;
    if early {
        let _ = child.kill();
    }
    let status = child.wait();
    let _ = reader.join();
    let detail = diagnostics.join().unwrap_or_default();
    if let Some(error) = stopped {
        return Err(error);
    }
    if samples.is_empty() {
        let lowered = detail.to_lowercase();
        let message = if lowered.contains("matches no streams") || lowered.contains("does not contain any stream") {
            tr("A mídia não contém uma faixa de áudio.")
        } else {
            let tail: String = detail.split_whitespace().collect::<Vec<_>>().join(" ");
            let tail: String = tail.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
            let code = status.ok().and_then(|status| status.code()).map_or(String::new(), |code| format!(" ({code})"));
            if tail.is_empty() {
                format!("{}{code}", tr("O FFmpeg não conseguiu ler o áudio."))
            } else {
                format!("{}{code} {tail}", tr("O FFmpeg não conseguiu ler o áudio."))
            }
        };
        return Err(DecodeError::Failed(message));
    }
    let truncated = samples.len() >= limit;
    Ok((samples, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_files_decode_to_raw_mono_audio() {
        let arguments = arguments(&Source::file("C:\\Música\\a.mp3"), 900);
        let position = |name: &str| arguments.iter().position(|item| item == name).unwrap();
        assert_eq!(arguments[position("-i") + 1], "C:\\Música\\a.mp3");
        assert_eq!(arguments[position("-ac") + 1], "1");
        assert_eq!(arguments[position("-ar") + 1], "22050");
        assert_eq!(arguments[position("-t") + 1], "900");
        assert_eq!(arguments.last().unwrap(), "-");
        assert!(!arguments.contains(&"-headers".to_owned()));
    }

    #[test]
    fn remote_streams_carry_their_headers() {
        let source = Source {
            input: "https://example.test/audio".into(),
            headers: vec![("User-Agent".into(), "KeyTune".into())],
        };
        let arguments = arguments(&source, 900);
        let position = arguments.iter().position(|item| item == "-headers").unwrap();
        assert_eq!(arguments[position + 1], "User-Agent: KeyTune\r\n");
        assert!(position < arguments.iter().position(|item| item == "-i").unwrap());
    }

    #[test]
    fn splits_samples_across_chunks() {
        let (mut samples, mut rest) = (Vec::new(), Vec::new());
        let bytes: Vec<u8> = [1.5f32, -0.25, 3.0].iter().flat_map(|value| value.to_le_bytes()).collect();
        push_samples(&mut samples, &mut rest, &bytes[..6], 100);
        push_samples(&mut samples, &mut rest, &bytes[6..], 100);
        assert_eq!(samples, vec![1.5, -0.25, 3.0]);
        assert!(rest.is_empty());
    }

    #[test]
    fn stops_at_the_limit_and_drops_non_finite_values() {
        let (mut samples, mut rest) = (Vec::new(), Vec::new());
        let bytes: Vec<u8> = [f32::NAN, 0.5, 0.75].iter().flat_map(|value| value.to_le_bytes()).collect();
        push_samples(&mut samples, &mut rest, &bytes, 2);
        assert_eq!(samples, vec![0.0, 0.5]);
    }

    #[test]
    fn a_missing_program_is_reported() {
        let error = decode(Path::new("definitely-not-ffmpeg-binary"), &Source::file("x.mp3"), &|| false).unwrap_err();
        assert!(matches!(error, DecodeError::Failed(_)));
    }
}
