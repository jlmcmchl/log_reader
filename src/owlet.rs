use std::env::consts::{ARCH, EXE_SUFFIX, OS};
use std::fs::{self, File};
use std::io::{self, Read};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const INDEX: &str = "https://redist.ctr-electronics.com/index.json";

pub struct TempFile(pub PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn to_wpilog(hoot: &Path) -> Result<TempFile, String> {
    let owlet = owlet_path(compliancy(hoot)?)?;
    let out =
        TempFile(std::env::temp_dir().join(format!("wpilog2json-{}.wpilog", std::process::id())));
    let status = Command::new(&owlet)
        .arg(hoot)
        .arg(&out.0)
        .args(["-f", "wpilog"])
        .stdout(io::stderr())
        .status()
        .map_err(|e| format!("cannot run {}: {e}", owlet.display()))?;
    status
        .success()
        .then_some(out)
        .ok_or(format!("owlet failed with {status}"))
}

fn compliancy(hoot: &Path) -> Result<u8, String> {
    let mut head = [0; 71];
    File::open(hoot)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|_| format!("{} is not a valid hoot file", hoot.display()))?;
    match head[70] {
        ..6 => Err("hoot logs from before Phoenix 2024 are not supported".into()),
        c => Ok(c),
    }
}

pub(crate) fn version_key(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(u64::MAX))
        .collect()
}

fn platform_key(os: &str, arch: &str) -> &'static str {
    match (os, arch) {
        ("macos", _) => "macosuniversal",
        ("windows", _) => "windowsx86-64",
        (_, "aarch64") => "linuxarm64",
        _ => "linuxx86-64",
    }
}

fn pick_owlet<'a>(index: &'a Value, compliancy: u8, key: &str) -> Option<&'a Value> {
    let owlet = index["Tools"]
        .as_array()?
        .iter()
        .find(|t| t["Name"] == "owlet")?;
    owlet["Items"]
        .as_array()?
        .iter()
        .filter(|i| i["Compliancy"] == compliancy && i["Urls"][key].is_string())
        .max_by_key(|i| version_key(i["Version"].as_str().unwrap_or_default()))
}

fn owlet_path(compliancy: u8) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the executable: {e}"))?;
    let folder = exe.parent().ok_or("cannot find the executable's folder")?;
    let tail = format!("-C{compliancy}{EXE_SUFFIX}");
    let cached = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some((
                version_key(name.strip_prefix("owlet-")?.strip_suffix(&tail)?),
                e.path(),
            ))
        });
    match cached.max() {
        Some((_, path)) => Ok(path),
        None => download(folder, compliancy),
    }
}

fn download(folder: &Path, compliancy: u8) -> Result<PathBuf, String> {
    let key = platform_key(OS, ARCH);
    let index: Value = serde_json::from_slice(&get(INDEX)?)
        .map_err(|e| format!("cannot read the owlet index: {e}"))?;
    let item = pick_owlet(&index, compliancy, key).ok_or(format!(
        "no owlet release supports hoot compliancy {compliancy} on {key}"
    ))?;
    let (version, url, sha1) = (
        item["Version"].as_str().unwrap_or_default(),
        &item["Urls"][key],
        &item["Urls"][format!("{key}-sha1")],
    );
    eprintln!("downloading owlet {version} to {}", folder.display());
    let data = get(url.as_str().unwrap_or_default())?;
    if sha1
        .as_str()
        .is_none_or(|s| !s.eq_ignore_ascii_case(&sha1_smol::Sha1::from(&data).digest().to_string()))
    {
        return Err("owlet download failed its checksum".into());
    }
    let name = format!("owlet-{version}-C{compliancy}{EXE_SUFFIX}");
    let (part, path) = (folder.join(format!("{name}.part")), folder.join(name));
    let save = || {
        fs::write(&part, &data)?;
        #[cfg(unix)]
        fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
        fs::rename(&part, &path)
    };
    save().map_err(|e: io::Error| format!("cannot save owlet to {}: {e}", folder.display()))?;
    Ok(path)
}

pub(crate) fn get(url: &str) -> Result<Vec<u8>, String> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::get(url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(u64::MAX).read_to_vec())
        .map_err(|e| format!("cannot download {url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_newest_owlet_for_compliancy_and_platform() {
        let urls = json!({"linuxx86-64": "u", "linuxx86-64-sha1": "s"});
        let index = json!({"Tools": [
            {"Name": "tuner", "Items": [{"Version": "99.0.0", "Compliancy": 19, "Urls": urls}]},
            {"Name": "owlet", "Items": [
                {"Version": "26.3.0", "Compliancy": 19, "Urls": urls},
                {"Version": "26.10.0", "Compliancy": 19, "Urls": urls},
                {"Version": "26.20.0", "Compliancy": 19, "Urls": {}},
                {"Version": "26.70.0", "Compliancy": 21, "Urls": urls},
            ]},
        ]});
        assert_eq!(
            pick_owlet(&index, 19, "linuxx86-64").unwrap()["Version"],
            "26.10.0"
        );
        assert!(pick_owlet(&index, 5, "linuxx86-64").is_none());
        assert!(pick_owlet(&index, 19, "linuxarm64").is_none());
    }

    #[test]
    fn platform_keys() {
        assert_eq!(platform_key("linux", "x86_64"), "linuxx86-64");
        assert_eq!(platform_key("linux", "aarch64"), "linuxarm64");
        assert_eq!(platform_key("macos", "aarch64"), "macosuniversal");
        assert_eq!(platform_key("macos", "x86_64"), "macosuniversal");
        assert_eq!(platform_key("windows", "x86_64"), "windowsx86-64");
    }

    #[test]
    fn version_keys_compare_numerically() {
        assert!(version_key("26.10.0") > version_key("26.3.0"));
    }
}
