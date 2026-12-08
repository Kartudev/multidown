//! Carpeta de destino y sesión elegida.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Navegadores cuyas cookies saben leer los motores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Browser {
    Firefox,
    LibreWolf,
    Waterfox,
    Zen,
    Chrome,
    Edge,
    Brave,
    Opera,
    Vivaldi,
    Chromium,
}

impl Browser {
    /// Primero los de la familia Firefox, que en Windows sí se dejan leer.
    pub const ALL: [Browser; 10] = [
        Browser::Firefox, Browser::LibreWolf, Browser::Waterfox, Browser::Zen, Browser::Chrome,
        Browser::Edge, Browser::Brave, Browser::Opera, Browser::Vivaldi, Browser::Chromium,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Browser::Firefox => "Firefox",
            Browser::LibreWolf => "LibreWolf",
            Browser::Waterfox => "Waterfox",
            Browser::Zen => "Zen",
            Browser::Chrome => "Chrome",
            Browser::Edge => "Edge",
            Browser::Brave => "Brave",
            Browser::Opera => "Opera",
            Browser::Vivaldi => "Vivaldi",
            Browser::Chromium => "Chromium",
        }
    }

    fn profile(self, local: &Path, roaming: &Path) -> PathBuf {
        match self {
            Browser::Firefox => roaming.join("Mozilla/Firefox/Profiles"),
            Browser::LibreWolf => roaming.join("librewolf/Profiles"),
            Browser::Waterfox => roaming.join("Waterfox/Profiles"),
            Browser::Zen => roaming.join("zen/Profiles"),
            Browser::Chrome => local.join("Google/Chrome/User Data"),
            Browser::Edge => local.join("Microsoft/Edge/User Data"),
            Browser::Brave => local.join("BraveSoftware/Brave-Browser/User Data"),
            Browser::Opera => roaming.join("Opera Software/Opera Stable"),
            Browser::Vivaldi => local.join("Vivaldi/User Data"),
            Browser::Chromium => local.join("Chromium/User Data"),
        }
    }

    /// Valor de `--cookies-from-browser`.
    pub fn argument(self) -> String {
        match self {
            // Los motores no los conocen: son un Firefox con otra carpeta.
            Browser::LibreWolf | Browser::Waterfox | Browser::Zen => {
                let (local, roaming) = data_dirs();
                format!("firefox:{}", self.profile(&local, &roaming).display())
            }
            _ => self.name().to_ascii_lowercase(),
        }
    }

    /// Reconoce el programa de una orden registrada en Windows.
    pub fn from_command(command: &str) -> Option<Browser> {
        let command = command.to_ascii_lowercase();
        let end = command.find(".exe")?;
        let path = command[..end].trim_start_matches('"');
        let name = path.rsplit(['\\', '/']).next()?;
        match name {
            "firefox" => Some(Browser::Firefox),
            "librewolf" => Some(Browser::LibreWolf),
            "waterfox" => Some(Browser::Waterfox),
            "zen" => Some(Browser::Zen),
            "msedge" => Some(Browser::Edge),
            "brave" => Some(Browser::Brave),
            "opera" => Some(Browser::Opera),
            "launcher" if path.contains("opera") => Some(Browser::Opera),
            "vivaldi" => Some(Browser::Vivaldi),
            "chrome" if path.contains("chromium") => Some(Browser::Chromium),
            "chrome" => Some(Browser::Chrome),
            _ => None,
        }
    }

    /// De los programas dados, los que además tienen un perfil que leer.
    pub fn installed_in(local: &Path, roaming: &Path, programs: &[Browser]) -> Vec<Browser> {
        Browser::ALL
            .into_iter()
            .filter(|b| programs.contains(b) && b.profile(local, roaming).is_dir())
            .collect()
    }

    /// Mira el registro y si existe la carpeta del perfil; no lee nada de ella.
    pub fn installed() -> Vec<Browser> {
        let (local, roaming) = data_dirs();
        let programs: Vec<Browser> =
            crate::registry::browser_commands().iter().filter_map(|c| Browser::from_command(c)).collect();
        Browser::installed_in(&local, &roaming, &programs)
    }
}

