use std::path::{Path, PathBuf};
use std::process::Command;

pub fn is_supported_archive(path: &Path) -> bool {
    let lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".tar")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
}

fn is_zip(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .ends_with(".zip")
}

/// Extracts supported archives into a sibling subfolder named after the archive stem.
pub fn extract_archive(archive_path: &Path) -> Result<PathBuf, String> {
    if !archive_path.exists() {
        return Err("Arşiv dosyası bulunamadı.".to_string());
    }
    if !is_supported_archive(archive_path) {
        return Err("Desteklenmeyen arşiv biçimi.".to_string());
    }

    let file_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive");
    let stem = file_name
        .strip_suffix(".tar.gz")
        .or_else(|| file_name.strip_suffix(".tar.xz"))
        .or_else(|| file_name.strip_suffix(".tar.bz2"))
        .or_else(|| file_name.rsplit_once('.').map(|(s, _)| s))
        .unwrap_or(file_name);

    let parent = archive_path.parent().unwrap_or_else(|| Path::new("."));
    let dest_dir = parent.join(stem);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

    if is_zip(archive_path) {
        extract_zip(archive_path, &dest_dir)?;
    } else {
        // OS built-in `tar` (Windows 10/11, macOS, Linux) handles tar variants.
        let status = Command::new("tar")
            .arg("-xf")
            .arg(archive_path)
            .arg("-C")
            .arg(&dest_dir)
            .status()
            .map_err(|e| format!("tar çalıştırılamadı: {}", e))?;
        if !status.success() {
            return Err("Arşiv çıkarılırken hata oluştu.".to_string());
        }
    }

    Ok(dest_dir)
}

/// ZIP is special: GNU tar on Linux cannot read it, while bsdtar (Windows/macOS
/// `tar`) can. Prefer `unzip` where available and fall back to `tar`.
fn extract_zip(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let unzip = Command::new("unzip")
        .arg("-o")
        .arg(archive_path)
        .arg("-d")
        .arg(dest_dir)
        .status();

    if matches!(unzip, Ok(status) if status.success()) {
        return Ok(());
    }

    let tar = Command::new("tar")
        .arg("-xf")
        .arg(archive_path)
        .arg("-C")
        .arg(dest_dir)
        .status()
        .map_err(|e| format!("zip çıkarma aracı bulunamadı (unzip/tar): {}", e))?;

    if tar.success() {
        Ok(())
    } else {
        Err("ZIP arşivi çıkarılamadı.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("velox_archive_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detects_supported_archives() {
        assert!(is_supported_archive(Path::new("game.zip")));
        assert!(is_supported_archive(Path::new("backup.tar.gz")));
        assert!(!is_supported_archive(Path::new("video.mp4")));
    }

    #[test]
    fn extracts_tar_archive() {
        let dir = scratch_dir("tar");
        std::fs::write(dir.join("hello.txt"), b"merhaba velox").unwrap();
        let archive = dir.join("bundle.tar");
        let status = Command::new("tar")
            .arg("-cf")
            .arg(&archive)
            .arg("-C")
            .arg(&dir)
            .arg("hello.txt")
            .status()
            .unwrap();
        assert!(status.success());

        let dest = extract_archive(&archive).unwrap();
        let content = std::fs::read_to_string(dest.join("hello.txt")).unwrap();
        assert_eq!(content, "merhaba velox");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_zip_archive() {
        let dir = scratch_dir("zip");
        std::fs::write(dir.join("hello.txt"), b"zip icerik").unwrap();
        let archive = dir.join("bundle.zip");
        // Only bsdtar can create zips; on Linux GNU tar this test is skipped.
        let created = Command::new("tar")
            .arg("-a")
            .arg("-cf")
            .arg(&archive)
            .arg("-C")
            .arg(&dir)
            .arg("hello.txt")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created || !archive.exists() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let dest = extract_archive(&archive).unwrap();
        let content = std::fs::read_to_string(dest.join("hello.txt")).unwrap();
        assert_eq!(content, "zip icerik");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
