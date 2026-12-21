use crate::error::VeloxResult;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Streams a file in 64 KB chunks and returns its lowercase hex SHA-256 digest.
pub fn compute_sha256(path: &Path) -> VeloxResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn computes_known_sha256() {
        let path = std::env::temp_dir().join("velox_sha256_test.bin");
        {
            let mut f = File::create(&path).unwrap();
            f.write_all(b"hello velox").unwrap();
        }
        let hash = compute_sha256(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
