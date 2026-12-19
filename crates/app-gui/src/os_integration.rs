use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Helper that spawns a child command without ever flashing a Windows console window.
pub fn silent_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Launch a sibling FastStoneRS executable (e.g. `fsresizer`, `fsviewer`, `fscapture`)
/// located in the same directory as the currently running binary.
pub fn spawn_sibling(bin_name: &str, args: &[PathBuf]) -> anyhow::Result<()> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "windows")]
    let candidate = {
        let titled = match bin_name {
            "fsresizer" => "FSResizer.exe",
            "fsviewer" => "FSViewer.exe",
            "fscapture" => "FSCapture.exe",
            other => other,
        };
        let p1 = exe_dir.join(titled);
        if p1.exists() {
            p1
        } else {
            exe_dir.join(format!("{bin_name}.exe"))
        }
    };
    #[cfg(not(target_os = "windows"))]
    let candidate = exe_dir.join(bin_name);

    let program = if candidate.exists() {
        candidate
    } else {
        PathBuf::from(bin_name)
    };

    silent_command(program).args(args).spawn()?;
    Ok(())
}

/// Launch a downloaded platform installer silently/cleanly (no console window flash).
pub fn launch_installer(installer_path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        silent_command(installer_path)
            .args([
                "/SILENT",
                "/CLOSEAPPLICATIONS",
                "/RESTARTAPPLICATIONS",
                "/NORESTART",
            ])
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        // Reveal extracted update folder in Finder
        Command::new("open").arg(installer_path).spawn()?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = installer_path;
        Ok(())
    }
}

/// On macOS, opens System Settings directly to the Screen Recording privacy pane.
pub fn open_screen_recording_settings() {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
            .spawn();
    }
}

/// Open a URL in the user's default browser without flashing any console window.
pub fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = silent_command("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Register `fsviewer` as a per-user Default Photo Viewer handler in Windows Registry
/// (`HKCU\Software\Classes` — requires no administrator privileges, no console flash).
pub fn register_windows_default_viewer() -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe()?;
        let exe_str = exe.to_string_lossy().to_string();
        let prog_id = "FastStoneRS.Image";
        let cmd_val = format!("\"{exe_str}\" \"%1\"");

        let run_reg = |args: &[&str]| -> anyhow::Result<()> {
            let status = silent_command("reg").args(args).status()?;
            if !status.success() {
                anyhow::bail!("reg {:?} failed", args);
            }
            Ok(())
        };

        run_reg(&[
            "add",
            &format!("HKCU\\Software\\Classes\\{prog_id}"),
            "/ve",
            "/d",
            "FastStoneRS Image",
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!("HKCU\\Software\\Classes\\{prog_id}\\shell\\open\\command"),
            "/ve",
            "/d",
            &cmd_val,
            "/f",
        ])?;

        let cap_base = "HKCU\\Software\\FastStoneRS\\Capabilities";
        run_reg(&["add", cap_base, "/v", "ApplicationName", "/d", "FastStone Image Viewer RS", "/f"])?;
        run_reg(&[
            "add",
            cap_base,
            "/v",
            "ApplicationDescription",
            "/d",
            "FastStoneRS Pure-Rust Image Viewer",
            "/f",
        ])?;

        for ext in [
            ".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif", ".tif", ".tiff", ".jxl", ".ico",
        ] {
            run_reg(&[
                "add",
                &format!("{cap_base}\\FileAssociations"),
                "/v",
                ext,
                "/d",
                prog_id,
                "/f",
            ])?;
        }

        run_reg(&[
            "add",
            "HKCU\\Software\\RegisteredApplications",
            "/v",
            "FastStoneRS",
            "/d",
            "Software\\FastStoneRS\\Capabilities",
            "/f",
        ])?;

        open_url_in_browser("ms-settings:defaultapps");
        Ok("Registered in Windows Default Apps (HKCU). Select FastStone Image Viewer RS in Settings.".into())
    }
    #[cfg(target_os = "macos")]
    {
        Ok("On macOS: Right-click any image in Finder -> Get Info -> Open With -> FastStone Image Viewer RS -> Change All.".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Ok("Use your desktop environment's Default Applications settings to associate images with fsviewer.".into())
    }
}
