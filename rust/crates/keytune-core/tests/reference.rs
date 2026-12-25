//! Compara com saídas do KeyTune em Python (`rust/tools/export_reference.py`).

use keytune_core::playlist::{Direction, Playlist, Shuffler};
use keytune_core::settings::Settings;
use keytune_core::shortcuts::{self, Scope};
use keytune_core::sound::{ChainOptions, filter_chain};
use serde_json::{Value, json};

fn data(name: &str) -> Value {
    let path = format!("{}/tests/data/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(&path).expect(&path)).expect(&path)
}

fn array(value: &Value) -> &[Value] {
    value.as_array().expect("lista")
}

#[test]
fn shortcuts_match_python() {
    for case in array(&data("shortcuts")) {
        let input = case["input"].as_str().unwrap();
        let normalized = shortcuts::normalize(input);
        assert_eq!(normalized, case["normalized"], "{input:?}");
        assert_eq!(json!(shortcuts::is_bare(&normalized)), case["bare"], "{input:?}");
        assert_eq!(json!(shortcuts::problem(input, Scope::Local).is_none()), case["ok_local"], "{input:?}");
        assert_eq!(json!(shortcuts::problem(input, Scope::Global).is_none()), case["ok_global"], "{input:?}");
    }
}

#[test]
fn settings_match_python() {
    let data = data("settings");
    assert_eq!(Settings::default().to_value(), data["defaults"]);
    let mut wrong = Vec::new();
    for case in array(&data["cases"]) {
        let actual = Settings::from_value(&case["input"]).to_value();
        for (key, expected) in case["output"].as_object().unwrap() {
            // Diferenças de propósito: o Python grava uma lista posta num campo
            // de texto como "['a']", e trata `false` como o número 0.
            let input = &case["input"][key];
            if input.is_array() || input.is_object() {
                if expected.is_string() || (key == "interface_sounds_disabled" && input.is_object()) {
                    continue;
                }
            } else if input.is_boolean() && key == "youtube_notification_check_minutes" {
                continue;
            }
            if actual[key] != *expected {
                wrong.push(format!("{key} com {}: {} e não {expected}", case["input"][key], actual[key]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn playlist_operations_match_python() {
    let data = data("playlists");
    for (number, case) in array(&data["cases"]).iter().enumerate() {
        let mut playlist = Playlist::from_value(&case["input"]);
        playlist.shuffler = Shuffler::Reverse;
        for (position, step) in array(&case["steps"]).iter().enumerate() {
            let place = format!("caso {number}, passo {position}: {step}");
            let wrap = step["wrap"].as_bool().unwrap_or_default();
            let path = step["path"].as_str().unwrap_or_default();
            let result = match step["op"].as_str().unwrap() {
                "load" => {
                    // A ordem sorteada na leitura é aleatória: refaz com a fixa.
                    playlist = load_reversed(&case["input"]);
                    Value::Null
                }
                "next" => json!(playlist.advance(Direction::Next, wrap)),
                "previous" => json!(playlist.advance(Direction::Previous, wrap)),
                "peek" => json!([playlist.peek(Direction::Next, wrap), playlist.peek(Direction::Previous, wrap)]),
                "select" => {
                    playlist.select(step["index"].as_u64().unwrap() as usize);
                    Value::Null
                }
                "enqueue" => json!(playlist.enqueue(path, None)),
                "append" => {
                    let paths = array(&step["paths"]).iter().map(|p| (p.as_str().unwrap().to_owned(), None));
                    json!(playlist.append(paths))
                }
                "reorder" => {
                    playlist.reorder(array(&step["items"]).iter().map(|p| p.as_str().unwrap().to_owned()).collect());
                    Value::Null
                }
                "failed" => {
                    let forward = step["forward"].as_bool().unwrap();
                    json!(playlist.forget_failed(path, if forward { Direction::Next } else { Direction::Previous }))
                }
                other => panic!("operação desconhecida: {other}"),
            };
            assert_eq!(result, step["result"], "{place}");
            assert_eq!(playlist.debug_order(), step["state"], "{place}");
        }
    }
}

fn load_reversed(input: &Value) -> Playlist {
    Playlist::from_value_with(input, Shuffler::Reverse)
}

#[test]
fn saved_playlists_match_python() {
    for case in array(&data("playlists")["saved"]) {
        let actual = Playlist::from_value(&case["input"]).to_value();
        assert_eq!(actual, case["output"], "{}", case["input"]);
    }
}

/// Quem abre o `session.json` vê as chaves de cada playlist na ordem em que o Python as grava.
#[test]
fn saved_playlists_keep_the_key_order_python_writes() {
    for case in array(&data("playlists")["saved"]) {
        let actual = Playlist::from_value(&case["input"]).to_value();
        let keys = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&actual), keys(&case["output"]), "{}", case["input"]);
    }
}

#[test]
fn sound_filters_match_python() {
    for case in array(&data("sound")) {
        let settings = Settings::from_value(&case["settings"]);
        let options = ChainOptions { preset: Some("custom:x"), ..Default::default() };
        assert_eq!(filter_chain(&settings, &options), case["chain"]);
    }
}

#[test]
fn random_shuffle_plays_everything_once() {
    let items: Vec<String> = (0..50).map(|n| format!("/m/{n}.mp3")).collect();
    let mut playlist = Playlist::new("teste");
    playlist.set_items(items, None, Some(7));
    playlist.set_shuffle(true);
    let mut heard = vec![playlist.current_path().unwrap().to_owned()];
    while let Some(path) = playlist.advance(Direction::Next, false) {
        heard.push(path.to_owned());
    }
    assert_eq!(heard.len(), 50);
    heard.sort();
    heard.dedup();
    assert_eq!(heard.len(), 50);
}
