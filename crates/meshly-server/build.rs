//! Copies the built display UI (`apps/web/dist`) into OUT_DIR so it can be
//! embedded in the binary. When the UI has not been built, a small placeholder
//! page is embedded instead so the Rust workspace always compiles on its own.

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("web");
    let source = std::env::var("MESHLY_WEB_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../../apps/web/dist"));

    println!("cargo:rerun-if-env-changed=MESHLY_WEB_DIST");
    println!("cargo:rerun-if-changed={}", source.display());

    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();

    if source.join("index.html").exists() {
        copy_dir(&source, &out).expect("copying web dist");
    } else {
        println!(
            "cargo:warning=apps/web/dist not found; embedding placeholder UI. Run `pnpm build` first for the full display UI."
        );
        fs::write(out.join("index.html"), PLACEHOLDER).unwrap();
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Meshly</title>
<style>body{font:16px system-ui,sans-serif;background:#0b0d12;color:#e6e8ee;display:grid;place-items:center;min-height:100vh;margin:0}
main{max-width:32rem;padding:2rem}code{background:#1a1e28;padding:.15rem .4rem;border-radius:4px}</style></head>
<body><main><h1>Meshly runtime is running</h1>
<p>The display UI was not bundled into this build. Build it with <code>pnpm install &amp;&amp; pnpm build</code>, then rebuild the Rust binary.</p>
</main></body></html>"#;
