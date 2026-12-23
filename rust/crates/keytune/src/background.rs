//! Trabalho fora da thread da tela, com a resposta de volta nela.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use crate::app::{App, post};

/// Por onde a outra thread responde.
pub type Reply<R> = Box<dyn FnOnce(R) + Send>;
type Answer = Box<dyn Any + Send>;
type Done = Box<dyn FnOnce(&Rc<App>, Answer)>;

/// As respostas esperadas. Só a thread da tela mexe aqui, por isso `done` pode
/// guardar controles da janela.
#[derive(Default)]
pub struct Waiting {
    next: Cell<u64>,
    done: RefCell<HashMap<u64, Done>>,
}

impl Waiting {
    /// Guarda `done` e devolve por onde a outra thread responde.
    fn expect<R: Send + 'static>(&self, done: impl FnOnce(&Rc<App>, R) + 'static) -> Reply<R> {
        let ticket = self.next.get();
        self.next.set(ticket + 1);
        let done: Done = Box::new(move |app, answer| {
            if let Ok(answer) = answer.downcast::<R>() {
                done(app, *answer);
            }
        });
        self.done.borrow_mut().insert(ticket, done);
        Box::new(move |answer: R| {
            let answer: Answer = Box::new(answer);
            post(move |app| {
                let done = app.waiting.done.borrow_mut().remove(&ticket);
                if let Some(done) = done {
                    done(app, answer);
                }
            });
        })
    }
}

impl App {
    /// Roda `work` numa thread nova e entrega o resultado a `done`, na tela.
    pub fn in_background<R: Send + 'static>(
        &self,
        name: &str,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&Rc<App>, R) + 'static,
    ) {
        let answer = self.waiting.expect(done);
        // Sem thread não há resposta; quem pediu segue usando o programa.
        let _ = thread::Builder::new().name(format!("keytune-{name}")).spawn(move || answer(work()));
    }

    pub fn expect<R: Send + 'static>(&self, done: impl FnOnce(&Rc<App>, R) + 'static) -> Reply<R> {
        self.waiting.expect(done)
    }
}

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// Uma thread dona de um recurso, que só é aberto no primeiro pedido.
pub struct Worker<T> {
    jobs: Sender<Job<T>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl<T: 'static> Worker<T> {
    pub fn start(name: &str, open: impl FnOnce() -> T + Send + 'static) -> Option<Self> {
        let (jobs, inbox) = channel::<Job<T>>();
        let thread = thread::Builder::new().name(format!("keytune-{name}")).spawn(move || {
            let Ok(first) = inbox.recv() else { return };
            let mut resource = open();
            first(&mut resource);
            for job in inbox {
                job(&mut resource);
            }
        });
        Some(Self { jobs, thread: Some(thread.ok()?) })
    }

    pub fn run(&self, job: impl FnOnce(&mut T) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    /// Termina o que já foi pedido e fecha o recurso.
    pub fn finish(mut self) {
        let thread = self.thread.take();
        drop(self);
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}
