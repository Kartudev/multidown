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

    /// Carpetas donde puede estar el perfil. En Windows, `local` y `roaming` son
    /// AppData; en Linux, `~/.config` y `~`.
    fn profiles(self, local: &Path, roaming: &Path) -> Vec<PathBuf> {
        let at = |base: &Path, parts: &[&str]| vec![parts.iter().fold(base.to_path_buf(), |p, s| p.join(s))];
        if cfg!(windows) {
            return match self {
                Browser::Firefox => at(roaming, &["Mozilla", "Firefox", "Profiles"]),
                Browser::LibreWolf => at(roaming, &["librewolf", "Profiles"]),
                Browser::Waterfox => at(roaming, &["Waterfox", "Profiles"]),
                Browser::Zen => at(roaming, &["zen", "Profiles"]),
                Browser::Chrome => at(local, &["Google", "Chrome", "User Data"]),
                Browser::Edge => at(local, &["Microsoft", "Edge", "User Data"]),
                Browser::Brave => at(local, &["BraveSoftware", "Brave-Browser", "User Data"]),
                Browser::Opera => at(roaming, &["Opera Software", "Opera Stable"]),
                Browser::Vivaldi => at(local, &["Vivaldi", "User Data"]),
                Browser::Chromium => at(local, &["Chromium", "User Data"]),
            };
        }
        match self {
            // Ubuntu instala Firefox como snap; hay quien lo tiene en Flatpak.
            Browser::Firefox => vec![
                roaming.join(".mozilla/firefox"),
                roaming.join("snap/firefox/common/.mozilla/firefox"),
                roaming.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
            ],
            Browser::LibreWolf => at(roaming, &[".librewolf"]),
            Browser::Waterfox => at(roaming, &[".waterfox"]),
            Browser::Zen => at(roaming, &[".zen"]),
            Browser::Chrome => at(local, &["google-chrome"]),
            Browser::Edge => at(local, &["microsoft-edge"]),
            Browser::Brave => at(local, &["BraveSoftware", "Brave-Browser"]),
            Browser::Opera => at(local, &["opera"]),
            Browser::Vivaldi => at(local, &["vivaldi"]),
            Browser::Chromium => at(local, &["chromium"]),
        }
    }

    /// Valor de `--cookies-from-browser`.
    pub fn argument(self) -> String {
        match self {
            // Los motores no los conocen: son un Firefox con otra carpeta.
            Browser::LibreWolf | Browser::Waterfox | Browser::Zen => {
                let (local, roaming) = data_dirs();
                format!("firefox:{}", self.profiles(&local, &roaming)[0].display())
            }
            _ => self.name().to_ascii_lowercase(),
        }
    }

    /// Reconoce el programa de una orden registrada en Windows.
    #[cfg(windows)]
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
            .filter(|b| programs.contains(b) && b.profiles(local, roaming).iter().any(|p| p.is_dir()))
            .collect()
    }

    /// Mira el registro y si existe la carpeta del perfil; no lee nada de ella.
    #[cfg(windows)]
    pub fn installed() -> Vec<Browser> {
        let (local, roaming) = data_dirs();
        let programs: Vec<Browser> =
            crate::registry::browser_commands().iter().filter_map(|c| Browser::from_command(c)).collect();
        Browser::installed_in(&local, &roaming, &programs)
    }

    /// Programa que lo lanza en Linux: el nombre de su ejecutable.
    #[cfg(unix)]
    pub fn from_program(name: &str) -> Option<Browser> {
        match name {
            "firefox" | "firefox-esr" => Some(Browser::Firefox),
            "librewolf" => Some(Browser::LibreWolf),
            "waterfox" => Some(Browser::Waterfox),
            "zen" | "zen-browser" => Some(Browser::Zen),
            "google-chrome" | "google-chrome-stable" => Some(Browser::Chrome),
            "microsoft-edge" | "microsoft-edge-stable" => Some(Browser::Edge),
            "brave" | "brave-browser" => Some(Browser::Brave),
            "opera" => Some(Browser::Opera),
            "vivaldi" | "vivaldi-stable" => Some(Browser::Vivaldi),
            "chromium" | "chromium-browser" => Some(Browser::Chromium),
            _ => None,
        }
    }

    /// Mira qué ejecutables hay en el PATH y si existe la carpeta del perfil.
    #[cfg(unix)]
    pub fn installed() -> Vec<Browser> {
        let (local, roaming) = data_dirs();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let programs: Vec<Browser> = std::env::split_paths(&path)
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| Browser::from_program(entry.file_name().to_str()?))
            .collect();
        Browser::installed_in(&local, &roaming, &programs)
    }
}

#[cfg(windows)]
fn data_dirs() -> (PathBuf, PathBuf) {
    let temp = std::env::temp_dir;
    (dirs::data_local_dir().unwrap_or_else(temp), dirs::config_dir().unwrap_or_else(temp))
}

#[cfg(unix)]
fn data_dirs() -> (PathBuf, PathBuf) {
    let temp = std::env::temp_dir;
    (dirs::config_dir().unwrap_or_else(temp), dirs::home_dir().unwrap_or_else(temp))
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

    #[cfg(windows)]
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

    /// Carpeta de perfil de cada sistema.
    fn profile_dir(base: &Path, windows: &str, linux: &str) -> PathBuf {
        base.join(if cfg!(windows) { windows } else { linux })
    }

    #[test]
    fn un_perfil_sin_programa_no_se_ofrece() {
        let d = tmp("restos");
        std::fs::create_dir_all(profile_dir(&d.join("local"), "Microsoft/Edge/User Data", "microsoft-edge")).unwrap();
        std::fs::create_dir_all(profile_dir(&d.join("roaming"), "zen/Profiles", ".zen")).unwrap();
        let found = Browser::installed_in(&d.join("local"), &d.join("roaming"), &[Browser::Edge, Browser::Chrome]);
        assert_eq!(found, [Browser::Edge]);
    }

    #[test]
    fn solo_se_ofrecen_los_navegadores_con_perfil() {
        let d = tmp("navegadores");
        let (local, roaming) = (d.join("local"), d.join("roaming"));
        std::fs::create_dir_all(profile_dir(&local, "Microsoft/Edge/User Data", "microsoft-edge")).unwrap();
        std::fs::create_dir_all(profile_dir(&roaming, "zen/Profiles", ".zen")).unwrap();
        assert_eq!(Browser::installed_in(&local, &roaming, &Browser::ALL), [Browser::Zen, Browser::Edge]);
    }

    #[cfg(unix)]
    #[test]
    fn firefox_tambien_se_busca_en_snap_y_flatpak() {
        let d = tmp("snap");
        std::fs::create_dir_all(d.join("home/snap/firefox/common/.mozilla/firefox")).unwrap();
        let found = Browser::installed_in(&d.join("config"), &d.join("home"), &[Browser::Firefox]);
        assert_eq!(found, [Browser::Firefox]);
    }

    #[cfg(unix)]
    #[test]
    fn reconoce_el_navegador_por_su_ejecutable() {
        for (name, expected) in [
            ("firefox", Some(Browser::Firefox)),
            ("google-chrome-stable", Some(Browser::Chrome)),
            ("chromium-browser", Some(Browser::Chromium)),
            ("brave-browser", Some(Browser::Brave)),
            ("microsoft-edge", Some(Browser::Edge)),
            ("xdg-open", None),
        ] {
            assert_eq!(Browser::from_program(name), expected, "{name}");
        }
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
