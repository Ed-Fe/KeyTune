//! Fala pelo leitor de tela, em thread própria (uma cópia pequena do `speech.rs` do player).
//!
//! Sem leitor de tela aberto, nada é falado.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
pub struct Speaker {
    messages: Sender<String>,
    requested: Arc<AtomicUsize>,
    spoken: Arc<(Mutex<usize>, Condvar)>,
}

impl Speaker {
    pub fn start() -> Self {
        let (messages, inbox) = channel::<String>();
        let spoken = Arc::new((Mutex::new(0usize), Condvar::new()));
        let finished = spoken.clone();
        // Sem a thread nada é falado, e a atualização segue.
        let _ = thread::Builder::new().name("keytune-fala".into()).spawn(move || {
            let mut output = platform::Output::default();
            for text in inbox {
                output.speak(&text);
                *finished.0.lock().unwrap_or_else(|error| error.into_inner()) += 1;
                finished.1.notify_all();
            }
        });
        Self { messages, requested: Arc::default(), spoken }
    }

    pub fn speak(&self, text: impl Into<String>) {
        let text = text.into();
        if !text.trim().is_empty() && self.messages.send(text).is_ok() {
            self.requested.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Espera o leitor receber o que já foi pedido, ou desiste: o processo vai sair.
    pub fn flush(&self, timeout: Duration) {
        let wanted = self.requested.load(Ordering::SeqCst);
        let guard = self.spoken.0.lock().unwrap_or_else(|error| error.into_inner());
        let _ = self.spoken.1.wait_timeout_while(guard, timeout, |done| *done < wanted);
    }
}

#[cfg(windows)]
mod platform {
    use prismer::Prism;

    /// Os leitores de tela que o Prism conhece no Windows. As vozes comuns ficam de fora.
    const SCREEN_READERS: [&str; 6] = ["nvda", "jaws", "zdsr", "zoomtext", "systemaccess", "narrator"];

    #[derive(Default)]
    pub struct Output {
        prism: Option<Prism>,
    }

    impl Output {
        pub fn speak(&mut self, text: &str) {
            if self.prism.is_none() {
                self.prism = Prism::new().ok();
            }
            let Some(prism) = &self.prism else { return };
            for id in prism.backend_ids() {
                let name = prism.backend_name(id).unwrap_or_default().to_lowercase().replace([' ', '-', '_'], "");
                if !SCREEN_READERS.iter().any(|reader| name.contains(reader)) {
                    continue;
                }
                let Ok(backend) = prism.acquire(id) else { continue };
                let _ = backend.initialize();
                if backend.output(text, false).is_ok() || backend.speak(text, false).is_ok() {
                    return;
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    #[derive(Default)]
    pub struct Output {}

    impl Output {
        pub fn speak(&mut self, _text: &str) {}
    }
}
