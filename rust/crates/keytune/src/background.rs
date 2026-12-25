//! Trabalho fora da thread da tela, com a resposta de volta nela.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use crate::app::{App, current, post};

/// Por onde a outra thread responde.
pub type Reply<R> = Box<dyn FnOnce(R) + Send>;
type Answer = Box<dyn Any + Send>;
type Done<C> = Box<dyn FnOnce(&C, Answer)>;

/// As respostas esperadas, por bilhete. Só a thread da tela mexe aqui, por isso `done` pode
/// guardar controles da janela. `C` é o que a resposta recebe: a janela, no programa.
pub struct Tickets<C> {
    next: Cell<u64>,
    done: RefCell<HashMap<u64, Done<C>>>,
}

impl<C> Default for Tickets<C> {
    fn default() -> Self {
        Self { next: Cell::new(0), done: RefCell::default() }
    }
}

/// As respostas que a janela espera.
pub type Waiting = Tickets<Rc<App>>;

impl<C> Tickets<C> {
    /// Guarda `done` e devolve o bilhete dele.
    fn register<R: Send + 'static>(&self, done: impl FnOnce(&C, R) + 'static) -> u64 {
        let ticket = self.next.get();
        self.next.set(ticket + 1);
        let done: Done<C> = Box::new(move |context, answer| {
            if let Ok(answer) = answer.downcast::<R>() {
                done(context, *answer);
            }
        });
        self.done.borrow_mut().insert(ticket, done);
        ticket
    }

    /// A resposta chegou: entrega a quem esperava, se ainda espera.
    fn deliver(&self, ticket: u64, answer: Answer, context: &C) {
        let done = self.done.borrow_mut().remove(&ticket);
        if let Some(done) = done {
            done(context, answer);
        }
    }

    /// A resposta nunca virá (a thread quebrou): solta o que esperava. Soltar `done` solta o
    /// que ele guarda, e é assim que as marcas de "em andamento" voltam ao que eram.
    fn abandon(&self, ticket: u64) {
        // Fora do empréstimo: o que `done` guarda pode mexer de novo nos bilhetes ao ser solto.
        let done = self.done.borrow_mut().remove(&ticket);
        drop(done);
    }

    #[cfg(test)]
    fn pending(&self) -> usize {
        self.done.borrow().len()
    }
}

/// O bilhete nas mãos da outra thread. Solto sem resposta (a thread quebrou, ou o trabalho foi
/// descartado), avisa a tela de que a resposta não virá.
struct Voucher(Option<u64>);

impl Voucher {
    /// A resposta vai ser dada: o bilhete deixa de ser avisado como perdido.
    fn use_up(mut self) -> Option<u64> {
        self.0.take()
    }
}

impl Drop for Voucher {
    fn drop(&mut self) {
        if let Some(ticket) = self.0 {
            post(move |app| app.waiting.abandon(ticket));
        }
    }
}

impl Waiting {
    /// Guarda `done` e devolve por onde a outra thread responde. Se quem responde for solto sem
    /// responder, `done` é solto na tela e nunca chamado.
    fn expect<R: Send + 'static>(&self, done: impl FnOnce(&Rc<App>, R) + 'static) -> Reply<R> {
        let voucher = Voucher(Some(self.register(done)));
        Box::new(move |answer: R| {
            let answer: Answer = Box::new(answer);
            if let Some(ticket) = voucher.use_up() {
                post(move |app| app.waiting.deliver(ticket, answer, app));
            }
        })
    }
}

/// Roda `work` e entrega o resultado a `answer`. Se `work` quebrar, `answer` é solto sem ser
/// chamado, e `false` diz que foi isso que aconteceu.
fn run_and_answer<R>(work: impl FnOnce() -> R, answer: impl FnOnce(R)) -> bool {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(result) => {
            answer(result);
            true
        }
        Err(_) => {
            drop(answer);
            false
        }
    }
}

/// Faz algo uma vez só: quando se chama [`Release::now`] ou, se isso nunca acontece, quando é
/// solto. Quem tem uma marca de "em andamento" a põe aqui dentro e guarda o `Release` em `done`:
/// `done` volta a marca ao que era (`now`) e, se a thread quebrar, `done` é solto na tela sem rodar
/// e a marca volta do mesmo jeito.
#[must_use = "solto na hora, a marca volta ao que era antes de a resposta chegar"]
pub struct Release(Option<Box<dyn FnOnce()>>);

impl Release {
    pub fn new(release: impl FnOnce() + 'static) -> Self {
        Self(Some(Box::new(release)))
    }

