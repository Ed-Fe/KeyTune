//! Idiomas das rádios: junta as grafias do diretório num idioma só
//! (`radio/languages.py` do Python).
//!
//! No Radio Browser o idioma é texto livre, escrito por quem cadastrou a rádio.
//! O mesmo idioma aparece como "portuguese", "brazilian portuguese", "português",
//! "pt-br" e até como o nome de um país ("brasil"). Aqui cada grafia vira um código
//! de idioma (ISO 639) e cada código, um nome legível no idioma da interface. O que
//! não dá para reconhecer fica como o diretório escreveu, num grupo próprio.

use keytune_core::i18n::tr;
use keytune_core::text::normalize_search_text;
use serde_json::Value;

/// O nome de cada idioma reconhecido, como no catálogo do Python.
const TITLES: &[(&str, &str)] = &[
    ("af", "Africâner"),
    ("am", "Amárico"),
    ("ar", "Árabe"),
    ("az", "Azerbaijano"),
    ("be", "Bielorrusso"),
    ("bg", "Búlgaro"),
    ("bn", "Bengali"),
    ("bs", "Bósnio"),
    ("ca", "Catalão"),
    ("cs", "Tcheco"),
    ("cy", "Galês"),
    ("da", "Dinamarquês"),
    ("de", "Alemão"),
    ("el", "Grego"),
    ("en", "Inglês"),
    ("eo", "Esperanto"),
    ("es", "Espanhol"),
    ("et", "Estoniano"),
    ("eu", "Basco"),
    ("fa", "Persa"),
    ("fi", "Finlandês"),
    ("fil", "Filipino"),
    ("fr", "Francês"),
    ("fy", "Frísio"),
    ("ga", "Irlandês"),
    ("gl", "Galego"),
    ("gn", "Guarani"),
    ("gsw", "Alemão suíço"),
    ("he", "Hebraico"),
    ("hi", "Hindi"),
    ("hr", "Croata"),
    ("ht", "Crioulo haitiano"),
    ("hu", "Húngaro"),
    ("hy", "Armênio"),
    ("id", "Indonésio"),
    ("is", "Islandês"),
    ("it", "Italiano"),
    ("ja", "Japonês"),
    ("ka", "Georgiano"),
    ("kk", "Cazaque"),
    ("km", "Khmer"),
    ("ko", "Coreano"),
    ("ku", "Curdo"),
    ("la", "Latim"),
    ("lb", "Luxemburguês"),
    ("lt", "Lituano"),
    ("lv", "Letão"),
    ("mk", "Macedônio"),
    ("ml", "Malaiala"),
    ("mn", "Mongol"),
    ("mr", "Marati"),
    ("ms", "Malaio"),
    ("mt", "Maltês"),
    ("nds", "Baixo-alemão"),
    ("ne", "Nepalês"),
    ("nl", "Holandês"),
    ("no", "Norueguês"),
    ("oc", "Occitano"),
    ("pa", "Punjabi"),
    ("pl", "Polonês"),
    ("ps", "Pashto"),
    ("pt", "Português"),
    ("qu", "Quíchua"),
    ("ro", "Romeno"),
    ("ru", "Russo"),
    ("si", "Cingalês"),
    ("sk", "Eslovaco"),
    ("sl", "Esloveno"),
    ("so", "Somali"),
    ("sq", "Albanês"),
    ("sr", "Sérvio"),
    ("sv", "Sueco"),
    ("sw", "Suaíli"),
    ("ta", "Tâmil"),
    ("te", "Telugo"),
    ("th", "Tailandês"),
    ("tr", "Turco"),
    ("uk", "Ucraniano"),
    ("ur", "Urdu"),
    ("uz", "Uzbeque"),
    ("vi", "Vietnamita"),
    ("yue", "Cantonês"),
    ("zh", "Chinês"),
];

