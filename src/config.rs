//! Carpeta de destino y sesión elegida.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Session {
    #[default]
    None,
    Firefox,
    CookiesFile(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub dest: PathBuf,
    pub session: Session,
}

impl Config {
    pub fn load_from(path: &Path) -> Config {
        let mut config: Config = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| Config { dest: default_dest(), session: Session::None });
        if !config.dest.is_dir() {
            config.dest = default_dest();
        }
        config
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

pub fn default_dest() -> PathBuf {
    dirs::download_dir().unwrap_or_else(std::env::temp_dir)
}

pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("multidown")
        .join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("md-config-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ida_y_vuelta() {
        let d = tmp("ida");
        let c = Config { dest: d.clone(), session: Session::Firefox };
        c.save_to(&d.join("sub/config.json")).unwrap();
        assert_eq!(Config::load_from(&d.join("sub/config.json")), c);
    }

    #[test]
    fn archivo_roto_da_valores_por_defecto() {
        let d = tmp("roto");
        std::fs::write(d.join("config.json"), "{{{").unwrap();
        let c = Config::load_from(&d.join("config.json"));
        assert_eq!(c, Config { dest: default_dest(), session: Session::None });
    }

    #[test]
    fn destino_inexistente_vuelve_a_descargas() {
        let d = tmp("destino");
        let c = Config { dest: d.join("no-existe"), session: Session::Firefox };
        c.save_to(&d.join("config.json")).unwrap();
        let l = Config::load_from(&d.join("config.json"));
        assert_eq!((l.dest, l.session), (default_dest(), Session::Firefox));
    }
}