    /// Uma marca do `App`, que volta ao que era na thread da tela.
    pub fn app(reset: fn(&App)) -> Self {
        Self::new(move || {
            if let Some(app) = current() {
                reset(&app);
            }
        })
    }

    /// Desiste: não faz nada, nem agora nem ao ser solto. Para quando outro cuida da marca.
    pub fn cancel(mut self) {
        self.0 = None;
    }

    /// Faz agora o que estava guardado.
    pub fn now(mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

impl App {
    /// Roda `work` numa thread nova e entrega o resultado a `done`, na tela.
    ///
    /// Se `work` quebrar, `done` não é chamado: é solto na tela, e com ele o que guarda (veja
    /// [`Release`]). O aviso do erro é o de `help::crash`, que fala em segundo plano sem fechar.
    pub fn in_background<R: Send + 'static>(
        &self,
        name: &str,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&Rc<App>, R) + 'static,
    ) {
        let answer = self.waiting.expect(done);
        // Sem thread não há resposta; quem pediu segue usando o programa.
        let _ = thread::Builder::new().name(format!("keytune-{name}")).spawn(move || {
            run_and_answer(work, answer);
        });
    }

    pub fn expect<R: Send + 'static>(&self, done: impl FnOnce(&Rc<App>, R) + 'static) -> Reply<R> {
        self.waiting.expect(done)
    }
}

/// Roda `work` numa thread e espera no máximo `limit` por ele. `None` se não acabou a tempo:
/// a thread fica para trás e morre com o programa. Para o que não pode prender a saída.
pub fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = channel();
    let spawned = thread::Builder::new().name("keytune-limite".into()).spawn(move || {
        let _ = sender.send(work());
    });
    spawned.ok()?;
    receiver.recv_timeout(limit).ok()
}

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// Uma thread dona de um recurso, que só é aberto no primeiro pedido.
pub struct Worker<T> {
    jobs: Sender<Job<T>>,
    thread: Option<thread::JoinHandle<()>>,
    /// Fecha quando a thread termina, de qualquer jeito.
    ended: std::sync::mpsc::Receiver<()>,
}