/// As palavras (sem acento e em minúsculas) que o diretório usa para cada idioma.
const WORDS: &[(&str, &[&str])] = &[
    ("af", &["afrikaans", "africaner", "afrikaner"]),
    ("am", &["amharic", "amarico"]),
    ("ar", &["arabic", "arabe", "arab", "arabi", "arabish"]),
    ("az", &["azerbaijani", "azeri", "azerbaijano", "azerbaycan"]),
    ("be", &["belarusian", "byelorussian", "bielorrusso"]),
    ("bg", &["bulgarian", "bulgaro", "balgarski"]),
    ("bn", &["bengali", "bangla"]),
    ("bs", &["bosnian", "bosnio", "bosanski"]),
    ("ca", &["catalan", "catala", "catalao", "valencian"]),
    ("cs", &["czech", "cestina", "tcheco", "checo"]),
    ("cy", &["welsh", "cymraeg", "gales"]),
    ("da", &["danish", "dansk", "dinamarques"]),
    ("de", &["german", "deutsch", "alemao", "aleman"]),
    ("el", &["greek", "ellinika", "grego", "griego"]),
    ("en", &["english", "ingles", "inglese", "englisch", "anglais", "eng", "engish", "englsh"]),
    ("eo", &["esperanto"]),
    ("es", &["spanish", "espanol", "espanhol", "castellano", "castilian", "castelhano", "spansk"]),
    ("et", &["estonian", "eesti", "estoniano"]),
    ("eu", &["basque", "euskara", "euskera", "basco", "vasco"]),
    ("fa", &["persian", "farsi", "persa", "dari"]),
    ("fi", &["finnish", "suomi", "finlandes"]),
    ("fil", &["filipino", "tagalog", "pilipino"]),
    ("fr", &["french", "francais", "frances", "francese", "franzosisch"]),
    ("fy", &["frisian", "frysk", "frisio"]),
    ("ga", &["irish", "gaeilge", "irlandes"]),
    ("gl", &["galician", "galego", "gallego"]),
    ("gn", &["guarani"]),
    ("gsw", &["schweizerdeutsch"]),
    ("he", &["hebrew", "ivrit", "hebraico", "hebreo"]),
    ("hi", &["hindi"]),
    ("hr", &["croatian", "hrvatski", "croata"]),
    ("ht", &["haitian", "kreyol"]),
    ("hu", &["hungarian", "magyar", "hungaro"]),
    ("hy", &["armenian", "armenio", "hayeren"]),
    ("id", &["indonesian", "indonesio"]),
    ("is", &["icelandic", "islenska", "islandes"]),
    ("it", &["italian", "italiano", "italiana"]),
    ("ja", &["japanese", "nihongo", "japones"]),
    ("ka", &["georgian", "georgiano", "kartuli"]),
    ("kk", &["kazakh", "cazaque"]),
    ("km", &["khmer", "cambodian"]),
    ("ko", &["korean", "coreano", "hangul"]),
    ("ku", &["kurdish", "kurdi", "curdo", "kurmanji", "sorani"]),
    ("la", &["latim"]),
    ("lb", &["luxembourgish", "letzebuergesch", "luxemburgues"]),
    ("lt", &["lithuanian", "lietuviu", "lituano"]),
    ("lv", &["latvian", "latviesu", "letao"]),
    ("mk", &["macedonian", "makedonski", "macedonio"]),
    ("ml", &["malayalam"]),
    ("mn", &["mongolian", "mongol"]),
    ("mr", &["marathi"]),
    ("ms", &["malay", "melayu", "malaio"]),
    ("mt", &["maltese", "malti", "maltes"]),
    ("nds", &["plattdeutsch", "plattdutsch"]),
    ("ne", &["nepali", "nepales"]),
    ("nl", &["dutch", "nederlands", "holandes", "flemish", "vlaams", "neerlandes"]),
    ("no", &["norwegian", "norsk", "noruegues", "bokmal", "nynorsk"]),
    ("oc", &["occitan", "occitano"]),
    ("pa", &["punjabi", "panjabi"]),
    ("pl", &["polish", "polski", "polones", "polaco"]),
    ("ps", &["pashto", "pushto"]),
    ("pt", &["portuguese", "portugues", "portugese", "portuguesa"]),
    ("qu", &["quechua", "quichua"]),
    ("ro", &["romanian", "romana", "romeno", "rumano", "moldovan"]),
    ("ru", &["russian", "russkiy", "russo", "ruso", "russkij"]),
    ("si", &["sinhala", "sinhalese"]),
    ("sk", &["slovak", "slovencina", "eslovaco"]),
    ("sl", &["slovenian", "slovene", "slovenscina", "esloveno"]),
    ("so", &["somali"]),
    ("sq", &["albanian", "shqip", "albanes"]),
    ("sr", &["serbian", "srpski", "servio"]),
    ("sv", &["swedish", "svenska", "sueco"]),
    ("sw", &["swahili", "kiswahili", "suaili"]),
    ("ta", &["tamil"]),
    ("te", &["telugu"]),
    ("th", &["thai", "tailandes"]),
    ("tr", &["turkish", "turkce", "turco"]),
    ("uk", &["ukrainian", "ukrainska", "ucraniano"]),
    ("ur", &["urdu"]),
    ("uz", &["uzbek", "uzbeque"]),
    ("vi", &["vietnamese", "vietnamita"]),
    ("yue", &["cantonese", "cantones"]),
    ("zh", &["chinese", "mandarin", "chines", "putonghua", "zhongwen"]),
];

