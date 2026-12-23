//! Fala pelo leitor de tela, em thread própria.
//!
//! Falar pode demorar (o NVDA está em outro processo), então a tela só põe a
//! mensagem na fila. Sem leitor de tela aberto, nada é falado: o KeyTune não
//! usa a voz do Windows no lugar dele.

use std::io::Write;
use std::sync::mpsc::{Sender, channel};
use std::thread;

struct Message {
    text: String,
    interrupt: bool,
}

#[derive(Clone)]
pub struct Speaker {
    messages: Sender<Message>,
}

impl Speaker {
    pub fn start() -> Self {
        let (messages, inbox) = channel::<Message>();
        // Sem a thread as mensagens se perdem, e o player segue funcionando.
        let _ = thread::Builder::new().name("keytune-fala".into()).spawn(move || {
            let mut output = platform::Output::default();
            // Para os testes automáticos, que não têm leitor de tela.
            let print = std::env::var_os("KEYTUNE_PRINT_SPEECH").is_some();
            for message in inbox {
                if print {
                    let _ = writeln!(std::io::stderr(), "FALA: {}", message.text);
                }
                output.speak(&message.text, message.interrupt);
            }
        });
        Self { messages }
    }

    pub fn speak(&self, text: impl Into<String>, interrupt: bool) {
        let text = text.into();
        if !text.trim().is_empty() {
            let _ = self.messages.send(Message { text, interrupt });
        }
    }
}

#[cfg(windows)]
mod platform {
    use prismer::Prism;

    /// Os leitores de tela que o Prism conhece no Windows. As vozes comuns
    /// (SAPI, OneCore) ficam de fora.
    const SCREEN_READERS: [&str; 6] = ["nvda", "jaws", "zdsr", "zoomtext", "systemaccess", "narrator"];

    #[derive(Default)]
    pub struct Output {
        prism: Option<Prism>,
    }

    impl Output {
        pub fn speak(&mut self, text: &str, interrupt: bool) {
            if self.prism.is_none() {
                self.prism = Prism::new().ok();
            }
            let Some(prism) = &self.prism else { return };
            // Procurado a cada mensagem: o leitor pode ter sido aberto ou
            // trocado com o KeyTune já em uso.
            for id in prism.backend_ids() {
                let name = prism.backend_name(id).unwrap_or_default().to_lowercase().replace([' ', '-', '_'], "");
                if !SCREEN_READERS.iter().any(|reader| name.contains(reader)) {
                    continue;
                }
                let Ok(backend) = prism.acquire(id) else { continue };
                let _ = backend.initialize();
                if backend.output(text, interrupt).is_ok() || backend.speak(text, interrupt).is_ok() {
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
        pub fn speak(&mut self, _text: &str, _interrupt: bool) {}
    }
}
