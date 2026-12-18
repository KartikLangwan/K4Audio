//! In-app updates (port of `Updater.kt`): finds the newest K4 Audio release, downloads its Windows
//! installer, checks it and starts it. The installer closes this app and opens the new one.
//! A release without a checked installer leads to the web page instead.

use crate::log;
use crate::resolver::{parse_latest_tag, version_outdated};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::io::AsyncWriteExt;
use tokio::sync::oneshot;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/KartikLangwan/K4Audio/releases/latest";
const RELEASE_PAGE: &str = "https://github.com/KartikLangwan/K4Audio/releases";
const MAX_INSTALLER: u64 = 600 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub url: String,
    pub notes: String,
    /// Can be installed from here (the release has an installer with a checksum).
    pub installable: bool,
    #[serde(skip)]
    installer: Option<Installer>,
}
#[derive(Debug, Clone, PartialEq)]
struct Installer {
    url: String,
    sha256: String,
    size: u64,
}

pub async fn check(http: &reqwest::Client) -> Result<Update, String> {
    let offline = |_| "Could not reach GitHub. Try again later.".to_string();
    let response = http
        .get(RELEASES)
        .header(reqwest::header::USER_AGENT, concat!("K4Audio/", env!("CARGO_PKG_VERSION")))
        .send().await.map_err(offline)?
        .error_for_status().map_err(offline)?;
    let bytes = crate::util::body_bytes_capped(response, 1024 * 1024).await
        .ok_or("Could not read the release information.")?;
    let release = serde_json::from_slice(&bytes).map_err(|_| "Could not read the release information.".to_string())?;
    Ok(describe(release, crate::system::installed_nsis()))
}

fn update_version(version: &str) -> bool {
    let mut parts = version.split('.');
    (2..=4).contains(&parts.clone().count()) && parts.all(|part| {
        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) && part.parse::<u32>().is_ok()
    })
}

fn describe(r: Release, installed: bool) -> Update {
    let latest = parse_latest_tag(&r.tag_name).unwrap_or_default();
    let newer = update_version(&latest) && version_outdated(CURRENT, &latest);
    let installer = (installed && newer).then(|| {
        r.assets.iter().find_map(|asset| installer_of(asset, &r.tag_name, &latest))
    }).flatten();
    Update {
        current: CURRENT.into(),
        newer,
        latest,
        url: RELEASE_PAGE.into(),
        notes: clean_notes(r.body.as_deref().unwrap_or("")),
        installable: installer.is_some(),
        installer,
    }
}

fn installer_of(a: &Asset, tag: &str, version: &str) -> Option<Installer> {
    // GitHub turns spaces in asset names into dots, so "K4 Audio_…" is served as "K4.Audio_…";
    // releases also carry the plain K4Audio-Setup name the website links to.
    let names = [format!("K4Audio-Setup-{version}.exe"), format!("K4.Audio_{version}_x64-setup.exe"), format!("K4 Audio_{version}_x64-setup.exe")];
    let name = names.iter().find(|n| **n == a.name)?;
    let sha256 = a.digest.as_deref()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let mut expected = reqwest::Url::parse(RELEASE_PAGE).ok()?;
    expected.path_segments_mut().ok()?.extend(["download", tag, name]);
    let actual = reqwest::Url::parse(&a.browser_download_url).ok()?;
    let ok = a.name == *name
        && sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_hexdigit())
        && (1..=MAX_INSTALLER).contains(&a.size)
        && actual == expected;
    ok.then(|| Installer { url: a.browser_download_url.clone(), sha256, size: a.size })
}

/// The "what's new" points of the release text, as plain lines.
fn clean_notes(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.to_lowercase().contains("what's new")).map_or(0, |i| i + 1);
    lines[start..]
        .iter()
        .filter_map(|l| l.trim().strip_prefix("- ").or_else(|| l.trim().strip_prefix("* ")))
        .take(8)
        .map(|l| format!("• {}", l.replace("**", "").replace('`', "").trim()))
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(900)
        .collect()
}