/// Grafias de duas palavras que não se resolvem palavra por palavra.
const PHRASES: &[(&str, &str)] = &[
    ("swiss german", "gsw"),
    ("low german", "nds"),
    ("schweizer deutsch", "gsw"),
    ("latin language", "la"),
    ("classical latin", "la"),
];

/// Países e gentílicos que o diretório às vezes põe no lugar do idioma.
const PLACES: &[(&str, &str)] = &[
    ("brazilian", "pt"),
    ("brasileiro", "pt"),
    ("brasileira", "pt"),
    ("brasil", "pt"),
    ("brazil", "pt"),
    ("portugal", "pt"),
    ("indonesia", "id"),
    ("kazakhstan", "kk"),
];

/// Códigos que o diretório usa sozinhos e que não são o de duas letras.
const CODE_ALIASES: &[(&str, &str)] = &[
    ("fil", "fil"),
    ("gsw", "gsw"),
    ("nds", "nds"),
    ("yue", "yue"),
    ("iw", "he"),
    ("in", "id"),
    ("nb", "no"),
    ("nn", "no"),
    ("tl", "fil"),
    ("eng", "en"),
    ("por", "pt"),
    ("spa", "es"),
    ("fra", "fr"),
    ("fre", "fr"),
    ("deu", "de"),
    ("ger", "de"),
    ("ita", "it"),
    ("rus", "ru"),
    ("ara", "ar"),
    ("zho", "zh"),
    ("chi", "zh"),
    ("jpn", "ja"),
    ("nld", "nl"),
    ("dut", "nl"),
    ("pol", "pl"),
    ("tur", "tr"),
    ("ell", "el"),
    ("gre", "el"),
];

/// Uma grafia do idioma no diretório e quantas rádios a usam.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    pub stations: i64,
}

/// Um idioma da lista: o nome legível e todas as grafias que o diretório usa para ele.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageGroup {
    pub key: String,
    pub title: String,
    pub variants: Vec<Variant>,
}

impl LanguageGroup {
    /// Uma rádio com duas grafias do mesmo idioma conta duas vezes; é uma estimativa.
    pub fn stations(&self) -> i64 {
        self.variants.iter().map(|variant| variant.stations).sum()
    }

    pub fn is_estimate(&self) -> bool {
        self.variants.len() > 1
    }
}

/// Sem acentos, em minúsculas e com espaços simples.
fn plain(text: &str) -> String {
    normalize_search_text(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn known_code(code: &str) -> Option<&'static str> {
    let code = CODE_ALIASES.iter().find(|(alias, _)| *alias == code).map_or(code, |(_, real)| *real);
    WORDS.iter().map(|(known, _)| *known).find(|known| *known == code)
}

/// O código sozinho: duas ou três letras, com uma região opcional ("pt", "pt-br", "por").
fn code_in(name: &str) -> Option<&str> {
    let (code, region) = match name.split_once(['-', '_']) {
        Some((code, region)) => (code, Some(region)),
        None => (name, None),
    };
    let letters = (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase());
    let region_ok = region.is_none_or(|region| {
        (2..=4).contains(&region.len()) && region.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    });
    (letters && region_ok).then_some(code)
}

/// A palavra de um idioma. Se duas listas têm a mesma palavra, vale a última.
fn language_of_word(word: &str) -> Option<&'static str> {
    WORDS.iter().rev().find(|(_, words)| words.contains(&word)).map(|(code, _)| *code)
}

