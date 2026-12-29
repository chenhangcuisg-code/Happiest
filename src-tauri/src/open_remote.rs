use serde::{Deserialize, Serialize};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

const CLI: &str = "/Applications/OpenRemote.app/Contents/MacOS/open-remote";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    id: String,
    name: String,
    platform: String,
    control_presence: String,
    accepts: bool,
    this_device: bool,
    in_session: bool,
}

impl Device {
    fn available(&self) -> bool {
        !self.this_device
            && self.accepts
            && !self.in_session
            && self.control_presence == "online"
            && matches!(self.platform.as_str(), "macos" | "windows" | "linux")
            && !self.id.is_empty()
            && self.id.len() <= 256
            && !self.id.starts_with('-')
            && !self.id.chars().any(char::is_control)
    }
}

fn check_window(webview: &tauri::Webview) -> Result<()> {
    crate::windows::is_workbench_window(webview.label())
        .then_some(())
        .ok_or("workbench")
}

async fn ctl(cli: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = timeout(
        Duration::from_secs(8),
        Command::new(cli)
            .arg("ctl")
            .args(args)
            .arg("-json")
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "timeout")?
    .map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => "missing",
        _ => "unavailable",
    })?;
    if !output.status.success() {
        // CLI diagnostics can include paths and account details.
        return Err(if args[0] == "devices" {
            "unavailable"
        } else {
            "rejected"
        });
    }
    Ok(output.stdout)
}

async fn devices(cli: &Path) -> Result<Vec<Device>> {
    let output = ctl(cli, &["devices"]).await?;
    let mut devices: Vec<Device> = serde_json::from_slice(&output).map_err(|_| "incompatible")?;
    devices.retain(|device| {
        !device.this_device && matches!(device.platform.as_str(), "macos" | "windows" | "linux")
    });
    Ok(devices)
}

#[tauri::command]
pub async fn open_remote_devices(webview: tauri::Webview) -> Result<Vec<Device>> {
    check_window(&webview)?;
    devices(Path::new(CLI)).await
}

#[derive(Deserialize)]
struct Receipt {
    device: String,
    phase: String,
}

async fn connect(cli: &Path, id: &str, view_only: bool) -> Result<()> {
    // OpenRemote also resolves partial names. Never forward arbitrary search strings or CLI flags.
    let latest = devices(cli).await?;
    let device = latest
        .iter()
        .find(|d| d.id == id && d.available())
        .ok_or("stale")?;
    let mut args = vec!["connect", device.id.as_str(), "-nowait"];
    if view_only {
        args.push("-view");
    }
    let output = ctl(cli, &args).await?;
    let receipt: Receipt = serde_json::from_slice(&output).map_err(|_| "uncertain")?;
    if receipt.device != id || receipt.phase != "starting" {
        return Err("uncertain");
    }
    Ok(())
}

#[tauri::command]
pub async fn open_remote_connect(
    webview: tauri::Webview,
    device_id: String,
    view_only: bool,
) -> Result<()> {
    check_window(&webview)?;
    connect(Path::new(CLI), &device_id, view_only).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn only_available_exact_ids_and_verified_receipts() {
        let root = tempfile::tempdir().unwrap();
        let cli = root.path().join("open-remote");
        fs::write(
            &cli,
            r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$*" in
  "ctl devices -json") cat devices.json ;;
  "ctl connect "*) echo "$*" >> requests
    echo '{"device":"mac-1","phase":"starting"}' ;;
  *) exit 1 ;;
esac"#,
        )
        .unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
        let data = root.path().join("devices.json");
        let log = root.path().join("requests");
        let mut device = serde_json::json!({"id":"mac-1","name":"Mini","platform":"macos",
            "thisDevice":false,"accepts":true,"controlPresence":"online","inSession":false});
        for (key, value) in [
            ("id", "-view".into()),
            ("thisDevice", true.into()),
            ("inSession", true.into()),
            ("controlPresence", "offline".into()),
            ("accepts", false.into()),
            ("platform", "ios".into()),
        ] {
            let mut blocked = device.clone();
            blocked[key] = value;
            fs::write(&data, serde_json::json!([blocked]).to_string()).unwrap();
            assert_eq!(
                connect(&cli, blocked["id"].as_str().unwrap(), false).await,
                Err("stale")
            );
        }
        fs::write(&data, serde_json::json!([device]).to_string()).unwrap();
        for key in ["Mini", "mac", "mac-1\n", "-view"] {
            assert_eq!(connect(&cli, key, false).await, Err("stale"));
        }
        assert!(!log.exists());
        connect(&cli, "mac-1", true).await.unwrap();
        connect(&cli, "mac-1", false).await.unwrap();
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            "ctl connect mac-1 -nowait -view -json\nctl connect mac-1 -nowait -json\n"
        );
        device["id"] = "mac-2".into();
        fs::write(&data, serde_json::json!([device]).to_string()).unwrap();
        assert_eq!(connect(&cli, "mac-2", true).await, Err("uncertain"));
        fs::write(data, "bad reply").unwrap();
        assert_eq!(connect(&cli, "mac-1", true).await, Err("incompatible"));
    }
}
