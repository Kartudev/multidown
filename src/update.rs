//! Actualizar la propia aplicación desde las publicaciones de GitHub.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::engines::install::find_sum;
use crate::i18n::{fill, t};

const LATEST: &str = "https://api.github.com/repos/Kartudev/multidown/releases/latest";
const DOWNLOADS: &str = "https://github.com/Kartudev/multidown/releases/download/";
/// El archivo de cada sistema dentro de la publicación.
#[cfg(windows)]
const ASSET: &str = "multidown.exe";
#[cfg(unix)]
const ASSET: &str = "multidown-linux-x86_64";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub exe_url: String,
    pub sums_url: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(all)
}

/// `None` si la publicación no es más nueva que `current`.
fn parse_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let json: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let tag = json["tag_name"].as_str().unwrap_or("");
    if numbers(tag) <= numbers(current) {
        return Ok(None);
    }
    let url = |name: &str| {
        json["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|a| a["name"] == name))
            .and_then(|a| a["browser_download_url"].as_str())
            .filter(|u| u.starts_with(DOWNLOADS))
            .map(str::to_owned)
            .ok_or_else(|| fill(t().release_without, "multidown"))
    };
    Ok(Some(Release {
        version: tag.trim_start_matches('v').to_owned(),
        exe_url: url(ASSET)?,
        sums_url: url("SHA256SUMS")?,
    }))
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .user_agent("multidown")
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build()
        .get(url)
        .call()
        .map_err(|e| e.to_string())
}

pub fn check() -> Result<Option<Release>, String> {
    check_from(VERSION)
}

fn check_from(current: &str) -> Result<Option<Release>, String> {
    parse_release(&get(LATEST)?.into_string().map_err(|e| e.to_string())?, current)
}

/// Descarga la versión nueva y la pone en el sitio de `exe` si su suma coincide.
pub fn apply(release: &Release, exe: &Path) -> Result<(), String> {
    let sums = get(&release.sums_url)?.into_string().map_err(|e| e.to_string())?;
    let expected = find_sum(&sums, ASSET).ok_or_else(|| t().no_checksum.to_owned())?;
    let mut bytes = Vec::new();
    get(&release.exe_url)?
        .into_reader()
        .take(200_000_000)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(fill(t().check_failed, "multidown"));
    }
    let new = beside(exe, "new");
    std::fs::write(&new, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    swap(exe, &new).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        e.to_string()
    })
}

fn beside(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

/// Windows deja renombrar un programa en marcha, pero no sobrescribirlo.
fn swap(exe: &Path, new: &Path) -> std::io::Result<()> {
    let old = beside(exe, "old");
    std::fs::rename(exe, &old)?;
    std::fs::rename(new, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
    })
}

/// Borra la versión apartada en la actualización anterior.
pub fn cleanup(exe: &Path) {
    // Recién reiniciada, la anterior puede tardar un instante en cerrarse.
    for _ in 0..20 {
        let old = beside(exe, "old");
        if std::fs::remove_file(&old).is_ok() || !old.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, host: &str) -> String {
        let asset = |name: &str| {
            format!(r#"{{"name":"{name}","browser_download_url":"{host}/releases/download/{tag}/{name}"}}"#)
        };
        format!(r#"{{"tag_name":"{tag}","assets":[{},{}]}}"#, asset(ASSET), asset("SHA256SUMS"))
    }

    const REPO: &str = "https://github.com/Kartudev/multidown";

    #[test]
    fn solo_una_version_mayor_es_actualizacion() {
        assert_eq!(parse_release(&release("v0.10.0", REPO), "0.9.0").unwrap().unwrap().version, "0.10.0");
        assert!(parse_release(&release("v0.2.0", REPO), "0.2.0").unwrap().is_none());
        assert!(parse_release(&release("v0.1.0", REPO), "0.2.0").unwrap().is_none());
        assert!(parse_release(&release("nightly", REPO), "0.2.0").unwrap().is_none());
    }

    #[test]
    fn solo_se_descarga_de_las_releases_del_repositorio() {
        assert!(parse_release(&release("v9.0.0", "https://github.com/otro/multidown"), "0.2.0").is_err());
        assert!(parse_release(r#"{"tag_name":"v9.0.0","assets":[]}"#, "0.2.0").is_err());
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("md-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn cambia_el_ejecutable_y_aparta_el_viejo() {
        let d = tmp("cambio");
        let exe = d.join("mi multidown.exe");
        std::fs::write(&exe, "viejo").unwrap();
        std::fs::write(d.join("nuevo"), "nuevo").unwrap();
        swap(&exe, &d.join("nuevo")).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "nuevo");
        cleanup(&exe);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    #[test]
    fn si_el_cambio_falla_queda_el_viejo() {
        let d = tmp("fallo");
        let exe = d.join("multidown.exe");
        std::fs::write(&exe, "viejo").unwrap();
        assert!(swap(&exe, &d.join("no-existe")).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "viejo");
    }

    /// Baja la última publicación de verdad sobre un archivo de pega.
    #[test]
    #[ignore = "usa internet"]
    fn actualizacion_real() {
        let found = check_from("0.0.1").unwrap().expect("hay publicaciones");
        let exe = tmp("real").join("multidown.exe");
        std::fs::write(&exe, "viejo").unwrap();
        apply(&found, &exe).unwrap();
        println!("{} {} bytes", found.version, std::fs::metadata(&exe).unwrap().len());
        let head = std::fs::read(&exe).unwrap();
        assert!(head.starts_with(b"MZ") || head.starts_with(b"\x7fELF"));
    }
}
