//! Zero-bloat GitHub Releases auto-updater (Option A: SHA-256 verified in-place replace & relaunch
//! with automatic fallback to `Downloads/` for read-only install locations).

#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

pub const LATEST_API_URL: &str =
    "https://api.github.com/repos/richdurham/dino_doom/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/richdurham/dino_doom/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub html_url: String,
    pub notes: Vec<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub checksums_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading { tag: String, step: String },
    ReadyToRestart { tag: String },
    DownloadedToFolder { tag: String, path: String },
    Error(String),
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self::Idle
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Parse `v1.2.3` or `1.2.3` into `(1, 2, 3)`. Rejects pre-releases containing `-`
/// and validates any `+build` metadata strictly against path/control characters.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let s = raw.trim();
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    if s.contains('-') {
        return None;
    }
    let (core, build) = match s.split_once('+') {
        Some((c, b)) => (c, Some(b)),
        None => (s, None),
    };
    if let Some(meta) = build {
        if meta.is_empty()
            || meta
                .split('.')
                .any(|seg| seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            return None;
        }
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(remote_tag: &str, current: &str) -> bool {
    match (parse_semver(remote_tag), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn expected_asset_name() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("rex-rumble-macos-arm64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("rex-rumble-linux-x86_64.tar.gz")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("rex-rumble-windows-x86_64.zip")
    } else {
        None
    }
}

pub fn is_safe_https_url(url: &str) -> bool {
    let u = url.trim();
    if !u.starts_with("https://") || u.len() > 2048 || u != url {
        return false;
    }
    u.bytes().all(|b| {
        b.is_ascii_graphic()
            && !matches!(
                b,
                b'&' | b'|' | b';' | b'^' | b'%' | b'"' | b'\'' | b'<' | b'>' | b'`' | b'$' | b'\\'
            )
    })
}

pub fn is_trusted_github_url(url: &str) -> bool {
    if !is_safe_https_url(url) {
        return false;
    }
    url.starts_with("https://github.com/richdurham/dino_doom/releases/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

pub fn parse_sha256sums(raw: &str, filename: &str) -> Option<String> {
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let (Some(hash), Some(rest)) = (it.next(), it.next()) else {
            continue;
        };
        let name = rest.strip_prefix('*').unwrap_or(rest);
        let name = name.strip_prefix("./").unwrap_or(name);
        if name == filename && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn summarize_notes(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in body.lines() {
        let mut s = line.trim();
        if s.is_empty() || s.starts_with("<!--") {
            continue;
        }
        if let Some(stripped) = s.strip_prefix("##") {
            s = stripped.trim_start_matches('#').trim();
        }
        if let Some(stripped) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
            s = stripped.trim();
        }
        if s.is_empty() || s.to_ascii_lowercase().starts_with("full changelog:") {
            continue;
        }
        // Trim markdown links `[text](url)` -> `text`? Keep concise truncation.
        let mut clean = String::new();
        for ch in s.chars() {
            if !ch.is_control() {
                clean.push(ch);
            }
        }
        let truncated: String = if clean.chars().count() > 64 {
            let mut t: String = clean.chars().take(61).collect();
            t.push_str("...");
            t
        } else {
            clean
        };
        if !truncated.is_empty() {
            out.push(truncated);
            if out.len() >= 4 {
                break;
            }
        }
    }
    out
}

pub fn parse_release_json(
    raw: &str,
    current_ver: &str,
    expected_asset: Option<&str>,
) -> Result<Option<ReleaseInfo>, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Bad release JSON: {e}"))?;
    if v.get("draft").and_then(|x| x.as_bool()).unwrap_or(false)
        || v.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false)
    {
        return Ok(None);
    }
    let Some(tag) = v.get("tag_name").and_then(|x| x.as_str()) else {
        return Err("Release missing tag_name".to_string());
    };
    if !is_newer(tag, current_ver) {
        return Ok(None);
    }
    let html_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|u| is_trusted_github_url(u))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    let notes = v
        .get("body")
        .and_then(|x| x.as_str())
        .map(summarize_notes)
        .unwrap_or_default();
    let version = parse_semver(tag)
        .map(|(a, b, c)| format!("{a}.{b}.{c}"))
        .unwrap_or_else(|| tag.trim_start_matches('v').to_string());

    let mut asset_name = None;
    let mut asset_url = None;
    let mut asset_size = 0u64;
    let mut checksums_url = None;

    if let Some(assets) = v.get("assets").and_then(|x| x.as_array()) {
        for a in assets {
            let Some(name) = a.get("name").and_then(|x| x.as_str()) else {
                continue;
            };
            let Some(url) = a.get("browser_download_url").and_then(|x| x.as_str()).map(str::trim) else {
                continue;
            };
            if !is_trusted_github_url(url) {
                continue;
            }
            if name == "SHA256SUMS.txt" {
                checksums_url = Some(url.to_string());
            } else if expected_asset == Some(name) {
                asset_name = Some(name.to_string());
                asset_url = Some(url.to_string());
                asset_size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
            }
        }
    }

    Ok(Some(ReleaseInfo {
        tag: tag.to_string(),
        version,
        html_url,
        notes,
        asset_name,
        asset_url,
        asset_size,
        checksums_url,
    }))
}

// ---------------- Pure-Rust RFC 6234 SHA-256 (zero external crates) ----------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut out = String::with_capacity(64);
        for word in self.h {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finish_hex()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("Open file for hash: {e}"))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Read file for hash: {e}"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finish_hex())
}

