//! Tipos del análisis de un enlace y su interpretación.

pub mod error;
pub mod gallery;
pub mod ytdlp;

use std::time::Duration;

use crate::config::{Config, Session};
use crate::engines::process::{self, CancelFlag, RunError};
use crate::engines::{Engine, Engines};
use crate::i18n::{fill, t};
use crate::link::{Link, Site};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub author: Option<String>,
    pub duration: Option<u32>,
    pub thumbnail: Option<String>,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Video { video: Vec<VideoOption>, audio: Vec<AudioEntry> },
    Gallery(Vec<Item>),
}

impl Default for Content {
    fn default() -> Self {
        Content::Gallery(Vec::new())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoOption {
    pub height: u32,
    pub label: String,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioOption {
    Mp3(u32),
    M4a,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioEntry {
    pub kind: AudioOption,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Posición en la publicación, empezando en 1.
    pub index: usize,
    pub kind: ItemKind,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Image,
    Video,
    Gif,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    NeedsLogin,
    Unsupported,
    Offline,
    Outdated,
    Playlist,
    /// La web respondió que no (403).
    Blocked,
    RateLimited,
    /// No se pudieron leer las cookies del navegador elegido.
    Cookies,
    Engine(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    YtDlp,
    Gallery,
}

pub fn order(link: &Link) -> Vec<Backend> {
    use Backend::{Gallery, YtDlp};
    let path = path_of(&link.url);
    match link.site {
        Site::YouTube | Site::Twitch | Site::Vimeo | Site::Dailymotion | Site::SoundCloud
        | Site::LinkedIn | Site::Other => vec![YtDlp],
        Site::Reddit | Site::Facebook | Site::Snapchat => vec![YtDlp, Gallery],
        // gallery-dl primero: trae fotos, vídeos y GIFs. yt-dlp queda de reserva.
        Site::X => vec![Gallery, YtDlp],
        Site::Instagram if path.starts_with("/reel") => vec![YtDlp, Gallery],
        Site::TikTok if !path.contains("/photo/") => vec![YtDlp, Gallery],
        Site::Instagram | Site::TikTok | Site::Pinterest | Site::Bluesky | Site::Tumblr => {
            vec![Gallery, YtDlp]
        }
        Site::Threads => Vec::new(),
    }
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or("")
}

fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    path.split(['?', '#']).next().unwrap_or("")
}

/// Cierto si el enlace es una lista, un perfil o un tablón, no una publicación.
pub fn is_collection(link: &Link) -> bool {
    let host = host_of(&link.url);
    let path = path_of(&link.url);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let any = |names: &[&str]| parts.iter().any(|p| names.contains(p));
    // Cierto si alguno de esos tramos va seguido de un identificador.
    let with_id = |names: &[&str]| parts.windows(2).any(|w| names.contains(&w[0]));
    let numeric = |p: &&str| p.chars().all(|c| c.is_ascii_digit());
    match link.site {
        Site::YouTube => parts.first().is_some_and(|p| {
            matches!(*p, "playlist" | "channel" | "c" | "user" | "feed") || p.starts_with('@')
        }),
        Site::X => !with_id(&["status"]),
        Site::Instagram => !match parts.as_slice() {
            ["share" | "s" | "reels", _, ..] => true,
            ["stories", _, _, ..] => true,
            _ => with_id(&["p", "reel", "tv"]),
        },
        // Los enlaces cortos (vm., vt., /t/) apuntan siempre a una publicación.
        Site::TikTok => parts.len() == 1 && parts[0].starts_with('@'),
        Site::Reddit => host.ends_with("reddit.com") && !any(&["comments", "s", "gallery"]),
        Site::Pinterest => !host.ends_with("pin.it") && !any(&["pin"]),
        Site::Bluesky => !any(&["post"]),
        // blog.tumblr.com/post/ID o tumblr.com/blog/ID
        Site::Tumblr => !(with_id(&["post"]) || parts.get(1).is_some_and(numeric)),
        Site::Facebook => {
            !host.ends_with("fb.watch")
                && !any(&["videos", "reel", "watch", "share", "photo", "photos", "posts", "story.php",
                    "permalink.php", "photo.php"])
        }
        Site::Snapchat => !with_id(&["spotlight"]),
        _ => false,
    }
}

pub fn session_args(session: &Session) -> Vec<String> {
    match session {
        Session::None => Vec::new(),
        Session::Browser(browser) => vec!["--cookies-from-browser".into(), browser.argument()],
        Session::CookiesFile(file) => vec!["--cookies".into(), file.display().to_string()],
    }
}

fn probe_args(backend: Backend, link: &Link, config: &Config, engines: &Engines) -> Vec<String> {
    let mut args: Vec<String> = match backend {
        Backend::YtDlp => ["-J", "--no-playlist", "--flat-playlist", "--no-warnings", "--ignore-config", "--encoding", "utf-8"]
            .map(String::from)
            .to_vec(),
        Backend::Gallery => ["-j", "--range", "1-50", "--config-ignore"].map(String::from).to_vec(),
    };
    if backend == Backend::YtDlp
        && let Some(deno) = engines.path(Engine::Deno) {
            args.extend(["--js-runtimes".into(), format!("deno:{}", deno.display())]);
        }
    args.extend(session_args(&config.session));
    args.extend(["--".into(), link.url.clone()]);
    args
}

fn weight(error: &ProbeError) -> u8 {
    match error {
        ProbeError::Unsupported => 0,
        ProbeError::Engine(_) => 1,
        ProbeError::Outdated => 2,
        ProbeError::Playlist => 3,
        ProbeError::Blocked => 4,
        ProbeError::RateLimited => 5,
        ProbeError::NeedsLogin => 6,
        ProbeError::Cookies => 7,
        ProbeError::Offline => 8,
    }
}

/// De dos fallos se muestra el que más ayuda a arreglarlo.
fn worst(a: ProbeError, b: ProbeError) -> ProbeError {
    if weight(&b) > weight(&a) { b } else { a }
}

/// El segundo dato de un fallo es el texto original del motor, para copiarlo.
pub fn probe(
    link: &Link,
    config: &Config,
    engines: &Engines,
    cancel: &CancelFlag,
) -> Result<(Media, Backend), (ProbeError, String)> {
    let mut detail = String::new();
    attempt(link, config, engines, cancel, &mut detail).map_err(|e| (e, detail))
}

fn attempt(
    link: &Link,
    config: &Config,
    engines: &Engines,
    cancel: &CancelFlag,
    detail: &mut String,
) -> Result<(Media, Backend), ProbeError> {
    if is_collection(link) {
        return Err(ProbeError::Playlist);
    }
    let mut queue = order(link);
    let mut failure = ProbeError::Unsupported;
    let mut next = 0;
    while next < queue.len() {
        let backend = queue[next];
        next += 1;
        let engine = match backend {
            Backend::YtDlp => Engine::YtDlp,
            Backend::Gallery => Engine::GalleryDl,
        };
        let exe = engines
            .path(engine)
            .ok_or_else(|| ProbeError::Engine(fill(t().missing, engine.name())))?;
        let mut command = process::command(&exe);
        command.args(probe_args(backend, link, config, engines));
        let mut json = String::new();
        let output = process::run(command, cancel, Some(Duration::from_secs(60)), &mut |line| {
            json.push_str(line);
            json.push('\n');
        });
        let output = match output {
            Ok(output) => output,
            Err(RunError::Cancelled) => return Err(ProbeError::Engine(t().cancelled.into())),
            Err(RunError::TimedOut) => {
                failure = worst(failure, ProbeError::Engine(t().slow.into()));
                continue;
            }
            Err(RunError::Spawn(e)) => return Err(ProbeError::Engine(e)),
        };
        detail.push_str(&format!("[{}] {}\n{}", engine.name(), link.url, output.stderr));
        if backend == Backend::Gallery && json.contains("\"error\"") {
            detail.push_str(&json);
        }
        let parsed = match backend {
            Backend::YtDlp if !output.success => Err(error::classify(&output.stderr)),
            Backend::YtDlp => ytdlp::parse(&json),
            Backend::Gallery if gallery::needs_ytdlp(&json) => {
                if !queue.contains(&Backend::YtDlp) {
                    queue.push(Backend::YtDlp);
                }
                continue;
            }
            Backend::Gallery => match gallery::parse(&json) {
                Err(ProbeError::Unsupported) if !output.stderr.trim().is_empty() && !output.success => {
                    Err(error::classify(&output.stderr))
                }
                other => other,
            },
        };
        match parsed {
            Ok(media) => return Ok((media, backend)),
            Err(ProbeError::Offline) => return Err(ProbeError::Offline),
            Err(e) => failure = worst(failure, e),
        }
    }
    Err(failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::parse;

    /// `MULTIDOWN_LINKS="url url …" cargo test sondeo_real -- --ignored --nocapture`
    #[test]
    #[ignore = "usa internet y los motores instalados"]
    fn sondeo_real() {
        let engines = Engines::new(Engines::default_root());
        let config = Config { dest: ".".into(), session: Session::None };
        for url in std::env::var("MULTIDOWN_LINKS").unwrap_or_default().split_whitespace() {
            let link = parse(url).unwrap();
            let start = std::time::Instant::now();
            let result = match probe(&link, &config, &engines, &CancelFlag::default()) {
                Ok((media, backend)) => match media.content {
                    Content::Video { video, audio } => format!(
                        "OK {backend:?} video {:?} audio {}",
                        video.iter().map(|v| v.label.clone()).collect::<Vec<_>>(),
                        audio.len()
                    ),
                    Content::Gallery(items) => format!(
                        "OK {backend:?} galeria {:?}",
                        items.iter().map(|i| i.kind).collect::<Vec<_>>()
                    ),
                },
                Err((error, detail)) => {
                    let line = detail.lines().find(|l| l.contains("rror")).unwrap_or("");
                    format!("FALLO {error:?} {}", line.chars().take(160).collect::<String>())
                }
            };
            println!("{:?} {:>5} ms  {url}\n    {result}", link.site, start.elapsed().as_millis());
        }
    }

    #[test]
    fn orden_por_sitio_y_ruta() {
        use Backend::{Gallery as G, YtDlp as Y};
        for (url, expected) in [
            ("https://youtu.be/a", vec![Y]),
            ("https://example.com/v", vec![Y]),
            ("https://x.com/a/status/1", vec![G, Y]),
            ("https://www.reddit.com/r/a/comments/b/c", vec![Y, G]),
            ("https://www.instagram.com/reel/a/", vec![Y, G]),
            ("https://www.instagram.com/p/a/", vec![G, Y]),
            ("https://www.tiktok.com/@a/video/1", vec![Y, G]),
            ("https://www.tiktok.com/@a/photo/1", vec![G, Y]),
            ("https://www.pinterest.com/pin/1/", vec![G, Y]),
            ("https://threads.net/@a/post/b", vec![]),
        ] {
            assert_eq!(order(&parse(url).unwrap()), expected, "{url}");
        }
    }

    #[test]
    fn listas_y_perfiles_no_se_descargan() {
        for url in [
            "https://www.youtube.com/playlist?list=abc",
            "https://www.youtube.com/@canal",
            "https://x.com/NASA",
            "https://x.com/NASA/media",
            "https://www.instagram.com/nasa/",
            "https://www.tiktok.com/@a",
            "https://www.reddit.com/r/EarthPorn/top/",
            "https://www.pinterest.com/alguien/tablon/",
            "https://bsky.app/profile/bsky.app",
            "https://x.com/i/lists/123",
            "https://www.instagram.com/nasa/reels/",
            "https://www.instagram.com/stories/nasa/",
            "https://staff.tumblr.com/",
            "https://staff.tumblr.com/tagged/a",
            "https://www.tumblr.com/staff",
            "https://www.facebook.com/nasa",
            "https://www.snapchat.com/add/alguien",
        ] {
            assert!(is_collection(&parse(url).unwrap()), "{url}");
        }
        for url in [
            "https://www.youtube.com/watch?v=a&list=b",
            "https://youtu.be/a",
            "https://www.youtube.com/shorts/a",
            "https://x.com/a/status/1",
            "https://www.instagram.com/p/a/",
            "https://www.instagram.com/stories/a/1/",
            "https://www.tiktok.com/@a/video/1",
            "https://vm.tiktok.com/ZM1/",
            "https://www.reddit.com/r/a/s/xyz",
            "https://v.redd.it/a",
            "https://pin.it/a",
            "https://bsky.app/profile/a/post/b",
            "https://x.com/i/status/1",
            "https://www.instagram.com/nasa/p/abc/",
            "https://www.instagram.com/reels/abc/",
            "https://staff.tumblr.com/post/180928042190",
            "https://www.tumblr.com/staff/180928042190/titulo",
            "https://www.facebook.com/watch/?v=1",
            "https://www.facebook.com/nasa/videos/1",
            "https://www.facebook.com/reel/1",
            "https://www.facebook.com/photo.php?fbid=1",
            "https://fb.watch/abc",
            "https://www.snapchat.com/spotlight/abc",
        ] {
            assert!(!is_collection(&parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn argumentos_de_cada_motor() {
        let link = parse("https://youtu.be/a").unwrap();
        let config = Config { dest: ".".into(), session: Session::None };
        let engines = Engines::new("C:/no".into());
        let y = probe_args(Backend::YtDlp, &link, &config, &engines);
        assert!(["-J", "--no-playlist", "--flat-playlist", "--ignore-config"].iter().all(|a| y.iter().any(|b| b == a)), "{y:?}");
        assert_eq!(&y[y.len() - 2..], ["--", "https://youtu.be/a"]);
        let g = probe_args(Backend::Gallery, &link, &config, &engines);
        assert!(g.windows(2).any(|w| w == ["--range", "1-50"]));
        assert!(g.iter().any(|a| a == "-j"));
    }

    #[test]
    fn cookies_segun_sesion() {
        use crate::config::Browser;
        assert!(session_args(&Session::None).is_empty());
        for (browser, name) in [(Browser::Firefox, "firefox"), (Browser::Edge, "edge"), (Browser::Brave, "brave")] {
            assert_eq!(session_args(&Session::Browser(browser)), ["--cookies-from-browser", name]);
        }
        // Los derivados de Firefox se leen indicando su carpeta de perfiles.
        let zen = session_args(&Session::Browser(Browser::Zen));
        assert!(zen[1].starts_with("firefox:") && zen[1].contains(if cfg!(windows) { "Profiles" } else { ".zen" }), "{zen:?}");
        assert_eq!(session_args(&Session::CookiesFile("c.txt".into())), ["--cookies", "c.txt"]);
    }

    #[test]
    fn needs_login_gana_a_unsupported() {
        use ProbeError::*;
        assert_eq!(worst(NeedsLogin, Unsupported), NeedsLogin);
        assert_eq!(worst(Unsupported, NeedsLogin), NeedsLogin);
        assert_eq!(worst(Unsupported, Engine("x".into())), Engine("x".into()));
        assert_eq!(worst(RateLimited, Blocked), RateLimited);
    }
}