fn push_new(codes: &mut Vec<&'static str>, code: &'static str) {
    if !codes.contains(&code) {
        codes.push(code);
    }
}

/// Os idiomas que a grafia `name` nomeia, na ordem em que aparecem.
///
/// Uma grafia como "portuguese/english" nomeia dois. Sem nenhum reconhecido,
/// vale o `iso_639` que o diretório deu, se ele for conhecido; senão, nada.
pub fn language_codes_for(name: &str, iso_639: &str) -> Vec<&'static str> {
    let mut name = plain(name);
    if let Some(code) = code_in(&name).and_then(known_code) {
        return vec![code];
    }
    let mut codes = Vec::new();
    for (phrase, code) in PHRASES {
        if name.contains(phrase) {
            // As palavras da expressão não contam de novo: "swiss german" não é alemão também.
            name = name.replace(phrase, " ");
            push_new(&mut codes, code);
        }
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_ascii_lowercase()).collect();
    for word in &words {
        if let Some(code) = language_of_word(word) {
            push_new(&mut codes, code);
        }
    }
    if codes.is_empty() {
        for word in &words {
            if let Some((_, code)) = PLACES.iter().find(|(place, _)| place == word) {
                push_new(&mut codes, code);
            }
        }
    }
    if codes.is_empty() {
        codes.extend(known_code(&plain(iso_639)));
    }
    codes
}

/// O nome do idioma no idioma da interface; vazio se o código não é conhecido.
pub fn language_title(code: &str) -> String {
    TITLES.iter().find(|(known, _)| *known == code).map(|(_, title)| tr(title)).unwrap_or_default()
}

