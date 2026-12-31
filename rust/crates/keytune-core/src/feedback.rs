//! Os "não gostei" da conta do YouTube, no mesmo arquivo da versão em Python
//! (`feedback_store.py`), separados por conta.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::storage::{read_json, write_json};

const FILE_NAME: &str = "youtube_music_feedback.json";
/// Onde fica o que foi marcado antes de se saber de que conta é.
const DEFAULT_ACCOUNT: &str = "__default__";

#[derive(Debug, Default)]
pub struct Feedback {
    path: PathBuf,
    active: String,
    accounts: BTreeMap<String, BTreeSet<String>>,
}

impl Feedback {
    pub fn load(folder: &Path) -> Self {
        let path = folder.join(FILE_NAME);
        let saved = read_json(&path).unwrap_or_default();
        let active = saved["active_account"].as_str().unwrap_or_default().trim().to_owned();
        let accounts = saved["accounts"].as_object().into_iter().flatten().map(|(account, values)| {
            let ids = values["disliked"].as_array().into_iter().flatten().filter_map(Value::as_str);
            (account.clone(), ids.map(str::to_owned).collect())
        });
        Self { accounts: accounts.collect(), path, active }
    }

    fn current(&self) -> &str {
        if self.active.is_empty() { DEFAULT_ACCOUNT } else { &self.active }
    }

    /// Os vídeos que a conta em uso não quer ouvir.
    pub fn disliked(&self) -> impl Iterator<Item = &String> {
        self.accounts.get(self.current()).into_iter().flatten()
    }

    /// Guarda as avaliações vistas: `true` é não gostei, `false` é curtida.
    /// Devolve se algo mudou.
    pub fn record<'a>(&mut self, ratings: impl IntoIterator<Item = (&'a str, bool)>) -> bool {
        let current = self.current().to_owned();
        let disliked = self.accounts.entry(current).or_default();
        let mut changed = false;
        for (id, is_disliked) in ratings {
            changed |= if is_disliked { disliked.insert(id.to_owned()) } else { disliked.remove(id) };
        }
        changed
    }

    /// Passa a valer a lista desta conta. Devolve se algo mudou.
    pub fn set_account(&mut self, account: &str) -> bool {
        if account.is_empty() || account == self.active {
            return false;
        }
        let loose = self.accounts.remove(DEFAULT_ACCOUNT).unwrap_or_default();
        self.accounts.entry(account.to_owned()).or_default().extend(loose);
        self.active = account.to_owned();
        true
    }

    /// A conta foi desconectada: a lista dela fica guardada, mas não vale.
    pub fn clear_account(&mut self) -> bool {
        !std::mem::take(&mut self.active).is_empty()
    }

    pub fn save(&self) -> io::Result<()> {
        let accounts: serde_json::Map<String, Value> =
            self.accounts.iter().map(|(account, ids)| (account.clone(), json!({ "disliked": ids }))).collect();
        write_json(&self.path, &json!({ "version": 1, "active_account": self.active, "accounts": accounts }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disliked(folder: &Path) -> Vec<String> {
        Feedback::load(folder).disliked().cloned().collect()
    }

    #[test]
    fn keeps_the_python_file_and_separates_the_accounts() {
        let folder = tempfile::tempdir().unwrap();
        let python = json!({ "version": 1, "active_account": "handle:@a", "accounts": { "handle:@a": { "disliked": ["um"] } } });
        write_json(&folder.path().join(FILE_NAME), &python).unwrap();

        let mut feedback = Feedback::load(folder.path());
        assert!(feedback.record([("dois", true), ("um", false)]));
        assert!(!feedback.record([("dois", true)]));
        feedback.save().unwrap();
        assert_eq!(disliked(folder.path()), ["dois"]);

        assert!(feedback.set_account("handle:@b"));
        assert_eq!(feedback.disliked().count(), 0);
        assert!(feedback.clear_account());
        feedback.record([("solto", true)]);
        assert!(feedback.set_account("handle:@a"));
        assert_eq!(feedback.disliked().collect::<Vec<_>>(), ["dois", "solto"]);
    }
}
