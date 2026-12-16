//! Embeds the runtime soundbank and patches so installed binaries are self-contained.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=soundbank/synth/waveforms");
    println!("cargo:rerun-if-changed=soundbank/synth/samples");
    println!("cargo:rerun-if-changed=soundbank/synth/patches");

    let out_dir = env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR for build scripts");
    let mut generated = String::new();

    emit_assets(
        &mut generated,
        "WAVEFORMS",
        "soundbank/synth/waveforms",
        "raw",
        "include_bytes!",
        "&[u8]",
    );
    emit_assets(
        &mut generated,
        "SAMPLES",
        "soundbank/synth/samples",
        "raw",
        "include_bytes!",
        "&[u8]",
    );
    emit_assets(
        &mut generated,
        "PATCHES",
        "soundbank/synth/patches",
        "json",
        "include_str!",
        "&str",
    );

    let destination = Path::new(&out_dir).join("embedded_assets.rs");
    fs::write(destination, generated).expect("generated asset table should be writable");
}

fn emit_assets(
    generated: &mut String,
    constant: &str,
    relative_dir: &str,
    extension: &str,
    include_macro: &str,
    value_type: &str,
) {
    let mut entries: Vec<PathBuf> = fs::read_dir(relative_dir)
        .unwrap_or_else(|error| panic!("failed to read {relative_dir}: {error}"))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .collect();
    entries.sort_by(|left, right| left.file_name().cmp(&right.file_name()));

    generated.push_str(&format!(
        "pub(crate) const {constant}: &[(&str, {value_type})] = &[\n"
    ));
    for path in entries {
        let name = path
            .file_name()
            .expect("asset path has a file name")
            .to_string_lossy();
        let relative_path = path.to_string_lossy().replace('\\', "/");
        generated.push_str(&format!(
            "    ({name:?}, {include_macro}(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{relative_path}\"))),\n"
        ));
    }
    generated.push_str("];\n");
}