fn data_dirs() -> (PathBuf, PathBuf) {
    let temp = std::env::temp_dir;
    (dirs::data_local_dir().unwrap_or_else(temp), dirs::config_dir().unwrap_or_else(temp))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Session {
    #[default]
    None,
    Browser(Browser),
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
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|mut json| {
                // La 0.1 guardaba "Firefox" como sesión.
                if json["session"] == "Firefox" {
                    json["session"] = serde_json::json!({ "Browser": "Firefox" });
                }
                serde_json::from_value(json).ok()
            })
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
        let c = Config { dest: d.clone(), session: Session::Browser(Browser::Firefox) };
        c.save_to(&d.join("sub/config.json")).unwrap();
        assert_eq!(Config::load_from(&d.join("sub/config.json")), c);
    }

    #[test]
    fn la_sesion_de_firefox_de_la_0_1_se_conserva() {
        let d = tmp("antigua");
        let json = serde_json::json!({ "dest": d, "session": "Firefox" });
        std::fs::write(d.join("config.json"), json.to_string()).unwrap();
        let c = Config::load_from(&d.join("config.json"));
        assert_eq!(c, Config { dest: d, session: Session::Browser(Browser::Firefox) });
    }

    #[test]
    fn reconoce_el_navegador_por_su_orden_registrada() {
        for (command, expected) in [
            (r#""C:\Program Files\Mozilla Firefox\firefox.exe""#, Some(Browser::Firefox)),
            (r#""C:\Program Files\Google\Chrome\Application\chrome.exe" -- "%1""#, Some(Browser::Chrome)),
            (r"C:\Users\a\AppData\Local\Chromium\Application\chrome.exe", Some(Browser::Chromium)),
            (r#""C:\x\Microsoft\Edge\Application\msedge.exe""#, Some(Browser::Edge)),
            (r#""C:\x\Programs\Opera\opera.exe""#, Some(Browser::Opera)),
            (r#""C:\x\BraveSoftware\Application\brave.exe""#, Some(Browser::Brave)),
            (r#""C:\x\Zen Browser\zen.exe""#, Some(Browser::Zen)),
            (r"C:\Program Files\Internet Explorer\iexplore.exe", None),
        ] {
            assert_eq!(Browser::from_command(command), expected, "{command}");
        }
    }

    #[test]
    fn un_perfil_sin_programa_no_se_ofrece() {
        let d = tmp("restos");
        std::fs::create_dir_all(d.join("local/Microsoft/Edge/User Data")).unwrap();
        std::fs::create_dir_all(d.join("roaming/zen/Profiles")).unwrap();
        let found = Browser::installed_in(&d.join("local"), &d.join("roaming"), &[Browser::Edge, Browser::Chrome]);
        assert_eq!(found, [Browser::Edge]);
    }

    #[test]
    fn solo_se_ofrecen_los_navegadores_con_perfil() {
        let d = tmp("navegadores");
        let (local, roaming) = (d.join("local"), d.join("roaming"));
        std::fs::create_dir_all(local.join("Microsoft/Edge/User Data")).unwrap();
        std::fs::create_dir_all(roaming.join("zen/Profiles")).unwrap();
        assert_eq!(Browser::installed_in(&local, &roaming, &Browser::ALL), [Browser::Zen, Browser::Edge]);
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
        let c = Config { dest: d.join("no-existe"), session: Session::Browser(Browser::Firefox) };
        c.save_to(&d.join("config.json")).unwrap();
        let l = Config::load_from(&d.join("config.json"));
        assert_eq!((l.dest, l.session), (default_dest(), Session::Browser(Browser::Firefox)));
    }
}
