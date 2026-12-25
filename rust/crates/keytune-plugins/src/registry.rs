//! O que fica gravado entre uma sessão e outra: quem está ativo e quais
//! permissões a pessoa concedeu (`registry.json`), e a lista de plugins instalados.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use keytune_core::i18n::tr;
use serde_json::{Map, Value, json};

use crate::manifest::{Permissions, PluginManifest, is_plugin_id, permission_names};

/// O nome do manifesto dentro da pasta de cada plugin.
pub const MANIFEST_NAME: &str = "keytune-plugin.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub path: PathBuf,
    pub enabled: bool,
    pub granted_permissions: Permissions,
}

#[derive(Debug, Clone)]
pub struct PluginRegistry {
    pub plugins_dir: PathBuf,
    state_path: PathBuf,
    lock: Arc<Mutex<()>>,
}

fn invalid_id() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, tr("Id de plugin inválido."))
}

impl PluginRegistry {
    pub fn new(plugins_dir: impl AsRef<Path>) -> Self {
        let plugins_dir = plugins_dir.as_ref().to_path_buf();
        let _ = fs::create_dir_all(&plugins_dir);
        Self { state_path: plugins_dir.join("registry.json"), plugins_dir, lock: Arc::default() }
    }

    fn state(&self) -> Map<String, Value> {
        let text = fs::read(&self.state_path).ok();
        match text
            .as_deref()
            .map(|bytes| serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)))
        {
            Some(Ok(Value::Object(map))) => map,
            _ => Map::new(),
        }
    }

    fn save(&self, state: &Map<String, Value>) -> std::io::Result<()> {
        let temporary = self.state_path.with_extension("tmp");
        let text = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &self.state_path)
    }

    /// Os plugins instalados, em ordem de pasta. Pastas sem manifesto válido ficam de fora.
    pub fn discover(&self) -> Vec<InstalledPlugin> {
        let _guard = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = self.state();
        let mut folders: Vec<PathBuf> = fs::read_dir(&self.plugins_dir)
            .map(|entries| entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()).collect())
            .unwrap_or_default();
        folders.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
        let mut result = Vec::new();
        for folder in folders {
            let Ok(bytes) = fs::read(folder.join(MANIFEST_NAME)) else { continue };
            let Ok(value) = serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
            else {
                continue;
            };
            let Ok(manifest) = PluginManifest::from_value(&value) else { continue };
            let item = state.get(&manifest.id);
            let names: Vec<&str> = item
                .and_then(|item| item.get("granted_permissions"))
                .and_then(Value::as_array)
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let granted: Permissions = manifest
                .permissions
                .iter()
                .copied()
                .filter(|permission| names.contains(&permission.as_str()))
                .collect();
            let wanted = item.and_then(|item| item.get("enabled")).is_some_and(keytune_core::pyvalue::truthy);
            let enabled = wanted && granted == manifest.permissions;
            result.push(InstalledPlugin { manifest, path: folder, enabled, granted_permissions: granted });
        }
        result
    }

    pub fn update(&self, plugin_id: &str, enabled: bool, granted: &Permissions) -> std::io::Result<()> {
        if !is_plugin_id(plugin_id) {
            return Err(invalid_id());
        }
        let _guard = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut state = self.state();
        state.insert(
            plugin_id.to_owned(),
            json!({"enabled": enabled, "granted_permissions": permission_names(granted)}),
        );
        self.save(&state)
    }

    pub fn remove(&self, plugin_id: &str) -> std::io::Result<()> {
        if !is_plugin_id(plugin_id) {
            return Err(invalid_id());
        }
        let _guard = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut state = self.state();
        state.shift_remove(plugin_id);
        self.save(&state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Permission;
    use crate::manifest::tests::sample;

    pub fn write_plugin(root: &Path, changes: Value) -> PluginManifest {
        let manifest = PluginManifest::from_value(&sample(changes)).unwrap();
        let folder = root.join(&manifest.id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(MANIFEST_NAME), serde_json::to_vec(&manifest.to_value()).unwrap()).unwrap();
        manifest
    }

    #[test]
    fn plugins_start_disabled_and_need_every_permission() {
        let folder = tempfile::tempdir().unwrap();
        let registry = PluginRegistry::new(folder.path());
        let manifest = write_plugin(folder.path(), json!({"permissions": ["network", "settings"]}));
        let found = registry.discover();
        assert_eq!(found.len(), 1);
        assert!(!found[0].enabled && found[0].granted_permissions.is_empty());

        registry.update(&manifest.id, true, &manifest.permissions).unwrap();
        assert!(registry.discover()[0].enabled);

        // Só uma das permissões: o plugin fica desligado, mas a escolha é lembrada.
        let one: Permissions = [Permission::Network].into_iter().collect();
        registry.update(&manifest.id, true, &one).unwrap();
        let found = registry.discover();
        assert!(!found[0].enabled);
        assert_eq!(found[0].granted_permissions, one);
    }

    #[test]
    fn registry_file_is_pretty_json_with_sorted_permissions() {
        let folder = tempfile::tempdir().unwrap();
        let registry = PluginRegistry::new(folder.path());
        let all: Permissions = [Permission::Settings, Permission::Network].into_iter().collect();
        registry.update("org.test.plugin", true, &all).unwrap();
        let text = fs::read_to_string(folder.path().join("registry.json")).unwrap();
        assert_eq!(
            text,
            "{\n  \"org.test.plugin\": {\n    \"enabled\": true,\n    \"granted_permissions\": [\n      \"network\",\n      \"settings\"\n    ]\n  }\n}"
        );
        assert!(!folder.path().join("registry.tmp").exists());
        registry.remove("org.test.plugin").unwrap();
        assert_eq!(fs::read_to_string(folder.path().join("registry.json")).unwrap(), "{}");
    }

    #[test]
    fn unsafe_ids_are_refused_and_broken_state_is_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let registry = PluginRegistry::new(folder.path());
        assert!(registry.update("../x", true, &Permissions::new()).is_err());
        assert!(registry.remove("A B").is_err());
        fs::write(folder.path().join("registry.json"), "[1, 2]").unwrap();
        write_plugin(folder.path(), json!({}));
        assert_eq!(registry.discover().len(), 1);
        fs::write(folder.path().join("registry.json"), "{ quebrado").unwrap();
        assert_eq!(registry.discover().len(), 1);
        // Pasta sem manifesto ou com manifesto quebrado é ignorada.
        fs::create_dir_all(folder.path().join("vazia")).unwrap();
        fs::create_dir_all(folder.path().join("ruim")).unwrap();
        fs::write(folder.path().join("ruim").join(MANIFEST_NAME), "{}").unwrap();
        assert_eq!(registry.discover().len(), 1);
    }

    #[test]
    fn plugins_come_in_folder_order() {
        let folder = tempfile::tempdir().unwrap();
        let registry = PluginRegistry::new(folder.path());
        write_plugin(folder.path(), json!({"id": "zeta.plugin"}));
        write_plugin(folder.path(), json!({"id": "alfa.plugin"}));
        let ids: Vec<String> = registry.discover().into_iter().map(|plugin| plugin.manifest.id).collect();
        assert_eq!(ids, ["alfa.plugin", "zeta.plugin"]);
    }
}