// ---------------- Desktop background checker & installer ----------------

#[cfg(not(target_arch = "wasm32"))]
fn curl_bin() -> &'static str {
    if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".rex_rumble_write_probe_{}", std::process::id()));
    match fs::File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn macos_app_bundle_for_exe(exe: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let macos_dir = exe.parent()?;
    if macos_dir.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    if app_dir.extension()?.to_str()? == "app" {
        Some(app_dir.to_path_buf())
    } else {
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cleanup_old_artifacts() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old_exe = exe.with_file_name(format!(
        "{}.old",
        exe.file_name().and_then(|s| s.to_str()).unwrap_or("rex-rumble")
    ));
    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }
    if let Some(app) = macos_app_bundle_for_exe(&exe) {
        let old_app = app.with_file_name(format!(
            "{}.old",
            app.file_name().and_then(|s| s.to_str()).unwrap_or("Rex Rumble.app")
        ));
        if old_app.exists() {
            let _ = fs::remove_dir_all(&old_app);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn reveal_folder(path: &Path) {
    let dir = path.parent().unwrap_or(path);
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(path).spawn();
        let _ = dir;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
        let _ = dir;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fallback_to_downloads(archive: &Path, asset_name: &str, tag: &str, version: &str) -> Result<UpdateStatus, String> {
    let dl_dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| "Could not locate Downloads folder".to_string())?;
    let _ = fs::create_dir_all(&dl_dir);
    let safe_ver: String = version
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let ver_prefix = if safe_ver.is_empty() { "update" } else { &safe_ver };
    let dest = dl_dir.join(format!("v{ver_prefix}-{asset_name}"));
    fs::copy(archive, &dest).map_err(|e| format!("Save to Downloads: {e}"))?;
    reveal_folder(&dest);
    Ok(UpdateStatus::DownloadedToFolder {
        tag: tag.to_string(),
        path: dest.to_string_lossy().to_string(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn make_private_stage_dir(preferred_parent: Option<&Path>, version: &str) -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let safe_ver: String = version
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let name = format!(".rex_rumble_update_{}_{}_{}", safe_ver, std::process::id(), nanos);
    let base = preferred_parent
        .filter(|p| dir_is_writable(p))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("Create temp dir: {e}"))?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(&dir).map_err(|e| format!("Create temp dir: {e}"))?;
    }
    Ok(dir)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_real_non_symlink(path: &Path, expect_dir: bool) -> bool {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.file_type().is_symlink() => {
            if expect_dir { m.is_dir() } else { m.is_file() }
        }
        _ => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_status(slot: &Arc<Mutex<UpdateStatus>>, st: UpdateStatus) {
    if let Ok(mut g) = slot.lock() {
        *g = st;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_install(slot: &Arc<Mutex<UpdateStatus>>, info: &ReleaseInfo) -> Result<UpdateStatus, String> {
    let asset_name = info
        .asset_name
        .as_deref()
        .ok_or_else(|| "No build available for this platform".to_string())?;
    let asset_url = info
        .asset_url
        .as_deref()
        .ok_or_else(|| "Release missing download URL".to_string())?;
    let checksums_url = info
        .checksums_url
        .as_deref()
        .ok_or_else(|| "Release missing SHA256SUMS.txt; use release page".to_string())?;
    if !is_trusted_github_url(asset_url) || !is_trusted_github_url(checksums_url) {
        return Err("Untrusted release URL blocked".to_string());
    }

    set_status(
        slot,
        UpdateStatus::Downloading {
            tag: info.tag.clone(),
            step: "Fetching checksums...".to_string(),
        },
    );
    let sums_out = Command::new(curl_bin())
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--max-filesize",
            "1048576",
            "--max-time",
            "15",
            "--connect-timeout",
            "6",
            "--",
            checksums_url,
        ])
        .output()
        .map_err(|e| format!("Failed to run curl: {e}"))?;
    if !sums_out.status.success() {
        return Err("Could not download SHA256SUMS.txt".to_string());
    }
    let sums_text = String::from_utf8_lossy(&sums_out.stdout);
    let expected_hash = parse_sha256sums(&sums_text, asset_name)
        .ok_or_else(|| "Archive checksum missing from SHA256SUMS.txt".to_string())?;

    let exe = std::env::current_exe().map_err(|e| format!("Locate executable: {e}"))?;
    let stage_parent = if cfg!(target_os = "macos") {
        macos_app_bundle_for_exe(&exe).and_then(|a| a.parent().map(PathBuf::from))
    } else {
        exe.parent().map(PathBuf::from)
    };
    let tmp_dir = make_private_stage_dir(stage_parent.as_deref(), &info.version)?;
    let archive_path = tmp_dir.join(asset_name);

    let max_archive_bytes = if info.asset_size > 0 {
        info.asset_size.min(100_000_000)
    } else {
        100_000_000
    };
    let max_archive_str = max_archive_bytes.to_string();

    let result = (|| -> Result<UpdateStatus, String> {
        set_status(
            slot,
            UpdateStatus::Downloading {
                tag: info.tag.clone(),
                step: "Downloading update...".to_string(),
            },
        );
        let dl_status = Command::new(curl_bin())
            .args([
                "-fsSL",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-redirs",
                "5",
                "--max-filesize",
                &max_archive_str,
                "--max-time",
                "120",
                "--connect-timeout",
                "10",
                "-o",
            ])
            .arg(&archive_path)
            .args(["--", asset_url])
            .status()
            .map_err(|e| format!("Failed to run curl: {e}"))?;
        if !dl_status.success() {
            return Err("Download failed — check your connection".to_string());
        }

        set_status(
            slot,
            UpdateStatus::Downloading {
                tag: info.tag.clone(),
                step: "Verifying SHA-256...".to_string(),
            },
        );
        let actual_hash = sha256_file(&archive_path)?;
        if actual_hash != expected_hash {
            return Err("Checksum mismatch — download aborted".to_string());
        }

        set_status(
            slot,
            UpdateStatus::Downloading {
                tag: info.tag.clone(),
                step: "Installing update...".to_string(),
            },
        );

        #[cfg(target_os = "macos")]
        {
            let Some(app_path) = macos_app_bundle_for_exe(&exe) else {
                return fallback_to_downloads(&archive_path, asset_name, &info.tag, &info.version);
            };
            let parent = app_path.parent().unwrap_or(Path::new("."));
            if !dir_is_writable(parent) {
                return fallback_to_downloads(&archive_path, asset_name, &info.tag, &info.version);
            }
            let stage_dir = tmp_dir.join("stage");
            fs::create_dir_all(&stage_dir).map_err(|e| format!("Create stage dir: {e}"))?;
            let tar_st = Command::new("tar")
                .args(["-xzf"])
                .arg(&archive_path)
                .args(["-C"])
                .arg(&stage_dir)
                .status()
                .map_err(|e| format!("Extract archive: {e}"))?;
            if !tar_st.success() {
                return Err("Failed to extract update archive".to_string());
            }
            let staged_app = stage_dir.join("Rex Rumble.app");
            let staged_bin = staged_app.join("Contents/MacOS/rex-rumble");
            if !is_real_non_symlink(&staged_app, true) || !is_real_non_symlink(&staged_bin, false) {
                return Err("Archive missing valid Rex Rumble.app".to_string());
            }
            let old_app = app_path.with_file_name(format!(
                "{}.old",
                app_path.file_name().and_then(|s| s.to_str()).unwrap_or("Rex Rumble.app")
            ));
            let _ = fs::remove_dir_all(&old_app);
            fs::rename(&app_path, &old_app)
                .map_err(|e| format!("Move old app aside: {e}"))?;
            let moved = if fs::rename(&staged_app, &app_path).is_ok() {
                true
            } else {
                Command::new("cp")
                    .args(["-R"])
                    .arg(&staged_app)
                    .arg(&app_path)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            };
            if !moved {
                let _ = fs::remove_dir_all(&app_path);
                let _ = fs::rename(&old_app, &app_path);
                return Err("Could not replace Rex Rumble.app".to_string());
            }
            let _ = fs::remove_dir_all(&old_app);
            let _ = Command::new("xattr")
                .args(["-dr", "com.apple.quarantine"])
                .arg(&app_path)
                .status();
            let _ = Command::new("sh")
                .args(["-c", "sleep 0.6; open -n \"$1\"", "_"])
                .arg(&app_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            Ok(UpdateStatus::ReadyToRestart {
                tag: info.tag.clone(),
            })
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let parent = exe.parent().unwrap_or(Path::new("."));
            if !dir_is_writable(parent) {
                return fallback_to_downloads(&archive_path, asset_name, &info.tag, &info.version);
            }
            let stage_dir = tmp_dir.join("stage");
            fs::create_dir_all(&stage_dir).map_err(|e| format!("Create stage dir: {e}"))?;
            let tar_st = Command::new("tar")
                .args(["-xzf"])
                .arg(&archive_path)
                .args(["-C"])
                .arg(&stage_dir)
                .status()
                .map_err(|e| format!("Extract archive: {e}"))?;
            if !tar_st.success() {
                return Err("Failed to extract update archive".to_string());
            }
            let staged_bin = stage_dir.join("rex-rumble");
            if !is_real_non_symlink(&staged_bin, false) {
                return Err("Archive missing valid rex-rumble binary".to_string());
            }
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(&staged_bin) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&staged_bin, perms);
            }
            let old_exe = exe.with_file_name(format!(
                "{}.old",
                exe.file_name().and_then(|s| s.to_str()).unwrap_or("rex-rumble")
            ));
            let _ = fs::remove_file(&old_exe);
            fs::rename(&exe, &old_exe).map_err(|e| format!("Move old binary aside: {e}"))?;
            let placed = fs::rename(&staged_bin, &exe).is_ok()
                || fs::copy(&staged_bin, &exe).is_ok();
            if !placed {
                let _ = fs::remove_file(&exe);
                let _ = fs::rename(&old_exe, &exe);
                return Err("Could not replace binary".to_string());
            }
            let _ = fs::remove_file(&old_exe);
            let _ = Command::new("sh")
                .args(["-c", "sleep 0.3; exec \"$1\"", "_"])
                .arg(&exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            Ok(UpdateStatus::ReadyToRestart {
                tag: info.tag.clone(),
            })
        }

        #[cfg(target_os = "windows")]
        {
            let parent = exe.parent().unwrap_or(Path::new("."));
            if !dir_is_writable(parent) {
                return fallback_to_downloads(&archive_path, asset_name, &info.tag, &info.version);
            }
            let stage_dir = tmp_dir.join("stage");
            fs::create_dir_all(&stage_dir).map_err(|e| format!("Create stage dir: {e}"))?;
            let ps_cmd = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                archive_path.display().to_string().replace('\'', "''"),
                stage_dir.display().to_string().replace('\'', "''")
            );
            let ex_st = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_cmd])
                .status()
                .map_err(|e| format!("Extract zip: {e}"))?;
            if !ex_st.success() {
                return Err("Failed to extract update zip".to_string());
            }
            let staged_bin = stage_dir.join("rex-rumble.exe");
            if !is_real_non_symlink(&staged_bin, false) {
                return Err("Archive missing valid rex-rumble.exe".to_string());
            }
            let old_exe = exe.with_file_name(format!(
                "{}.old",
                exe.file_name().and_then(|s| s.to_str()).unwrap_or("rex-rumble.exe")
            ));
            let _ = fs::remove_file(&old_exe);
            fs::rename(&exe, &old_exe).map_err(|e| format!("Move old exe aside: {e}"))?;
            let placed = fs::rename(&staged_bin, &exe).is_ok()
                || fs::copy(&staged_bin, &exe).is_ok();
            if !placed {
                let _ = fs::remove_file(&exe);
                let _ = fs::rename(&old_exe, &exe);
                return Err("Could not replace rex-rumble.exe".to_string());
            }
            let helper = exe.with_file_name(".rex_rumble_restart.cmd");
            let _ = fs::write(
                &helper,
                "@echo off\r\nping -n 2 127.0.0.1 >NUL\r\nstart \"\" \"%REX_NEW_EXE%\"\r\ndel /F /Q \"%REX_OLD_EXE%\"\r\ndel /F /Q \"%~f0\"\r\n",
            );
            let _ = Command::new("cmd")
                .args(["/C"])
                .arg(&helper)
                .env("REX_NEW_EXE", &exe)
                .env("REX_OLD_EXE", &old_exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            Ok(UpdateStatus::ReadyToRestart {
                tag: info.tag.clone(),
            })
        }
    })();

    let _ = fs::remove_dir_all(&tmp_dir);
    result
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Default)]
pub struct UpdaterHandle {
    state: Arc<Mutex<UpdateStatus>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl UpdaterHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn status(&self) -> UpdateStatus {
        self.state
            .lock()
            .map(|g| g.clone())
            .unwrap_or(UpdateStatus::Idle)
    }

    pub fn check(&self, silent: bool) {
        {
            let Ok(mut g) = self.state.lock() else {
                return;
            };
            if matches!(
                *g,
                UpdateStatus::Checking
                    | UpdateStatus::Downloading { .. }
                    | UpdateStatus::ReadyToRestart { .. }
            ) {
                return;
            }
            *g = UpdateStatus::Checking;
        }
        let slot = Arc::clone(&self.state);
        thread::spawn(move || {
            let ua = format!("rex-rumble/{}", current_version());
            let out = Command::new(curl_bin())
                .args([
                    "-sSL",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--max-redirs",
                    "5",
                    "--max-filesize",
                    "1048576",
                    "--max-time",
                    "6",
                    "--connect-timeout",
                    "4",
                    "-w",
                    "\n%{http_code}",
                    "-H",
                    "Accept: application/vnd.github+json",
                    "-H",
                ])
                .arg(format!("User-Agent: {ua}"))
                .args(["--", LATEST_API_URL])
                .output();
            let next = match out {
                Ok(o) if o.status.success() => {
                    let text = String::from_utf8_lossy(&o.stdout);
                    let (body, code) = match text.rsplit_once('\n') {
                        Some((b, c)) => (b, c.trim().parse::<u16>().unwrap_or(0)),
                        None => (text.as_ref(), 0),
                    };
                    if code == 404 {
                        if silent { UpdateStatus::Idle } else { UpdateStatus::UpToDate }
                    } else if !(200..300).contains(&code) {
                        if silent {
                            UpdateStatus::Idle
                        } else {
                            UpdateStatus::Error(format!("GitHub Releases returned HTTP {code}"))
                        }
                    } else {
                        match parse_release_json(body, current_version(), expected_asset_name()) {
                            Ok(Some(info)) => UpdateStatus::Available(info),
                            Ok(None) => {
                                if silent {
                                    UpdateStatus::Idle
                                } else {
                                    UpdateStatus::UpToDate
                                }
                            }
                            Err(err) => {
                                if silent {
                                    UpdateStatus::Idle
                                } else {
                                    UpdateStatus::Error(err)
                                }
                            }
                        }
                    }
                }
                Ok(_) => {
                    if silent {
                        UpdateStatus::Idle
                    } else {
                        UpdateStatus::Error("Could not reach GitHub Releases".to_string())
                    }
                }
                Err(_) => {
                    if silent {
                        UpdateStatus::Idle
                    } else {
                        UpdateStatus::Error("curl not found on this system".to_string())
                    }
                }
            };
            set_status(&slot, next);
        });
    }

    pub fn install(&self, info: ReleaseInfo) {
        {
            let Ok(mut g) = self.state.lock() else {
                return;
            };
            if matches!(
                *g,
                UpdateStatus::Downloading { .. } | UpdateStatus::ReadyToRestart { .. }
            ) {
                return;
            }
            *g = UpdateStatus::Downloading {
                tag: info.tag.clone(),
                step: "Starting...".to_string(),
            };
        }
        let slot = Arc::clone(&self.state);
        thread::spawn(move || {
            let next = match run_install(&slot, &info) {
                Ok(st) => st,
                Err(err) => UpdateStatus::Error(err),
            };
            set_status(&slot, next);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_rfc_6234_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(
                b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
            ),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );
    }

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("v0.2.3"), Some((0, 2, 3)));
        assert_eq!(parse_semver("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_semver("v0.2.0-beta.1"), None);
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("v2.0.0-rc1", "0.1.0"));
    }

    #[test]
    fn parse_sha256sums_handles_formats() {
        let txt = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  rex-rumble-macos-arm64.tar.gz
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *./rex-rumble-windows-x86_64.zip
";
        assert_eq!(
            parse_sha256sums(txt, "rex-rumble-macos-arm64.tar.gz").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256sums(txt, "rex-rumble-windows-x86_64.zip").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(parse_sha256sums(txt, "missing.zip"), None);
    }

    #[test]
    fn parse_release_json_filters_versions_and_untrusted_urls() {
        let sample = r###"{
            "tag_name": "v0.2.0",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/richdurham/dino_doom/releases/tag/v0.2.0",
            "body": "## What's Changed\n- Better shadows\n- Faster water\n",
            "assets": [
                {
                    "name": "rex-rumble-macos-arm64.tar.gz",
                    "browser_download_url": "https://github.com/richdurham/dino_doom/releases/download/v0.2.0/rex-rumble-macos-arm64.tar.gz",
                    "size": 3145728
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://evil.example/SHA256SUMS.txt",
                    "size": 128
                }
            ]
        }"###;
        let info = parse_release_json(sample, "0.1.0", Some("rex-rumble-macos-arm64.tar.gz"))
            .unwrap()
            .expect("should report newer release");
        assert_eq!(info.tag, "v0.2.0");
        assert_eq!(info.version, "0.2.0");
        assert_eq!(info.asset_size, 3145728);
        assert!(info.asset_url.is_some());
        assert!(info.checksums_url.is_none(), "untrusted checksum URL must be rejected");
        assert!(info.notes.iter().any(|l| l.contains("Better shadows")));

        // Same version returns None
        assert!(parse_release_json(sample, "0.2.0", Some("rex-rumble-macos-arm64.tar.gz"))
            .unwrap()
            .is_none());

        // Draft/prerelease returns None
        let draft = sample.replace("\"draft\": false", "\"draft\": true");
        assert!(parse_release_json(&draft, "0.1.0", None).unwrap().is_none());

        // Reject path traversal build metadata and shell/cross-repo URLs
        assert_eq!(parse_semver("v9.0.0+/../../evil"), None);
        assert_eq!(parse_semver("v1.2.3+build.1"), Some((1, 2, 3)));
        assert!(!is_trusted_github_url("https://github.com/evil/repo/releases/download/v1/a.zip"));
        assert!(!is_trusted_github_url("https://github.com/richdurham/dino_doom/releases/tag/v1&calc.exe"));
        assert!(!is_trusted_github_url("https://github.com/richdurham/dino_doom/releases/tag/v1 "));
        assert!(is_trusted_github_url("https://github.com/richdurham/dino_doom/releases/tag/v0.2.0"));

        // Malformed single-token line must not abort parse_sha256sums
        let bad_then_good = "NOT_A_PAIR\n# comment\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  rex-rumble-macos-arm64.tar.gz\n";
        assert_eq!(
            parse_sha256sums(bad_then_good, "rex-rumble-macos-arm64.tar.gz").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
    }
}
