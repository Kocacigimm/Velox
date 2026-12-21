//! Native messaging host registration.
//!
//! Invoked by the Windows installer/uninstaller as
//! `velox-app.exe --register-native-host` / `--unregister-native-host`
//! (see `nsis-hook.nsh`). Also usable manually on any platform.

use std::path::{Path, PathBuf};

const HOST_NAME: &str = "com.velox.downloadmanager";
/// Stable Chrome/Edge/Brave extension id thanks to the fixed `key` in
/// `extension/manifest.json`.
pub const CHROME_EXTENSION_ID: &str = "lmgihhhpbbkhhclpifbknbddjjeagbfg";
const FIREFOX_EXTENSION_ID: &str = "velox@velox.local";

#[cfg(windows)]
const CHROMIUM_BROWSERS: [&str; 4] = [
    r"Google\Chrome",
    r"Microsoft\Edge",
    r"BraveSoftware\Brave-Browser",
    "Chromium",
];

fn manifest_dir() -> PathBuf {
    velox_core::default_data_dir().join("native-host")
}

fn host_executable() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("uygulama klasörü bulunamadı")?;
    let name = if cfg!(windows) {
        "velox-native-host.exe"
    } else {
        "velox-native-host"
    };
    let path = dir.join(name);
    if !path.exists() {
        return Err(format!("native host bulunamadı: {}", path.display()));
    }
    Ok(path)
}

fn write_manifest(path: &Path, value: serde_json::Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn set_registry_key(browser: &str, manifest: &Path) -> Result<(), String> {
    use std::process::Command;
    let key = format!(
        r"HKCU\Software\{}\NativeMessagingHosts\{}",
        browser, HOST_NAME
    );
    let status = Command::new("reg")
        .args(["add", &key, "/ve", "/t", "REG_SZ", "/d"])
        .arg(manifest)
        .arg("/f")
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("registry anahtarı yazılamadı: {}", key))
    }
}

#[cfg(windows)]
fn delete_registry_key(browser: &str) {
    use std::process::Command;
    let key = format!(
        r"HKCU\Software\{}\NativeMessagingHosts\{}",
        browser, HOST_NAME
    );
    let _ = Command::new("reg").args(["delete", &key, "/f"]).status();
}

/// Writes the browser manifests and registers them with each browser.
pub fn register() -> Result<(), String> {
    let host = host_executable()?;
    let dir = manifest_dir();
    let chrome_manifest = dir.join(format!("{}.json", HOST_NAME));
    let firefox_manifest = dir.join(format!("{}.firefox.json", HOST_NAME));

    write_manifest(
        &chrome_manifest,
        serde_json::json!({
            "name": HOST_NAME,
            "description": "Velox Download Manager native host",
            "path": host,
            "type": "stdio",
            "allowed_origins": [format!("chrome-extension://{}/", CHROME_EXTENSION_ID)],
        }),
    )?;
    write_manifest(
        &firefox_manifest,
        serde_json::json!({
            "name": HOST_NAME,
            "description": "Velox Download Manager native host",
            "path": host,
            "type": "stdio",
            "allowed_extensions": [FIREFOX_EXTENSION_ID],
        }),
    )?;

    #[cfg(windows)]
    {
        for browser in CHROMIUM_BROWSERS {
            set_registry_key(browser, &chrome_manifest)?;
        }
        set_registry_key("Mozilla", &firefox_manifest)?;
    }

    Ok(())
}

/// Removes the registry entries and the manifest files.
pub fn unregister() {
    #[cfg(windows)]
    {
        for browser in CHROMIUM_BROWSERS {
            delete_registry_key(browser);
        }
        delete_registry_key("Mozilla");
    }
    let _ = std::fs::remove_dir_all(manifest_dir());
}
