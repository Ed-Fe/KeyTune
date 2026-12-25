//! Toca arquivos de verdade no MPV do sistema, com uma saída de som muda.
//!
//! Sem o MPV instalado os testes passam sem conferir nada, a não ser que
//! `KEYTUNE_REQUIRE_MPV` esteja definida (é o caso da automação).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use std::sync::Arc;

use keytune_audio::{
    Deck, DeckEvent, DeviceChange, Event, Media, Mix, MixLevels, Mpv, Player, PlayerOptions, State, find_library,
};

const RATE: u32 = 8000;

/// Um WAV mono com um tom, ou silêncio onde `sound` diz que não há.
fn write_wav(path: &Path, seconds: f64, sound: impl Fn(f64) -> bool) {
    let samples = (seconds * f64::from(RATE)) as u32;
    let mut data = Vec::new();
    data.extend(b"RIFF");
    data.extend((36 + samples * 2).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend(1u16.to_le_bytes());
    data.extend(1u16.to_le_bytes());
    data.extend(RATE.to_le_bytes());
    data.extend((RATE * 2).to_le_bytes());
    data.extend(2u16.to_le_bytes());
    data.extend(16u16.to_le_bytes());
    data.extend(b"data");
    data.extend((samples * 2).to_le_bytes());
    for index in 0..samples {
        let time = f64::from(index) / f64::from(RATE);
        let value = if sound(time) { (time * 440.0 * std::f64::consts::TAU).sin() * 12000.0 } else { 0.0 };
        data.extend((value as i16).to_le_bytes());
    }
    std::fs::write(path, data).unwrap();
}

struct Bench {
    player: Player,
    events: Receiver<Event>,
    folder: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn bench(name: &str) -> Option<Bench> {
    let folders: Vec<PathBuf> = std::env::var_os("KEYTUNE_MPV_DIR").map(PathBuf::from).into_iter().collect();
    let library = find_library(&folders);
    let mpv = match Mpv::open(library.as_deref()) {
        Ok(mpv) => mpv,
        Err(error) => {
            assert!(std::env::var_os("KEYTUNE_REQUIRE_MPV").is_none(), "MPV indisponível: {error}");
            return None;
        }
    };
    let folder = std::env::temp_dir().join(format!("keytune-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (sender, events) = channel();
    let (ready, started) = channel();
    let options = PlayerOptions { output_device: "null".into(), ..Default::default() };
    let player = Player::spawn(
        move || Ok(mpv),
        options,
        move |result| ready.send(result).unwrap(),
        move |event| {
            let _ = sender.send(event);
        },
    );
    started.recv_timeout(Duration::from_secs(20)).unwrap().unwrap();
    Some(Bench { player, events, folder })
}

impl Bench {
    fn wav(&self, name: &str, seconds: f64) -> String {
        let path = self.folder.join(name);
        write_wav(&path, seconds, |_| true);
        path.to_string_lossy().into_owned()
    }

    fn wait(&self, wanted: impl Fn(&Event) -> bool) -> Event {
        let limit = Instant::now() + Duration::from_secs(15);
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            let event = self.events.recv_timeout(left).expect("o evento esperado não chegou");
            if wanted(&event) {
                return event;
            }
        }
    }

    /// Pergunta pelo cache até o MPV dizer que a mídia toda está nele.
    fn until_cached(&self) {
        let limit = Instant::now() + Duration::from_secs(15);
        loop {
            self.player.probe_cache();
            std::thread::sleep(Duration::from_millis(100));
            if self.player.state().fully_cached {
                return;
            }
            assert!(Instant::now() < limit, "o cache nunca ficou completo");
        }
    }

    fn until(&self, wanted: impl Fn(&State) -> bool) -> State {
        let limit = Instant::now() + Duration::from_secs(15);
        loop {
            let state = self.player.state();
            if wanted(&state) {
                return state;
            }
            assert!(Instant::now() < limit, "estado parado em {state:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Serve `body` por HTTP em 127.0.0.1, com suporte a `Range`, até o programa acabar.
fn serve(body: Vec<u8>) -> String {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/a.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let body = body.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut stream = stream;
                let (mut head, mut range) = (String::new(), None);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    if head.is_empty() {
                        head = line.clone();
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("range: bytes=") {
                        range = value.trim().split_once('-').map(|(from, _)| from.parse::<usize>().unwrap_or(0));
                    }
                }
                let total = body.len();
                let from = range.unwrap_or(0).min(total);
                let chunk = &body[from..];
                let status = if range.is_some() { "206 Partial Content" } else { "200 OK" };
                let mut header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n",
                    chunk.len()
                );
                if range.is_some() {
                    header += &format!("Content-Range: bytes {from}-{}/{total}\r\n", total - 1);
                }
                let _ = stream.write_all(format!("{header}\r\n").as_bytes());
                if !head.starts_with("HEAD") {
                    let _ = stream.write_all(chunk);
                }
            });
        }
    });
    address
}

#[test]
fn a_streamed_track_reports_when_it_is_fully_cached() {
    let Some(bench) = bench("cache-rede") else { return };
    let url = serve(std::fs::read(bench.wav("web.wav", 5.0)).unwrap());
    let load = bench.player.load(Media::new(url), 0, false);
    // Antes da primeira pergunta ninguém sabe: a resposta é "não".
    assert!(!bench.player.state().fully_cached);
    bench.wait(|event| *event == Event::Loaded { load });
    // Com a faixa pequena toda baixada, o cache tem o começo e o fim dela.
    bench.until_cached();
    // Outra mídia começa sem a resposta da anterior.
    let next = bench.player.load(Media::new(bench.wav("b.wav", 1.0)), 0, true);
    assert!(!bench.player.state().fully_cached, "a resposta da faixa anterior não vale para a nova");
    bench.wait(|event| *event == Event::Loaded { load: next });
}

#[test]
fn a_local_file_is_never_reported_as_fully_cached() {
    let Some(bench) = bench("cache-local") else { return };
    let load = bench.player.load(Media::new(bench.wav("a.wav", 3.0)), 0, false);
    bench.wait(|event| *event == Event::Loaded { load });
    std::thread::sleep(Duration::from_millis(600));
    for _ in 0..3 {
        bench.player.probe_cache();
        std::thread::sleep(Duration::from_millis(150));
        // O MPV não guarda o começo de um arquivo local depois de tocá-lo.
        assert!(!bench.player.state().fully_cached);
    }
}

#[test]
fn plays_to_the_end_once() {
    let Some(bench) = bench("fim") else { return };
    let load = bench.player.load(Media::new(bench.wav("a.wav", 0.6)), 0, false);
    bench.wait(|event| *event == Event::Loaded { load });
    assert_eq!(bench.player.state().duration_ms, Some(600));
    bench.wait(|event| *event == Event::Ended { load });
    std::thread::sleep(Duration::from_millis(200));
    assert!(!bench.events.try_iter().any(|event| matches!(event, Event::Ended { .. })), "o fim saiu duas vezes");
}

#[test]
fn next_track_after_the_end_is_not_ended_by_the_old_one() {
    let Some(bench) = bench("troca") else { return };
    let first = bench.player.load(Media::new(bench.wav("a.wav", 0.3)), 0, false);
    bench.wait(|event| *event == Event::Ended { load: first });
    let second = bench.player.load(Media::new(bench.wav("b.wav", 0.8)), 0, false);
    let next = bench.wait(|event| matches!(event, Event::Loaded { .. } | Event::Ended { .. }));
    assert_eq!(next, Event::Loaded { load: second });
    assert_eq!(bench.player.state().duration_ms, Some(800));
    bench.wait(|event| *event == Event::Ended { load: second });
}

#[test]
fn rapid_changes_keep_only_the_last() {
    let Some(bench) = bench("rapido") else { return };
    let paths: Vec<String> = (0..8).map(|n| bench.wav(&format!("{n}.wav"), 1.0 + f64::from(n) / 10.0)).collect();
    let mut load = 0;
    for path in &paths {
        load = bench.player.load(Media::new(path.clone()), 0, true);
    }
    bench.wait(|event| *event == Event::Loaded { load });
    let state = bench.player.state();
    assert_eq!(state.path.as_deref(), Some(paths[7].as_str()));
    assert_eq!(state.duration_ms, Some(1700));
}

#[test]
fn starts_where_it_stopped_and_seeks() {
    let Some(bench) = bench("posicao") else {
        return;
    };
    let load = bench.player.load(Media::new(bench.wav("a.wav", 10.0)), 4000, true);
    bench.wait(|event| *event == Event::Loaded { load });
    bench.until(|state| state.position_ms.is_some_and(|ms| (3900..4200).contains(&ms)));
    bench.player.seek_by(-2000);
    bench.until(|state| state.position_ms.is_some_and(|ms| (1900..2200).contains(&ms)));
    bench.player.seek_to(7000);
    let state = bench.until(|state| state.position_ms.is_some_and(|ms| (6900..7200).contains(&ms)));
    assert!(state.paused);
    // A próxima começa do zero.
    let load = bench.player.load(Media::new(bench.wav("b.wav", 10.0)), 0, true);
    bench.wait(|event| *event == Event::Loaded { load });
    bench.until(|state| state.position_ms.is_some_and(|ms| ms < 100));
}

#[test]
fn missing_file_reports_the_failure_and_the_next_one_plays() {
    let Some(bench) = bench("falha") else { return };
    let missing = bench.folder.join("nada.mp3").to_string_lossy().into_owned();
    let load = bench.player.load(Media::new(missing), 0, false);
    bench
        .wait(|event| matches!(event, Event::Failed { load: failed, detail } if *failed == load && !detail.is_empty()));
    let load = bench.player.load(Media::new(bench.wav("a.wav", 0.3)), 0, false);
    bench.wait(|event| *event == Event::Ended { load });
}

#[test]
fn repeats_a_section() {
    let Some(bench) = bench("trecho") else { return };
    let load = bench.player.load(Media::new(bench.wav("a.wav", 3.0)), 0, false);
    bench.wait(|event| *event == Event::Loaded { load });
    bench.player.set_ab_loop(Some((200, 500)));
    std::thread::sleep(Duration::from_millis(1500));
    let state = bench.player.state();
    assert_eq!(state.ab_loop, Some((200, 500)));
    assert!(state.position_ms.is_some_and(|ms| ms < 700), "{state:?}");
    bench.player.load(Media::new(bench.wav("b.wav", 1.0)), 0, true);
    assert_eq!(bench.player.state().ab_loop, None);
}

#[test]
fn skips_silence() {
    let Some(bench) = bench("silencio") else {
        return;
    };
    let path = bench.folder.join("pausa.wav");
    write_wav(&path, 9.0, |time| !(1.0..8.0).contains(&time));
    let chain = "@keytune_silence:lavfi=[silencedetect=n=-45dB:d=0.6]";
    bench.player.set_filters(chain.into(), chain.into(), "no");
    let start = Instant::now();
    let load = bench.player.load(Media::new(path.to_string_lossy()), 0, false);
    bench.wait(|event| *event == Event::Ended { load });
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(7), "9 s com 7 s de silêncio levaram {elapsed:?}");
}

