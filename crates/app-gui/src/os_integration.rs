use std::path::PathBuf;
use std::process::Command;

/// Launch a sibling FastStoneRS executable (e.g. `fsresizer`, `fsviewer`, `fscapture`)
/// located in the same directory as the currently running binary.
pub fn spawn_sibling(bin_name: &str, args: &[PathBuf]) -> anyhow::Result<()> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "windows")]
    let candidate = exe_dir.join(format!("{bin_name}.exe"));
    #[cfg(not(target_os = "windows"))]
    let candidate = exe_dir.join(bin_name);

    let program = if candidate.exists() {
        candidate
    } else {
        PathBuf::from(bin_name)
    };

    Command::new(program).args(args).spawn()?;
    Ok(())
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

/// Register `fsviewer` as a per-user Default Photo Viewer handler in Windows Registry
/// (`HKCU\Software\Classes` — requires no administrator privileges) and open Default Apps.
pub fn register_windows_default_viewer() -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe()?;
        let exe_str = exe.to_string_lossy().to_string();
        let prog_id = "FastStoneRS.Image";
        let cmd_val = format!("\"{exe_str}\" \"%1\"");

        let run_reg = |args: &[&str]| -> anyhow::Result<()> {
            let status = Command::new("reg").args(args).status()?;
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
        run_reg(&["add", cap_base, "/v", "ApplicationName", "/d", "FastStoneRS Viewer", "/f"])?;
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

        let _ = Command::new("cmd")
            .args(["/C", "start", "ms-settings:defaultapps"])
            .spawn();
        Ok("Registered in Windows Default Apps (HKCU). Select FastStoneRS Viewer in Settings.".into())
    }
    #[cfg(target_os = "macos")]
    {
        Ok("On macOS: Right-click any image in Finder -> Get Info -> Open With -> FastStoneRS -> Change All.".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Ok("Use your desktop environment's Default Applications settings to associate images with fsviewer.".into())
    }
}
