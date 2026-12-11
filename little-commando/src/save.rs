//! Atomic patch saving.

use little_weirdo::synth::patch::Patch;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn save_patch(patch_dir: &Path, name: &str, patch: &Patch) -> anyhow::Result<PathBuf> {
    let name = name.trim();
    anyhow::ensure!(!name.is_empty(), "patch name is empty");

    let filename = format!("{name}.json");
    let mut components = Path::new(&filename).components();
    anyhow::ensure!(
        matches!(components.next(), Some(std::path::Component::Normal(_)))
            && components.next().is_none(),
        "patch name must be a single file name"
    );

    let json = serde_json::to_string_pretty(patch)?;
    fs::create_dir_all(patch_dir)?;

    let path = patch_dir.join(filename);
    let temporary_path = patch_dir.join(format!(".{name}.json.tmp"));
    fs::write(&temporary_path, json)?;
    if let Err(error) = fs::rename(&temporary_path, &path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(error.into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{Patch, save_patch};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn saving_a_patch_writes_json_and_rejects_path_traversal() {
        let patch: Patch =
            serde_json::from_str(include_str!("../soundbank/synth/patches/piano.json")).unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "little-weirdo-save-{}-{unique}",
            std::process::id()
        ));

        let path = save_patch(&directory, "saved_patch", &patch).unwrap();
        let saved: Patch = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved.name, patch.name);
        assert!(!directory.join(".saved_patch.json.tmp").exists());
        assert!(save_patch(&directory, "../escape", &patch).is_err());

        std::fs::remove_dir_all(directory).unwrap();
    }
}