/// Um deck com o MPV de verdade, que repassa os avisos dos dois players.
fn real_deck() -> (Deck, Receiver<DeckEvent>) {
    let (sender, events) = channel();
    let folders: Vec<PathBuf> = std::env::var_os("KEYTUNE_MPV_DIR").map(PathBuf::from).into_iter().collect();
    let deck = Deck::new(
        move || Mpv::open(find_library(&folders).as_deref()),
        PlayerOptions { output_device: "null".into(), ..Default::default() },
        move |event| {
            let _ = sender.send(event);
        },
    );
    (deck, events)
}

fn wait_for(events: &Receiver<DeckEvent>, wanted: impl Fn(&DeckEvent) -> bool) {
    let limit = Instant::now() + Duration::from_secs(15);
    loop {
        let left = limit.saturating_duration_since(Instant::now());
        let event = events.recv_timeout(left).expect("o evento esperado não chegou");
        if wanted(&event) {
            return;
        }
    }
}

#[test]
fn a_mix_waiting_for_its_hour_is_still_pending_and_keeps_aging() {
    let Some(bench) = bench("mistura-espera") else { return };
    let (mut deck, events) = real_deck();
    wait_for(&events, |event| *event == DeckEvent::Ready(Ok(())));
    let first = deck.active_slot();
    let load = deck.load(Media::new(bench.wav("a.wav", 6.0)), 0, false);
    wait_for(&events, |event| *event == DeckEvent::Player(first, Event::Loaded { load }));

    // A mistura marcada para daqui a 4 s: a faixa que entra abre bem antes disso.
    let mix = Mix {
        outgoing_start_ms: 4_000,
        outgoing_end_ms: 5_500,
        incoming_start_ms: 0,
        tempo_ratio: 1.0,
        beat_ms: 500.0,
        replaygain: false,
        curve: Arc::new(|_| MixLevels { incoming: 0.0, outgoing: 1.0, incoming_gain_db: 0.0, filters: None }),
    };
    let next = deck.prepare_mix(Media::new(bench.wav("b.wav", 3.0)), mix);
    wait_for(
        &events,
        |event| matches!(event, DeckEvent::Player(slot, Event::Loaded { load }) if *slot != first && *load == next),
    );
    // Abriu, mas a hora não chegou: a passagem segue pedida e a idade dela continua contando,
    // para o tempo limite valer também nessa espera.
    assert_eq!(deck.pending_load(), Some(next));
    assert!(!deck.pending_is_opening(), "já abriu");
    assert!(deck.has_pending_mix());
    assert!(!deck.mix_is_due());
    std::thread::sleep(Duration::from_millis(300));
    assert!(deck.pending_age().is_some_and(|age| age >= Duration::from_millis(300)));
    deck.cancel_pending();
    assert_eq!(deck.pending_age(), None);
}

