use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{bounded, Receiver};
use egui::{RichText, ScrollArea, Vec2};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::i18n::{t, Lang};
use crate::os_integration::{launch_installer, open_url_in_browser};
use crate::theme::{palette, Skin};
use crate::widgets::win32_button;

pub const REPO_SLUG: &str = "Xuisuki/faststone-rs";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sha256sums_url: Option<String>,
}

#[derive(Debug, Clone)]
enum CheckOutcome {
    UpdateAvailable(UpdateInfo),
    UpToDate(String),
    Error(String),
}

#[derive(Debug, Clone)]
enum DownloadOutcome {
    ReadyToInstall(PathBuf),
    Error(String),
}

pub struct AutoUpdater {
    pub show_dialog: bool,
    silent_check: bool,
    checking: bool,
    downloading: bool,
    pub available: Option<UpdateInfo>,
    pub status_text: String,
    pub should_exit_for_install: bool,

    check_rx: Option<Receiver<CheckOutcome>>,
    download_rx: Option<Receiver<DownloadOutcome>>,
    dl_bytes: Arc<AtomicU64>,
    dl_total: Arc<AtomicU64>,
}

impl Default for AutoUpdater {
    fn default() -> Self {
        Self {
            show_dialog: false,
            silent_check: true,
            checking: false,
            downloading: false,
            available: None,
            status_text: String::new(),
            should_exit_for_install: false,
            check_rx: None,
            download_rx: None,
            dl_bytes: Arc::new(AtomicU64::new(0)),
            dl_total: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl AutoUpdater {
    /// Start an automatic background update check (silent = only opens modal if a newer version exists).
    pub fn check_now(&mut self, silent: bool) {
        if self.checking || self.downloading {
            return;
        }
        self.silent_check = silent;
        self.checking = true;
        if !silent {
            self.show_dialog = true;
            self.status_text = String::new();
        }
        let (tx, rx) = bounded(1);
        self.check_rx = Some(rx);

        std::thread::spawn(move || {
            if silent {
                // Keep app startup instant; wait slightly before making HTTPS call
                std::thread::sleep(Duration::from_secs(2));
            }
            let outcome = match fetch_latest_release() {
                Ok(Some(info)) => CheckOutcome::UpdateAvailable(info),
                Ok(None) => CheckOutcome::UpToDate(CURRENT_VERSION.to_string()),
                Err(e) => CheckOutcome::Error(e.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(ref rx) = self.check_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.checking = false;
                self.check_rx = None;
                match outcome {
                    CheckOutcome::UpdateAvailable(info) => {
                        self.available = Some(info);
                        self.show_dialog = true;
                        self.status_text.clear();
                    }
                    CheckOutcome::UpToDate(ver) => {
                        if !self.silent_check {
                            self.status_text = format!("Up to date (v{ver})");
                        }
                    }
                    CheckOutcome::Error(e) => {
                        if !self.silent_check {
                            self.status_text = format!("Update check failed: {e}");
                        }
                    }
                }
                ctx.request_repaint();
            }
        }

        if let Some(ref rx) = self.download_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.downloading = false;
                self.download_rx = None;
                match outcome {
                    DownloadOutcome::ReadyToInstall(path) => {
                        if let Err(e) = launch_installer(&path) {
                            self.status_text = format!("Failed to launch installer: {e}");
                        } else {
                            #[cfg(target_os = "windows")]
                            {
                                // Exit immediately so Inno Setup (/CLOSEAPPLICATIONS /RESTARTAPPLICATIONS)
                                // replaces running binaries cleanly without file locks.
                                self.should_exit_for_install = true;
                            }
                            #[cfg(not(target_os = "windows"))]
                            {
                                self.status_text = format!(
                                    "Downloaded & verified -> {}",
                                    path.display()
                                );
                            }
                        }
                    }
                    DownloadOutcome::Error(e) => {
                        self.status_text = format!("Download error: {e}");
                    }
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    fn start_download(&mut self, info: UpdateInfo) {
        if self.downloading {
            return;
        }
        self.downloading = true;
        self.dl_bytes.store(0, Ordering::Relaxed);
        self.dl_total.store(info.asset_size.max(1), Ordering::Relaxed);
        self.status_text.clear();

        let dl_bytes = Arc::clone(&self.dl_bytes);
        let (tx, rx) = bounded(1);
        self.download_rx = Some(rx);

        std::thread::spawn(move || {
            let res = download_and_verify(&info, dl_bytes);
            let outcome = match res {
                Ok(path) => DownloadOutcome::ReadyToInstall(path),
                Err(e) => DownloadOutcome::Error(e.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    pub fn ui_modal(&mut self, ctx: &egui::Context, skin: Skin, lang: Lang) {
        if self.should_exit_for_install {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.show_dialog {
            return;
        }
        let p = palette(skin);
        let mut open = self.show_dialog;

        egui::Window::new(t(lang, "Обновление FastStoneRS", "FastStoneRS Update"))
            .open(&mut open)
            .resizable(false)
            .default_width(440.0)
            .show(ctx, |ui| {
                if self.checking {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t(
                            lang,
                            "Проверка новых версий на GitHub...",
                            "Checking GitHub Releases for updates...",
                        ));
                    });
                    return;
                }

                if let Some(info) = self.available.clone() {
                    ui.label(
                        RichText::new(format!(
                            "{}: v{}  →  {}",
                            t(lang, "Доступна новая версия", "New version available"),
                            CURRENT_VERSION,
                            info.version
                        ))
                        .strong()
                        .size(13.5)
                        .color(p.accent),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} ({:.1} MB)",
                            info.asset_name,
                            info.asset_size as f64 / 1_048_576.0
                        ))
                        .small()
                        .color(p.text_muted),
                    );

                    if !info.notes.trim().is_empty() {
                        ui.add_space(4.0);
                        ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                            ui.label(RichText::new(info.notes.trim()).small());
                        });
                    }

                    ui.add_space(6.0);
                    if self.downloading {
                        let done = self.dl_bytes.load(Ordering::Relaxed);
                        let tot = self.dl_total.load(Ordering::Relaxed).max(1);
                        let frac = (done as f32 / tot as f32).clamp(0.0, 1.0);
                        ui.add(egui::ProgressBar::new(frac).show_percentage().animate(true));
                        ui.label(
                            RichText::new(format!(
                                "{:.1} / {:.1} MB (SHA-256 verification enabled)",
                                done as f64 / 1_048_576.0,
                                tot as f64 / 1_048_576.0
                            ))
                            .small(),
                        );
                    } else {
                        ui.horizontal(|ui| {
                            if win32_button(
                                ui,
                                skin,
                                t(lang, "Скачать и установить", "Download & Install"),
                                Vec2::new(160.0, 26.0),
                                true,
                            )
                            .clicked()
                            {
                                self.start_download(info.clone());
                            }
                            if win32_button(
                                ui,
                                skin,
                                t(lang, "Открыть на GitHub", "Open Release Page"),
                                Vec2::new(140.0, 26.0),
                                false,
                            )
                            .clicked()
                            {
                                open_url_in_browser(&info.release_url);
                            }
                            if win32_button(
                                ui,
                                skin,
                                t(lang, "Позже", "Later"),
                                Vec2::new(72.0, 26.0),
                                false,
                            )
                            .clicked()
                            {
                                self.show_dialog = false;
                            }
                        });
                    }
                } else {
                    ui.label(format!(
                        "{} (v{CURRENT_VERSION})",
                        t(
                            lang,
                            "Установлена актуальная версия FastStoneRS",
                            "FastStoneRS is up to date"
                        )
                    ));
                }

                if !self.status_text.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&self.status_text).small().color(p.text_muted));
                }
            });

        self.show_dialog = open && self.show_dialog;
    }
}

fn http_agent(timeout_secs: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .build()
        .into()
}

fn fetch_latest_release() -> anyhow::Result<Option<UpdateInfo>> {
    let agent = http_agent(8);
    let url = format!("https://api.github.com/repos/{REPO_SLUG}/releases/latest");
    let release: GhRelease = agent
        .get(&url)
        .header("User-Agent", &format!("FastStoneRS/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_json()?;

    if !is_newer_version(&release.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let asset = select_platform_asset(&release.assets, std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| anyhow::anyhow!("No matching asset for current OS/arch in {}", release.tag_name))?;

    let sha256sums_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS"))
        .map(|a| a.browser_download_url.clone());

    Ok(Some(UpdateInfo {
        version: release.tag_name,
        release_url: release.html_url,
        notes: release.body,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        sha256sums_url,
    }))
}

fn download_and_verify(info: &UpdateInfo, progress: Arc<AtomicU64>) -> anyhow::Result<PathBuf> {
    let agent = http_agent(180);

    // 1. Fetch expected SHA-256 if SHA256SUMS is published in the release
    let expected_sha = if let Some(ref sums_url) = info.sha256sums_url {
        let text = agent
            .get(sums_url)
            .header("User-Agent", &format!("FastStoneRS/{CURRENT_VERSION}"))
            .call()?
            .body_mut()
            .read_to_string()?;
        let map = parse_sha256sums(&text);
        map.get(&info.asset_name).cloned()
    } else {
        None
    };

    // 2. Stream download to local staging folder while hashing SHA-256 on the fly
    let stage_dir = if cfg!(target_os = "windows") {
        std::env::temp_dir().join("FastStoneRS_Update")
    } else {
        dirs::download_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("FastStoneRS_Update")
    };
    std::fs::create_dir_all(&stage_dir)?;
    let target_path = stage_dir.join(&info.asset_name);

    let mut resp = agent
        .get(&info.asset_url)
        .header("User-Agent", &format!("FastStoneRS/{CURRENT_VERSION}"))
        .call()?;
    let mut reader = resp.body_mut().as_reader();
    let mut file = std::fs::File::create(&target_path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n])?;
        hasher.update(&buf[..n]);
        total += n as u64;
        progress.store(total, Ordering::Relaxed);
    }
    drop(file);

    // 3. Enforce SHA-256 match if SHA256SUMS contained an entry for this artifact
    let digest = hasher.finalize();
    let actual_hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(expected) = expected_sha {
        if !actual_hex.eq_ignore_ascii_case(&expected) {
            let _ = std::fs::remove_file(&target_path);
            anyhow::bail!(
                "SHA-256 mismatch for {}: expected {expected}, got {actual_hex}",
                info.asset_name
            );
        }
    }

    #[cfg(target_os = "macos")]
    {
        // Unpack macOS tar.gz into stage_dir so Finder opens ready-to-drag .app bundles
        if target_path.extension().and_then(|e| e.to_str()) == Some("gz") {
            let _ = std::process::Command::new("tar")
                .args(["-xzf", target_path.to_str().unwrap_or(""), "-C", stage_dir.to_str().unwrap_or("")])
                .status();
            return Ok(stage_dir);
        }
    }

    Ok(target_path)
}

pub fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn parse_sha256sums(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next()) {
            let clean_name = name.trim_start_matches('*');
            map.insert(clean_name.to_string(), hash.to_ascii_lowercase());
        }
    }
    map
}

pub fn select_platform_asset<'a>(
    assets: &'a [GhAsset],
    os: &str,
    arch: &str,
) -> Option<&'a GhAsset> {
    match os {
        "windows" => assets
            .iter()
            .find(|a| a.name.starts_with("FastStoneRS-Setup-x64") && a.name.ends_with(".exe"))
            .or_else(|| assets.iter().find(|a| a.name.ends_with(".zip") && a.name.contains("Portable"))),
        "macos" => {
            let tag = if arch == "aarch64" { "arm64" } else { "x64" };
            assets
                .iter()
                .find(|a| a.name.contains("macos") && a.name.contains(tag) && a.name.ends_with(".tar.gz"))
        }
        _ => None,
    }
}