impl<T: 'static> Worker<T> {
    pub fn start(name: &str, open: impl FnOnce() -> T + Send + 'static) -> Option<Self> {
        let (jobs, inbox) = channel::<Job<T>>();
        let (alive, ended) = channel::<()>();
        let thread = thread::Builder::new().name(format!("keytune-{name}")).spawn(move || {
            let _alive = alive;
            let Ok(first) = inbox.recv() else { return };
            let mut resource = open();
            // Um pedido que quebra não derruba a thread: os seguintes ainda são atendidos.
            let mut attend = |job: Job<T>| {
                let _ = catch_unwind(AssertUnwindSafe(|| job(&mut resource)));
            };
            attend(first);
            for job in inbox {
                attend(job);
            }
        });
        Some(Self { jobs, thread: Some(thread.ok()?), ended })
    }

    pub fn run(&self, job: impl FnOnce(&mut T) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    /// Termina o que já foi pedido e fecha o recurso, esperando no máximo `limit`. `false` se o
    /// pedido em curso não acabou a tempo: a thread fica para trás e morre com o programa.
    pub fn finish_within(self, limit: Duration) -> bool {
        let Self { jobs, thread, ended } = self;
        drop(jobs);
        // Ninguém manda nada por este canal: só o fechar dele, quando a thread termina, acorda.
        let finished = matches!(ended.recv_timeout(limit), Err(RecvTimeoutError::Disconnected));
        if finished && let Some(thread) = thread {
            let _ = thread.join();
        }
        finished
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    /// Marca no contador quando é solto, como o que um `done` guarda.
    struct Dropped(Rc<Cell<u32>>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn an_answer_reaches_the_one_that_waited() {
        let tickets = Tickets::<()>::default();
        let got = Rc::new(Cell::new(0));
        let first = tickets.register({
            let got = got.clone();
            move |_: &(), value: i32| got.set(value)
        });
        let second = tickets.register(|_: &(), _: i32| panic!("não era o dele"));
        tickets.deliver(first, Box::new(7), &());
        assert_eq!(got.get(), 7);
        assert_eq!(tickets.pending(), 1);
        // Um bilhete só vale uma vez.
        tickets.deliver(first, Box::new(9), &());
        assert_eq!(got.get(), 7);
        tickets.abandon(second);
        assert_eq!(tickets.pending(), 0);
    }

    #[test]
    fn an_abandoned_ticket_lets_go_of_what_it_kept_without_calling_it() {
        let tickets = Tickets::<()>::default();
        let dropped = Rc::new(Cell::new(0));
        let called = Rc::new(Cell::new(false));
        let guard = Dropped(dropped.clone());
        let ticket = tickets.register({
            let called = called.clone();
            move |_: &(), _: i32| {
                let _guard = &guard;
                called.set(true);
            }
        });
        tickets.abandon(ticket);
        assert_eq!(dropped.get(), 1);
        assert!(!called.get());
        // A resposta que chega depois não encontra ninguém.
        tickets.deliver(ticket, Box::new(1), &());
        assert!(!called.get());
    }

    #[test]
    fn what_done_keeps_is_let_go_after_it_ran_too() {
        let tickets = Tickets::<()>::default();
        let dropped = Rc::new(Cell::new(0));
        let guard = Dropped(dropped.clone());
        let ticket = tickets.register(move |_: &(), _: i32| {
            let _guard = &guard;
        });
        tickets.deliver(ticket, Box::new(1), &());
        assert_eq!(dropped.get(), 1);
    }

    #[test]
    fn a_work_that_panics_never_answers() {
        let answered = Cell::new(false);
        let let_go = Rc::new(Cell::new(0));
        let guard = Dropped(let_go.clone());
        let answer = move |_: i32| {
            let _guard = &guard;
            answered.set(true);
        };
        // O pânico é de propósito: o aviso dele vai para o terminal do teste.
        let ran = run_and_answer(|| -> i32 { panic!("o trabalho quebrou") }, answer);
        assert!(!ran);
        // Quem esperava foi solto, e com ele o que guardava.
        assert_eq!(let_go.get(), 1);
    }

    #[test]
    fn a_work_that_finishes_answers_once() {
        let got = Cell::new(0);
        assert!(run_and_answer(|| 41 + 1, |value| got.set(value)));
        assert_eq!(got.get(), 42);
    }

    #[test]
    fn a_release_runs_when_let_go_and_only_once() {
        let count = Rc::new(Cell::new(0));
        let release = |count: &Rc<Cell<u32>>| {
            let count = count.clone();
            Release::new(move || count.set(count.get() + 1))
        };
        let (left, used) = (release(&count), release(&count));
        assert_eq!(count.get(), 0);
        drop(left);
        assert_eq!(count.get(), 1);
        // Feito na hora, não se repete ao ser solto.
        used.now();
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn a_release_kept_by_done_runs_even_if_done_never_does() {
        let tickets = Tickets::<()>::default();
        let busy = Rc::new(Cell::new(true));
        let release = Release::new({
            let busy = busy.clone();
            move || busy.set(false)
        });
        let ticket = tickets.register(move |_: &(), _: i32| {
            let _release = release;
        });
        assert!(busy.get());
        tickets.abandon(ticket);
        assert!(!busy.get());
    }

    #[test]
    fn a_job_that_panics_does_not_stop_the_next_ones() {
        let worker = Worker::start("teste", || 0_u32).unwrap();
        let total = Arc::new(AtomicUsize::new(0));
        worker.run(|_| panic!("um pedido quebrou"));
        let seen = total.clone();
        worker.run(move |_| {
            seen.fetch_add(5, Ordering::SeqCst);
        });
        assert!(worker.finish_within(Duration::from_secs(5)));
        assert_eq!(total.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn finishing_waits_for_what_was_asked_but_not_for_ever() {
        let worker = Worker::start("teste", || ()).unwrap();
        let finished = Arc::new(AtomicBool::new(false));
        let flag = finished.clone();
        worker.run(move |_| {
            thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::SeqCst);
        });
        assert!(worker.finish_within(Duration::from_secs(5)));
        assert!(finished.load(Ordering::SeqCst));

        let stuck = Worker::start("teste", || ()).unwrap();
        let release = Arc::new(AtomicBool::new(false));
        let hold = release.clone();
        stuck.run(move |_| {
            while !hold.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
            }
        });
        let start = Instant::now();
        assert!(!stuck.finish_within(Duration::from_millis(100)));
        assert!(start.elapsed() < Duration::from_secs(2));
        release.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_slow_job_is_given_up_on_and_a_quick_one_is_waited_for() {
        assert_eq!(within(Duration::from_secs(5), || 7), Some(7));
        let start = Instant::now();
        let slow = within(Duration::from_millis(50), || thread::sleep(Duration::from_millis(600)));
        assert_eq!(slow, None);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_resource_that_was_never_opened_finishes_at_once() {
        let worker = Worker::start("teste", || -> () { panic!("não devia abrir") }).unwrap();
        assert!(worker.finish_within(Duration::from_secs(1)));
    }
}