#[test]
fn a_mix_enters_at_its_start_point_and_never_jumps_afterwards() {
    let Some(bench) = bench("mistura-sem-pulo") else { return };
    let (mut deck, events) = real_deck();
    wait_for(&events, |event| *event == DeckEvent::Ready(Ok(())));
    let first = deck.active_slot();
    let load = deck.load(Media::new(bench.wav("a.wav", 8.0)), 0, false);
    wait_for(&events, |event| *event == DeckEvent::Player(first, Event::Loaded { load }));

    // A faixa que entra começa 20 s adiante (o ponto de entrada do plano) e a mistura dura 1,5 s.
    let mix = Mix {
        outgoing_start_ms: 1_000,
        outgoing_end_ms: 2_500,
        incoming_start_ms: 20_000,
        tempo_ratio: 1.0,
        beat_ms: 500.0,
        replaygain: false,
        curve: Arc::new(|progress| MixLevels {
            incoming: progress,
            outgoing: 1.0 - progress,
            incoming_gain_db: 0.0,
            filters: None,
        }),
    };
    let next = deck.prepare_mix(Media::new(bench.wav("b.wav", 40.0)), mix);
    wait_for(
        &events,
        |event| matches!(event, DeckEvent::Player(slot, Event::Loaded { load }) if *slot != first && *load == next),
    );
    let limit = Instant::now() + Duration::from_secs(10);
    while !deck.mix_is_due() {
        assert!(Instant::now() < limit, "a hora da mistura não chegou");
        std::thread::sleep(Duration::from_millis(10));
    }
    deck.begin_crossfade();
    assert_eq!(deck.active().state().position_ms, Some(20_000), "a faixa nova entra no ponto de entrada");

    // Durante a mistura e bem depois dela a faixa que entra só anda para a frente, no ritmo do relógio.
    let began = Instant::now();
    let mut last = 20_000;
    while began.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(100));
        let Some(position) = deck.active().state().position_ms else { continue };
        let heard = began.elapsed().as_millis() as i64;
        assert!(position >= last, "a faixa voltou de {last} para {position}");
        assert!(position - 20_000 <= heard + 400, "a faixa pulou para {position} aos {heard} ms");
        last = position;
    }
    assert!(last > 22_500, "a faixa que entra deve continuar tocando depois da mistura: {last}");
}