fn unknown_title(name: &str) -> String {
    let text = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Junta as entradas de `/json/languages` num grupo por idioma.
///
/// Cada entrada tem `name`, `iso_639` e `stationcount`. A grafia que nomeia dois
/// idiomas entra nos dois. Os grupos saem do que tem mais rádios para o que tem
/// menos; no empate, em ordem alfabética.
pub fn group_languages(entries: &[Value]) -> Vec<LanguageGroup> {
    let mut groups: Vec<(String, String, Vec<Variant>)> = Vec::new();
    let mut add = |key: String, title: String, variant: &Variant| {
        let Some(group) = groups.iter_mut().find(|(known, ..)| *known == key) else {
            groups.push((key, title, vec![variant.clone()]));
            return;
        };
        if !group.2.iter().any(|known| known.name == variant.name) {
            group.2.push(variant.clone());
        }
    };
    for entry in entries {
        // O nome vai como veio (sem as pontas) para a busca exata do diretório;
        // espaços repetidos no meio fariam a busca não achar nada.
        let name = entry.get("name").and_then(Value::as_str).unwrap_or_default().trim();
        if name.is_empty() {
            continue;
        }
        let count = entry.get("stationcount").and_then(Value::as_i64).unwrap_or(0).max(0);
        let variant = Variant { name: name.to_owned(), stations: count };
        let iso = entry.get("iso_639").and_then(Value::as_str).unwrap_or_default();
        let codes = language_codes_for(name, iso);
        if codes.is_empty() {
            add(format!("name:{}", plain(name)), unknown_title(name), &variant);
        }
        for code in codes {
            add(format!("code:{code}"), language_title(code), &variant);
        }
    }
    let mut result: Vec<LanguageGroup> = groups
        .into_iter()
        .map(|(key, title, mut variants)| {
            variants.sort_by_cached_key(|variant| (-variant.stations, plain(&variant.name)));
            LanguageGroup { key, title, variants }
        })
        .collect();
    result.sort_by_cached_key(|group| (-group.stations(), plain(&group.title)));
    result
}

/// O campo de idioma de uma rádio ("brazilian portuguese,english") com nomes legíveis.
pub fn describe_station_languages(language_text: &str) -> String {
    let mut titles: Vec<String> = Vec::new();
    for part in language_text.split(',') {
        let part = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if part.is_empty() {
            continue;
        }
        let codes = language_codes_for(&part, "");
        let found: Vec<String> =
            if codes.is_empty() { vec![unknown_title(&part)] } else { codes.into_iter().map(language_title).collect() };
        for title in found {
            if !title.is_empty() && !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    titles.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spellings_of_portuguese_become_one_language() {
        let names = [
            "portuguese",
            "brazilian portuguese",
            "Português",
            "portugues",
            "português do brasil",
            "portuguese (brazil)",
            "pt",
            "pt-br",
            "PT_BR",
            "por",
            "brasil",
            "portugese",
        ];
        for name in names {
            assert_eq!(language_codes_for(name, ""), ["pt"], "{name}");
        }
    }

    #[test]
    fn a_spelling_with_two_languages_names_both() {
        assert_eq!(language_codes_for("portuguese/english", ""), ["pt", "en"]);
    }

    #[test]
    fn a_phrase_is_not_read_word_by_word() {
        assert_eq!(language_codes_for("swiss german", ""), ["gsw"]);
    }

    #[test]
    fn latin_american_spanish_is_spanish_not_latin() {
        assert_eq!(language_codes_for("latin american spanish", ""), ["es"]);
        // "latin" sozinho é mais gênero musical que idioma; o latim vem escrito por extenso.
        assert!(language_codes_for("latin", "").is_empty());
        assert_eq!(language_codes_for("latin language", ""), ["la"]);
        assert_eq!(language_codes_for("latim", ""), ["la"]);
    }

    #[test]
    fn a_spelling_keeps_its_own_spaces_for_the_search() {
        let groups = group_languages(&[json!({"name": " brazilian  portuguese ", "stationcount": 4})]);
        assert_eq!(groups[0].variants[0].name, "brazilian  portuguese");
    }

    #[test]
    fn short_words_inside_a_name_are_not_taken_as_codes() {
        assert!(language_codes_for("musica de radio", "").is_empty());
    }

    #[test]
    fn the_directory_code_is_the_fallback() {
        assert_eq!(language_codes_for("lingua nossa", "pt"), ["pt"]);
        assert!(language_codes_for("klingon", "tlh").is_empty());
    }

    #[test]
    fn groups_join_variants_and_sum_their_stations() {
        let groups = group_languages(&[
            json!({"name": "english", "iso_639": "en", "stationcount": 50}),
            json!({"name": "portuguese", "iso_639": "pt", "stationcount": 30}),
            json!({"name": "brazilian portuguese", "iso_639": null, "stationcount": 25}),
            json!({"name": "português", "stationcount": 3}),
            json!({"name": "klingon", "stationcount": 2}),
            json!({"name": "", "stationcount": 9}),
            json!("lixo"),
        ]);
        let titles: Vec<&str> = groups.iter().map(|group| group.title.as_str()).collect();
        assert_eq!(titles, ["Português", "Inglês", "Klingon"]);
        assert_eq!(groups[0].stations(), 58);
        assert!(groups[0].is_estimate());
        let names: Vec<&str> = groups[0].variants.iter().map(|variant| variant.name.as_str()).collect();
        assert_eq!(names, ["portuguese", "brazilian portuguese", "português"]);
    }

    #[test]
    fn a_two_language_spelling_goes_to_both_groups() {
        let groups = group_languages(&[
            json!({"name": "spanish", "stationcount": 5}),
            json!({"name": "english", "stationcount": 4}),
            json!({"name": "english/spanish", "stationcount": 1}),
        ]);
        let names = |title: &str| -> Vec<String> {
            let group = groups.iter().find(|group| group.title == title).unwrap();
            group.variants.iter().map(|variant| variant.name.clone()).collect()
        };
        assert_eq!(names("Espanhol"), ["spanish", "english/spanish"]);
        assert_eq!(names("Inglês"), ["english", "english/spanish"]);
    }

    #[test]
    fn station_language_is_described_with_readable_names() {
        let text = describe_station_languages("brazilian portuguese,english,portuguese,klingon");
        assert_eq!(text, "Português, Inglês, Klingon");
        assert_eq!(describe_station_languages(""), "");
    }
}
