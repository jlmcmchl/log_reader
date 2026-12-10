use std::env::consts::{ARCH, OS};
use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::owlet::{get, version_key};

const LATEST: &str = "https://api.github.com/repos/tervay/wpilog2json/releases/latest";
const DOWNLOAD: &str = "https://github.com/tervay/wpilog2json/releases/download";

fn asset_name(os: &str, arch: &str) -> Option<String> {
    let target = match (os, arch) {
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "windows-x86_64.exe",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x86_64",
        _ => return None,
    };
    Some(format!("wpilog2json-{target}"))
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

pub fn update() -> Result<String, String> {
    let exe = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("cannot find the executable: {e}"))?;
    let old = sibling(&exe, ".old");
    let _ = fs::remove_file(&old);
    let current = env!("CARGO_PKG_VERSION");
    let release: Value = serde_json::from_slice(&get(LATEST)?)
        .map_err(|e| format!("cannot read the latest release: {e}"))?;
    let tag = release["tag_name"]
        .as_str()
        .ok_or("cannot read the latest release's version")?;
    if version_key(tag) <= version_key(current) {
        return Ok(format!("wpilog2json {current} is up to date"));
    }
    let asset = asset_name(OS, ARCH).ok_or(format!("no release binary for {OS}-{ARCH}"))?;
    eprintln!("downloading wpilog2json {tag}");
    let data = get(&format!("{DOWNLOAD}/{tag}/{asset}"))?;
    let part = sibling(&exe, ".part");
    let replace = || {
        fs::write(&part, &data)?;
        #[cfg(unix)]
        fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
        #[cfg(windows)]
        fs::rename(&exe, &old)?;
        fs::rename(&part, &exe)
    };
    replace().map_err(|e: io::Error| format!("cannot replace {}: {e}", exe.display()))?;
    Ok(format!("updated wpilog2json {current} -> {tag}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_match_release_targets() {
        assert_eq!(
            asset_name("linux", "x86_64").unwrap(),
            "wpilog2json-linux-x86_64"
        );
        assert_eq!(
            asset_name("linux", "aarch64").unwrap(),
            "wpilog2json-linux-arm64"
        );
        assert_eq!(
            asset_name("windows", "x86_64").unwrap(),
            "wpilog2json-windows-x86_64.exe"
        );
        assert_eq!(
            asset_name("macos", "aarch64").unwrap(),
            "wpilog2json-macos-arm64"
        );
        assert_eq!(
            asset_name("macos", "x86_64").unwrap(),
            "wpilog2json-macos-x86_64"
        );
        assert!(asset_name("windows", "aarch64").is_none());
    }
}