#[test]
fn crossfade_hands_over_to_the_second_player() {
    let Some(bench) = bench("passagem") else { return };
    let (sender, events) = channel();
    let folders: Vec<PathBuf> = std::env::var_os("KEYTUNE_MPV_DIR").map(PathBuf::from).into_iter().collect();
    let mut deck = Deck::new(
        move || Mpv::open(find_library(&folders).as_deref()),
        PlayerOptions { output_device: "null".into(), ..Default::default() },
        move |event| {
            let _ = sender.send(event);
        },
    );
    let wait = |wanted: &dyn Fn(&DeckEvent) -> bool| {
        let limit = Instant::now() + Duration::from_secs(15);
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            let event = events.recv_timeout(left).expect("o evento esperado não chegou");
            if wanted(&event) {
                return;
            }
        }
    };
    wait(&|event| *event == DeckEvent::Ready(Ok(())));
    let first = deck.active_slot();
    let load = deck.load(Media::new(bench.wav("a.wav", 5.0)), 0, false);
    wait(&|event| *event == DeckEvent::Player(first, Event::Loaded { load }));

    let next = deck.prepare_crossfade(Media::new(bench.wav("b.wav", 1.2)), 0, Duration::from_millis(300));
    assert_eq!(deck.active_slot(), first, "a atual segue no comando até a nova abrir");
    // Mexer no volume enquanto ela abre não a descarta.
    deck.set_volume(60.0);
    deck.set_gain(0.5);
    deck.set_gain(1.0);
    assert_eq!(deck.pending_load(), Some(next));
    wait(&|event| matches!(event, DeckEvent::Player(slot, Event::Loaded { load }) if *slot != first && *load == next));
    deck.begin_crossfade();
    let second = deck.active_slot();
    assert_ne!(second, first);
    wait(&|event| *event == DeckEvent::Player(second, Event::Ended { load: next }));
    assert_eq!(deck.active().state().duration_ms, Some(1200));

    // Pausar baixa o som antes; mudar o volume nesse instante não cancela a pausa.
    let load = deck.load(Media::new(bench.wav("c.wav", 5.0)), 0, false);
    wait(&|event| *event == DeckEvent::Player(second, Event::Loaded { load }));
    deck.fade_out(|player| player.set_paused(true));
    deck.set_volume(50.0);
    let limit = Instant::now() + Duration::from_secs(5);
    while !deck.active().state().paused {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
    }

    // O dispositivo preferido não está ligado: usa o padrão, e avisa uma vez só.
    assert_eq!(deck.follow_devices("wasapi/{nenhum}"), DeviceChange::Lost);
    assert_eq!(deck.output_device(), "");
    assert_eq!(deck.follow_devices("wasapi/{nenhum}"), DeviceChange::Same);
    let device = deck.active().state().devices.first().map(|device| device.id.clone());
    if let Some(device) = device {
        assert_eq!(deck.follow_devices(&device), DeviceChange::Restored);
        assert_eq!(deck.output_device(), device);
    }
}
