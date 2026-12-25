//! O que a tela de um plugin portátil instalado pode receber do player (`portable_view_session.py`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value};

use crate::manifest::Permission;
use crate::portable_archive::{InactivePackage, source_for_view, supports_portable_view};
use crate::portable_runtime::PortableRuntime;

/// Confere de novo o pacote aprovado e o roda. `Ok(None)` se a tela foi fechada antes.
///
/// `input` leva `event`, `values` e `playback`. A reprodução só segue adiante se a pessoa
/// consentiu e o plugin pediu `playback.read`.
pub fn render_installed_view(
    runtime: &PortableRuntime,
    store: &Path,
    package: &InactivePackage,
    input: &Value,
    playback_allowed: bool,
    stopped: &AtomicBool,
) -> Result<Option<Value>, String> {
    let (manifest, source) =
        source_for_view(store, &package.manifest.id, &package.sha256, keytune_core::constants::APP_VERSION)
            .map_err(|error| error.to_string())?;
    if !supports_portable_view(&manifest) || manifest != package.manifest {
        return Err("Installed plugin no longer matches its approved view".to_owned());
    }
    let mut data: Map<String, Value> = input.as_object().cloned().unwrap_or_default();
    if !playback_allowed || !manifest.permissions.contains(&Permission::PlaybackRead) {
        data.insert("playback".to_owned(), Value::Null);
    }
    if stopped.load(Ordering::SeqCst) {
        return Ok(None);
    }
    runtime.render(&source, &Value::Object(data)).map(Some).map_err(|error| error.to_string())
}