#[derive(Default)]
pub struct UpdateJob {
    running: tokio::sync::Mutex<()>,
    cancel: Mutex<Option<oneshot::Sender<()>>>,
}

impl UpdateJob {
    pub fn cancel(&self) -> bool {
        crate::util::lock(&self.cancel).take().is_some_and(|tx| tx.send(()).is_ok())
    }

    pub async fn install(&self, http: &reqwest::Client, dir: &Path, version: &str, progress: impl Fn(f64)) -> Result<bool, String> {
        let _job = self.running.try_lock().map_err(|_| "An update is already in progress.")?;
        let (tx, mut rx) = oneshot::channel();
        *crate::util::lock(&self.cancel) = Some(tx);
        let result = prepare(http, dir, version, &mut rx, progress).await;
        // Taking the sender commits the handoff. Cancellation wins if it took it first.
        if crate::util::lock(&self.cancel).take().is_none() {
            return Ok(false);
        }
        let mut staged = result?;
        staged.launch(std::process::id())?;
        log::info("Updater", &format!("Started the installer of {version}"));
        Ok(true)
    }
}

struct StagedInstaller {
    path: PathBuf,
    launched: bool,
}

impl StagedInstaller {
    fn launch(&mut self, pid: u32) -> Result<(), String> {
        std::process::Command::new(&self.path)
            .args(["/UPDATE", "/P", "/R", &format!("/K4WAITPID={pid}")])
            .spawn().map_err(|e| format!("Windows did not start the installer: {e}"))?;
        self.launched = true;
        Ok(())
    }
}

impl Drop for StagedInstaller {
    fn drop(&mut self) {
        if !self.launched {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

async fn prepare(http: &reqwest::Client, dir: &Path, version: &str, cancel: &mut oneshot::Receiver<()>, progress: impl Fn(f64)) -> Result<StagedInstaller, String> {
    use aes_gcm::aead::{rand_core::RngCore, OsRng};
    let update = tokio::select! {
        result = check(http) => result?,
        _ = &mut *cancel => return Err("Update canceled".into()),
    };
    if update.latest != version {
        return Err("The available version changed. Check for updates again.".into());
    }
    let installer = update.installer.ok_or("This version can only be installed from the website.")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not save the update: {e}"))?;
    let path = dir.join(format!("K4Audio-Setup-{}-{:016x}.part", update.latest, OsRng.next_u64()));
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)
        .map_err(|e| format!("Could not save the update: {e}"))?;
    let mut staged = StagedInstaller { path, launched: false };
    fetch(http, &installer, tokio::fs::File::from_std(file), cancel, progress).await?;
    let executable = staged.path.with_extension("exe");
    std::fs::rename(&staged.path, &executable).map_err(|e| format!("Could not save the update: {e}"))?;
    staged.path = executable;
    same_publisher(&staged.path).await?;
    Ok(staged)
}

async fn fetch(http: &reqwest::Client, installer: &Installer, mut out: tokio::fs::File, cancel: &mut oneshot::Receiver<()>, progress: impl Fn(f64)) -> Result<(), String> {
    let cut = |e: reqwest::Error| format!("The download stopped: {}", e.without_url());
    let request = http.get(&installer.url).timeout(std::time::Duration::from_secs(30 * 60)).send();
    let mut reply = tokio::select! {
        result = request => result.map_err(cut)?.error_for_status().map_err(cut)?,
        _ = &mut *cancel => return Err("Update canceled".into()),
    };
    let disk = |e: std::io::Error| format!("Could not save the update: {e}");
    let result = async {
        let mut hash = Sha256::new();
        let mut got = 0u64;
        loop {
            let next = tokio::select! {
                result = reply.chunk() => result.map_err(cut)?,
                _ = &mut *cancel => return Err("Update canceled".into()),
            };
            let Some(chunk) = next else { break };
            got += chunk.len() as u64;
            if got > installer.size {
                return Err("The update has an unexpected size.".into());
            }
            hash.update(&chunk);
            out.write_all(&chunk).await.map_err(disk)?;
            progress(got as f64 / installer.size as f64);
        }
        let actual = format!("{:x}", hash.finalize());
        if got != installer.size || actual != installer.sha256 {
            return Err("The downloaded update is damaged. Try again.".into());
        }
        Ok(())
    }.await;
    // Even on failure, finish any background write before the staging guard deletes the file.
    let flushed = out.flush().await.map_err(disk);
    result.and(flushed)?;
    out.sync_all().await.map_err(disk)
}

/// A signed install only accepts an installer from the same publisher, so a swapped release file
/// cannot pass on its checksum alone. An unsigned install has nothing to compare with.
async fn same_publisher(installer: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let own = signer(&exe).await?;
    let incoming = signer(installer).await?;
    (own.is_none() || incoming == own).then_some(())
        .ok_or_else(|| "The update is not signed by the same publisher.".into())
}

/// Thumbprint of a valid signature; `None` for a genuinely unsigned file.
async fn signer(file: &Path) -> Result<Option<String>, String> {
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; $env:PSModulePath = Join-Path $PSHOME 'Modules'; \
        $s = Get-AuthenticodeSignature -LiteralPath $env:K4_SIGN_PATH; \
        if ($s.Status -eq 'NotSigned') { 'UNSIGNED' } \
        elseif ($s.Status -eq 'Valid' -and $s.SignerCertificate) { $s.SignerCertificate.Thumbprint } \
        else { exit 1 }";
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = crate::util::hidden_command(&root.join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"));
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]).env("K4_SIGN_PATH", file).stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| "Checking the signature took too long.".to_string())?
        .map_err(|e| format!("Could not check the signature: {e}"))?;
    out.status.success().then(|| parse_signer(&String::from_utf8_lossy(&out.stdout))).flatten()
        .ok_or_else(|| "Windows could not verify the update signature.".into())
}

