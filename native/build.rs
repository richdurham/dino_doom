use std::env;
use std::fs;
use std::path::Path;

fn main() {
    // Link Homebrew SDL2 on macOS when not building with bundled static SDL2.
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let standalone = env::var("CARGO_FEATURE_STANDALONE").is_ok();
    if target_os == "macos" && !standalone {
        let lib_dir = if target_arch == "aarch64" {
            "/opt/homebrew/lib"
        } else {
            "/usr/local/lib"
        };
        if Path::new(lib_dir).exists() {
            println!("cargo:rustc-link-search=native={lib_dir}");
        }
    }

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let assets_dir = Path::new(&manifest_dir).join("assets");
    let pkg_dir = Path::new(&manifest_dir).join("packaging");
    println!("cargo:rerun-if-changed={}", assets_dir.display());
    println!("cargo:rerun-if-changed={}", pkg_dir.join("icon.png").display());

    // Embed Windows application icon via rc.exe when available (zero extra Cargo crates).
    if target_os == "windows" {
        let rc_path = pkg_dir.join("rex_rumble.rc");
        let ico_path = pkg_dir.join("icon.ico");
        println!("cargo:rerun-if-changed={}", rc_path.display());
        println!("cargo:rerun-if-changed={}", ico_path.display());
        if rc_path.exists() && ico_path.exists() {
            if let Some(res) = compile_windows_rc(&rc_path) {
                println!("cargo:rustc-link-arg={}", res.display());
            } else {
                println!("cargo:warning=rc.exe not found; skipping Windows icon embedding");
            }
        }
    }

    let out_dir = env::var("OUT_DIR").unwrap();
    let mut code = String::new();

    // Textures
    let tex_dir = assets_dir.join("textures");
    println!("cargo:rerun-if-changed={}", tex_dir.display());
    let mut tex_entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&tex_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    tex_entries.push((stem.to_string(), p.canonicalize().unwrap_or(p)));
                }
            }
        }
    }
    tex_entries.sort_by(|a, b| a.0.cmp(&b.0));
    code.push_str("pub const EMBEDDED_TEXTURES: &[(&str, &[u8])] = &[\n");
    for (name, p) in &tex_entries {
        code.push_str(&format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            p.to_string_lossy()
        ));
    }
    code.push_str("];\n\n");

    // Sprites (grouped by manifest order/frames)
    let spr_dir = assets_dir.join("sprites");
    let mut spr_entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&spr_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    spr_entries.push((stem.to_string(), p.canonicalize().unwrap_or(p)));
                }
            }
        }
    }
    spr_entries.sort_by(|a, b| a.0.cmp(&b.0));
    code.push_str("pub const EMBEDDED_SPRITE_FRAMES: &[(&str, &[u8])] = &[\n");
    for (name, p) in &spr_entries {
        code.push_str(&format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            p.to_string_lossy()
        ));
    }
    code.push_str("];\n\n");

    // Icons
    let icon_dir = assets_dir.join("icons");
    let mut icon_entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&icon_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("png") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    icon_entries.push((stem.to_string(), p.canonicalize().unwrap_or(p)));
                }
            }
        }
    }
    icon_entries.sort_by(|a, b| a.0.cmp(&b.0));
    code.push_str("pub const EMBEDDED_ICONS: &[(&str, &[u8])] = &[\n");
    for (name, p) in &icon_entries {
        code.push_str(&format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            p.to_string_lossy()
        ));
    }
    code.push_str("];\n\n");

    // Manifests and levels.json
    let tex_manifest = tex_dir.join("manifest.json");
    let spr_manifest = spr_dir.join("manifest.json");
    let levels_json = assets_dir.join("levels.json");
    code.push_str(&format!(
        "pub const TEXTURE_MANIFEST_JSON: &str = include_str!({:?});\n",
        tex_manifest.to_string_lossy()
    ));
    code.push_str(&format!(
        "pub const SPRITE_MANIFEST_JSON: &str = include_str!({:?});\n",
        spr_manifest.to_string_lossy()
    ));
    code.push_str(&format!(
        "pub const FACTORY_LEVELS_JSON: &str = include_str!({:?});\n",
        levels_json.to_string_lossy()
    ));

    fs::write(Path::new(&out_dir).join("embedded_assets.rs"), code).unwrap();
}

fn find_rc_exe() -> Option<std::path::PathBuf> {
    if std::process::Command::new("rc.exe")
        .arg("/?")
        .output()
        .is_ok()
    {
        return Some(std::path::PathBuf::from("rc.exe"));
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_bin) {
        let mut versions: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.exists())
            .collect();
        versions.sort();
        return versions.pop();
    }
    None
}

fn compile_windows_rc(rc_path: &Path) -> Option<std::path::PathBuf> {
    let rc_exe = find_rc_exe()?;
    let out_dir = env::var("OUT_DIR").ok()?;
    let res_path = Path::new(&out_dir).join("rex_rumble.res");
    let status = std::process::Command::new(rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(rc_path)
        .status()
        .ok()?;
    if status.success() && res_path.exists() {
        Some(res_path)
    } else {
        None
    }
}
