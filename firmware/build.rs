//! The ESP-IDF build environment, and for the radio image (feature `radio`, spec 023 R7) the
//! interface packed from `../ui/dist` (or `SOLITE_UI_DIST`) into `OUT_DIR/ui_files.rs` by
//! `crates/ui-embed`. The other images embed nothing and build without `ui/dist`.

use std::path::{Path, PathBuf};

fn embed_interface() -> Result<(), String> {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
    let out_dir = std::env::var("OUT_DIR").map_err(|e| e.to_string())?;
    let dist: PathBuf = solite_ui_embed::dist_dir(&Path::new(&manifest).join("../ui/dist"));
    println!(
        "cargo:rerun-if-env-changed={}",
        solite_ui_embed::DIST_VARIABLE
    );
    println!("cargo:rerun-if-changed={}", dist.display());
    println!(
        "cargo:rerun-if-changed={}",
        dist.join("index.html").display()
    );
    println!("cargo:rerun-if-changed={}", dist.join("assets").display());
    let files = solite_ui_embed::collect(&dist)?;
    solite_ui_embed::generate(&files, Path::new(&out_dir))?;
    Ok(())
}

fn main() {
    embuild::espidf::sysenv::output();
    // The cfg `storage.rs` refuses (spec 089 R3.8): `esp-idf-sys` emits it only when the option is
    // set, so the lint must be told the name exists.
    println!("cargo:rustc-check-cfg=cfg(esp_idf_fatfs_immediate_fsync)");
    // The update's public key is read with `option_env!` (spec 032 R2), and the recipe key's the
    // same way (spec 042 R1.5). No script recipe is built into any image: the scripts of the box
    // are installed (spec 042 R3.10).
    println!("cargo:rerun-if-env-changed=SOLITE_UPDATE_PUBLIC_KEY");
    println!("cargo:rerun-if-env-changed=SOLITE_RECIPE_PUBLIC_KEY");
    if std::env::var_os("CARGO_FEATURE_RADIO").is_some()
        && let Err(message) = embed_interface()
    {
        // The build stops here, with the command to run.
        eprintln!("{message}");
        println!("cargo:warning={message}");
        std::process::exit(1);
    }
}