/// Only a thumbprint counts: a warning line from PowerShell must never pass as a signer.
fn parse_signer(text: &str) -> Option<Option<String>> {
    match text.lines().map(str::trim).rfind(|l| !l.is_empty())? {
        "UNSIGNED" => Some(None),
        l if l.len() == 40 && l.bytes().all(|b| b.is_ascii_hexdigit()) => Some(Some(l.to_ascii_uppercase())),
        _ => None,
    }
}

/// Removes what earlier updates left behind.
pub fn cleanup(dir: &Path) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let version = name.strip_prefix("K4Audio-Setup-").and_then(|n| n.strip_suffix(".exe"))
            .map(|stem| stem.split('-').next().unwrap_or(stem));
        if name.starts_with("K4Audio-Setup-") && (name.ends_with(".part") || version.is_some_and(|v| update_version(v) && !version_outdated(CURRENT, v))) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str, url: &str, digest: Option<&str>) -> Asset {
        Asset { name: name.into(), browser_download_url: url.into(), size: 10, digest: digest.map(Into::into) }
    }

    #[test]
    fn only_a_checked_installer_from_the_own_repository_counts() {
        let sum = format!("sha256:{}", "a".repeat(64));
        let name = "K4 Audio_9.0_x64-setup.exe";
        let url = "https://github.com/KartikLangwan/K4Audio/releases/download/v9.0/K4%20Audio_9.0_x64-setup.exe";
        let select = |asset: Asset| installer_of(&asset, "v9.0", "9.0");
        assert!(select(asset(name, url, Some(&sum))).is_some());
        let plain = "https://github.com/KartikLangwan/K4Audio/releases/download/v9.0/K4Audio-Setup-9.0.exe";
        assert!(select(asset("K4Audio-Setup-9.0.exe", plain, Some(&sum))).is_some());
        let dotted = "https://github.com/KartikLangwan/K4Audio/releases/download/v9.0/K4.Audio_9.0_x64-setup.exe";
        assert!(select(asset("K4.Audio_9.0_x64-setup.exe", dotted, Some(&sum))).is_some());
        assert!(select(asset("K4Audio-Setup-9.1.exe", plain, Some(&sum))).is_none());
        assert!(select(asset(name, url, None)).is_none());
        assert!(select(asset(name, url, Some("sha256:zz"))).is_none());
        assert!(select(asset("K4Audio-Setup-9.0.exe", url, Some(&sum))).is_none());
        assert!(select(asset(name, &url.replace("v9.0", "v9.1"), Some(&sum))).is_none());
        assert!(select(asset(name, &url.replace("KartikLangwan", "AnotherOwner"), Some(&sum))).is_none());
        let mut empty = asset(name, url, Some(&sum));
        empty.size = 0;
        assert!(select(empty).is_none());
    }

    #[test]
    fn describes_a_release() {
        let r = Release { tag_name: "v99.0.1".into(), body: Some("Intro\n- old\n## What's new\n- **Fast** `start`\n* Dock\ntext".into()), assets: vec![] };
        let u = describe(r, true);
        assert!(u.newer && !u.installable);
        assert_eq!(u.notes, "• Fast start\n• Dock");
        assert!(!describe(Release { tag_name: "nonsense!".into(), body: None, assets: vec![] }, true).newer);
    }

    #[test]
    fn website_only_for_portable_and_legacy_release_assets() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let legacy = || asset("K4Audio-Setup-99.0.0.exe", "https://github.com/KartikLangwan/K4Audio/releases/download/v99.0.0/K4Audio-Setup-99.0.0.exe", Some(&digest));
        let nsis = || asset("K4 Audio_99.0.0_x64-setup.exe", "https://github.com/KartikLangwan/K4Audio/releases/download/v99.0.0/K4%20Audio_99.0.0_x64-setup.exe", Some(&digest));
        let describe_with = |assets, installed| describe(Release { tag_name: "v99.0.0".into(), body: None, assets }, installed);
        assert!(describe_with(vec![legacy(), nsis()], true).installable);
        // From 2.14.30 the plain K4Audio-Setup name is the Rust installer too.
        assert!(describe_with(vec![legacy()], true).installable);
        assert!(!describe_with(vec![legacy(), nsis()], false).installable);
    }

    #[tokio::test]
    async fn download_verifies_bytes_and_can_cancel_a_stalled_body() {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpListener;

        for (case, checksum, cancel) in [
            ("complete", format!("{:x}", Sha256::digest(b"test")), false),
            ("mismatch", "0".repeat(64), false),
            ("cancel", format!("{:x}", Sha256::digest(b"test")), true),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0; 1024];
                assert!(stream.read(&mut request).await.unwrap() > 0);
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nte").await.unwrap();
                if cancel {
                    let _ = stream.read(&mut request).await;
                } else {
                    stream.write_all(b"st").await.unwrap();
                }
            });
            let installer = Installer { url, sha256: checksum, size: 4 };
            let path = std::env::temp_dir().join(format!("k4-updater-{}-{case}.exe", std::process::id()));
            let staged = StagedInstaller { path: path.clone(), launched: false };
            let out = tokio::fs::File::create(&path).await.unwrap();
            let (tx, mut rx) = oneshot::channel();
            let tx = Mutex::new(Some(tx));
            let client = reqwest::Client::new();
            let result = tokio::time::timeout(std::time::Duration::from_secs(5), fetch(&client, &installer, out, &mut rx, |_| {
                // Cancel after getting the first bytes, while the server holds the rest.
                if cancel {
                    if let Some(tx) = crate::util::lock(&tx).take() {
                        let _ = tx.send(());
                    }
                }
            })).await;
            if cancel {
                assert_eq!(result.unwrap().unwrap_err(), "Update canceled");
                server.abort();
            } else {
                assert_eq!(result.unwrap().is_ok(), case == "complete");
                server.await.unwrap();
            }
            drop(staged);
            assert!(!path.exists());
        }
    }

    #[test]
    fn signer_lines_are_strict() {
        let thumb = "ab".repeat(20);
        assert_eq!(parse_signer("warning\nUNSIGNED\r\n"), Some(None));
        assert_eq!(parse_signer(&thumb), Some(Some(thumb.to_uppercase())));
        assert_eq!(parse_signer("something else"), None);
        assert_eq!(parse_signer(""), None);
    }
}
