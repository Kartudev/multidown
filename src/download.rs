//! Descargar una opción, informando del progreso.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::config::Config;
use crate::engines::process::{self, CancelFlag, RunError};
use crate::engines::{Engine, Engines};
use crate::i18n::{fill, t};
use crate::link::Link;
use crate::probe::{AudioOption, Backend, ProbeError, error, session_args};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Video(u32),
    Audio(AudioOption),
    Thumbnail,
    Item(usize),
    AllItems,
    ItemAsGif(usize),
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u32>,
    /// Archivos terminados, en las publicaciones con varios.
    pub files: u32,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub link: Link,
    pub choice: Choice,
    pub config: Config,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Cancelled,
    Failed(ProbeError),
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub files: Vec<PathBuf>,
    /// Algo falló, pero parte se guardó.
    pub incomplete: bool,
}

const PROGRESS: &str = "download:MD|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";

fn ytdlp_args(request: &Request, engines: &Engines, into: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "--no-playlist", "--ignore-config", "--no-warnings", "--no-mtime", "--newline", "--progress",
        "--windows-filenames", "--encoding", "utf-8", "--progress-template", PROGRESS,
        "-o", "%(title).150B [%(id)s].%(ext)s",
    ]
    .map(String::from)
    .to_vec();
    let mut add = |extra: &[&str]| args.extend(extra.iter().map(|s| s.to_string()));
    add(&["-P", &into.display().to_string()]);
    if let Some(ffmpeg) = engines.path(Engine::Ffmpeg) {
        add(&["--ffmpeg-location", &ffmpeg.display().to_string()]);
    }
    if let Some(deno) = engines.path(Engine::Deno) {
        add(&["--js-runtimes", &format!("deno:{}", deno.display())]);
    }
    match request.choice {
        Choice::Video(height) => {
            let format = if height == 0 {
                "bv*+ba/b".to_owned()
            } else {
                format!("bv*[height={height}]+ba/b[height={height}]")
            };
            add(&["-f", &format, "-S", "vcodec:h264,ext", "--merge-output-format", "mp4", "--remux-video", "mp4"]);
        }
        Choice::Audio(AudioOption::Mp3(kbps)) => {
            add(&["-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", &format!("{kbps}K")]);
        }
        Choice::Audio(AudioOption::M4a) => add(&["-f", "ba[ext=m4a]/ba", "-x", "--audio-format", "m4a"]),
        Choice::Thumbnail => add(&["--skip-download", "--write-thumbnail", "--convert-thumbnails", "jpg"]),
        Choice::Item(_) | Choice::AllItems | Choice::ItemAsGif(_) => {}
    }
    args.extend(session_args(&request.config.session));
    args.extend(["--".into(), request.link.url.clone()]);
    args
}

fn gallery_args(request: &Request, into: &Path) -> Vec<String> {
    let range = match request.choice {
        Choice::Item(n) | Choice::ItemAsGif(n) => n.to_string(),
        _ => "1-50".to_owned(),
    };
    let mut args = vec![
        "--config-ignore".to_owned(),
        "--range".to_owned(),
        range,
        "-D".to_owned(),
        into.display().to_string(),
    ];
    args.extend(session_args(&request.config.session));
    args.extend(["--".into(), request.link.url.clone()]);
    args
}

fn parse_progress(line: &str) -> Option<Progress> {
    let mut parts = line.strip_prefix("MD|")?.split('|');
    let mut number = || parts.next()?.trim().parse::<f64>().ok();
    let done = number();
    let total = number();
    let speed = number();
    let eta = number();
    Some(Progress {
        done: done.unwrap_or(0.0) as u64,
        total: total.map(|t| t as u64),
        speed,
        eta: eta.map(|e| e as u32),
        files: 0,
    })
}

fn safe_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let (stem, extension) = match clean.rsplit_once('.') {
        Some((s, e)) if !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()) => (s, Some(e)),
        _ => (clean.as_str(), None),
    };
    let mut end = stem.len().min(178);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let mut stem = stem[..end].trim().trim_end_matches('.').to_owned();
    if stem.is_empty() {
        stem = "download".to_owned();
    }
    let reserved = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |p: &str| reserved.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()));
    if matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        stem.insert(0, '_');
    }
    match extension {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}

fn move_without_overwrite(file: &Path, dest: &Path) -> std::io::Result<PathBuf> {
    let name = safe_name(&file.file_name().unwrap_or_default().to_string_lossy());
    let (stem, extension) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_owned(), format!(".{e}")),
        None => (name.clone(), String::new()),
    };
    let mut target = dest.join(&name);
    let mut n = 2;
    loop {
        match rename_new(file, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                target = dest.join(format!("{stem} ({n}){extension}"));
                n += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Mueve sin reemplazar: falla con `AlreadyExists` si el destino ya existe.
#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| -> std::io::Result<Vec<u16>> {
        Ok(std::path::absolute(p)?
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect())
    };
    let (from, to) = (wide(from)?, wide(to)?);
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// `rename` reemplaza en Linux; un enlace nuevo solo se crea si el destino no existe.
#[cfg(unix)]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        // Sistemas de archivos sin enlaces (FAT, exFAT): se comprueba y se mueve.
        Err(_) if to.exists() => Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(_) => fs::rename(from, to),
    }
}

/// Carpeta de trabajo que desaparece siempre, termine como termine.
struct Workspace(PathBuf);

impl Workspace {
    fn new(dest: &Path) -> std::io::Result<Self> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        // Restos de una sesión que se cerró a mitad.
        for entry in fs::read_dir(dest)?.flatten() {
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > Duration::from_secs(24 * 3600)));
            if old && entry.file_name().to_string_lossy().starts_with(".multidown-") {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dest.join(format!(".multidown-{}-{n}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Workspace(path))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        // Windows tarda un instante en soltar los archivos de un proceso muerto.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn files_in(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_in(&path, into);
        } else if !path.extension().is_some_and(|e| e == "part" || e == "ytdl") {
            into.push(path);
        }
    }
}

fn failed(message: impl Into<String>) -> Error {
    Error::Failed(ProbeError::Engine(message.into()))
}

fn engine(engines: &Engines, engine: Engine) -> Result<PathBuf, Error> {
    engines.path(engine).ok_or_else(|| failed(fill(t().missing, engine.name())))
}

fn execute(command: Command, cancel: &CancelFlag, on_line: &mut dyn FnMut(&str)) -> Result<process::Output, Error> {
    process::run(command, cancel, None, on_line).map_err(|e| match e {
        RunError::Cancelled => Error::Cancelled,
        RunError::TimedOut => failed(t().timed_out),
        RunError::Spawn(e) => failed(e),
    })
}

/// `backend` es el motor que supo analizar el enlace.
pub fn run(
    request: &Request,
    backend: Backend,
    engines: &Engines,
    cancel: &CancelFlag,
    on: &mut dyn FnMut(Progress),
) -> Result<Outcome, Error> {
    let dest = &request.config.dest;
    let work = Workspace::new(dest).map_err(|e| failed(fill(t().cannot_write, e)))?;
    let gallery = backend == Backend::Gallery;
    let mut command = process::command(&engine(engines, if gallery { Engine::GalleryDl } else { Engine::YtDlp })?);
    command.args(if gallery {
        gallery_args(request, &work.0)
    } else {
        ytdlp_args(request, engines, &work.0)
    });
    let mut count = 0;
    let output = execute(command, cancel, &mut |line| {
        if gallery {
            // gallery-dl imprime la ruta de cada archivo terminado.
            if !line.is_empty() {
                count += 1;
                on(Progress { files: count, ..Progress::default() });
            }
        } else if let Some(progress) = parse_progress(line) {
            on(progress);
        }
    })?;

    let mut files = Vec::new();
    files_in(&work.0, &mut files);
    files.sort();
    if files.is_empty() {
        let reason = if output.stderr.trim().is_empty() { t().nothing_downloaded } else { &output.stderr };
        return Err(Error::Failed(error::classify(reason)));
    }
    if !output.success && !gallery {
        return Err(Error::Failed(error::classify(&output.stderr)));
    }
    if matches!(request.choice, Choice::ItemAsGif(_)) {
        files = vec![to_gif(&files[0], engines, cancel)?];
    }
    let files = files
        .iter()
        .map(|f| move_without_overwrite(f, dest))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(|e| failed(fill(t().cannot_save, e)))?;
    Ok(Outcome { files, incomplete: !output.success })
}

fn to_gif(video: &Path, engines: &Engines, cancel: &CancelFlag) -> Result<PathBuf, Error> {
    let gif = video.with_extension("gif");
    if video == gif {
        return Ok(gif);
    }
    let mut command = process::command(&engine(engines, Engine::Ffmpeg)?);
    command
        .args(["-y", "-v", "error", "-i"])
        .arg(video)
        .args(["-filter_complex", "split[a][b];[a]palettegen[p];[b][p]paletteuse", "-loop", "0"])
        .arg(&gif);
    let output = execute(command, cancel, &mut |_| {})?;
    if !output.success {
        return Err(failed(output.stderr));
    }
    Ok(gif)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Session;
    use crate::link::parse;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("md-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn request(choice: Choice, dest: PathBuf) -> Request {
        Request { link: parse("https://youtu.be/a").unwrap(), choice, config: Config { dest, session: Session::None } }
    }

    fn has(args: &[String], seq: &[&str]) -> bool {
        args.windows(seq.len()).any(|w| w == seq)
    }

    #[test]
    fn args_video_y_audio() {
        let e = Engines::new("C:/no".into());
        let a = ytdlp_args(&request(Choice::Video(1080), ".".into()), &e, Path::new("t"));
        assert!(has(&a, &["-f", "bv*[height=1080]+ba/b[height=1080]"]), "{a:?}");
        assert!(has(&a, &["-S", "vcodec:h264,ext"]) && has(&a, &["--merge-output-format", "mp4"]));
        assert!(has(&a, &["--", "https://youtu.be/a"]));
        let a = ytdlp_args(&request(Choice::Video(0), ".".into()), &e, Path::new("t"));
        assert!(has(&a, &["-f", "bv*+ba/b"]));
        let a = ytdlp_args(&request(Choice::Audio(AudioOption::Mp3(320)), ".".into()), &e, Path::new("t"));
        assert!(has(&a, &["-x", "--audio-format", "mp3", "--audio-quality", "320K"]), "{a:?}");
        let a = ytdlp_args(&request(Choice::Audio(AudioOption::M4a), ".".into()), &e, Path::new("t"));
        assert!(has(&a, &["-f", "ba[ext=m4a]/ba"]) && has(&a, &["--audio-format", "m4a"]));
        let a = ytdlp_args(&request(Choice::Thumbnail, ".".into()), &e, Path::new("t"));
        assert!(has(&a, &["--skip-download", "--write-thumbnail", "--convert-thumbnails", "jpg"]));
    }

    #[test]
    fn args_item() {
        let a = gallery_args(&request(Choice::Item(3), ".".into()), Path::new("t"));
        assert!(has(&a, &["--range", "3"]) && has(&a, &["-D", "t"]), "{a:?}");
        let a = gallery_args(&request(Choice::AllItems, ".".into()), Path::new("t"));
        assert!(has(&a, &["--range", "1-50"]));
    }

    #[test]
    #[ignore = "usa internet y los motores instalados"]
    fn descargas_reales() {
        let engines = Engines::new(Engines::default_root());
        let cases = [
            ("https://www.youtube.com/watch?v=jNQXAC9IVRw", Choice::Video(240)),
            ("https://www.youtube.com/watch?v=jNQXAC9IVRw", Choice::Audio(AudioOption::Mp3(192))),
            ("https://www.youtube.com/watch?v=jNQXAC9IVRw", Choice::Thumbnail),
            ("https://www.pinterest.com/pin/99360735500167749/", Choice::Item(1)),
        ];
        for (i, (url, choice)) in cases.into_iter().enumerate() {
            let dest = tmp(&format!("real{i}"));
            let config = Config { dest: dest.clone(), session: Session::None };
            let link = parse(url).unwrap();
            let (_, backend) = crate::probe::probe(&link, &config, &engines, &CancelFlag::default()).unwrap();
            let out = run(&Request { link, choice, config }, backend, &engines, &CancelFlag::default(), &mut |_| {}).unwrap();
            println!("{choice:?}: {:?} {} bytes", out.files[0].file_name().unwrap(), fs::metadata(&out.files[0]).unwrap().len());
            assert_eq!(fs::read_dir(&dest).unwrap().count(), out.files.len());
        }
    }

    #[test]
    fn lee_progreso() {
        let p = parse_progress("MD|50|100|10.5|3").unwrap();
        assert_eq!((p.done, p.total, p.speed, p.eta), (50, Some(100), Some(10.5), Some(3)));
        let p = parse_progress("MD|50|NA|NA|NA").unwrap();
        assert_eq!((p.total, p.speed, p.eta), (None, None, None));
        assert_eq!(parse_progress("[youtube] a: Downloading"), None);
    }

    #[test]
    fn nombre_valido() {
        let long = format!("¿Qué? \"a:b*c|<d>\" 🎉 {}.mp4", "ñ".repeat(300));
        let n = safe_name(&long);
        assert!(!n.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']), "{n}");
        assert!(n.ends_with(".mp4") && n.len() <= 184, "{}", n.len());
        assert_eq!(safe_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_name("..."), "download");
    }

    #[test]
    fn dos_descargas_que_acaban_a_la_vez_no_se_pisan() {
        let d = tmp("a-la-vez");
        for round in 0..20 {
            let barrier = std::sync::Barrier::new(8);
            std::thread::scope(|s| {
                for i in 0..8 {
                    let (d, barrier) = (&d, &barrier);
                    s.spawn(move || {
                        let src = d.join(format!("src{round}-{i}"));
                        std::fs::create_dir_all(&src).unwrap();
                        std::fs::write(src.join(format!("r{round}.mp3")), "x").unwrap();
                        barrier.wait();
                        move_without_overwrite(&src.join(format!("r{round}.mp3")), d).unwrap();
                    });
                }
            });
        }
        let saved = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.path().is_file()).count();
        assert_eq!(saved, 160);
    }

    #[test]
    fn no_sobrescribe() {
        let d = tmp("nooverwrite");
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(d.join("a.mp4"), "viejo").unwrap();
        std::fs::write(src.join("a.mp4"), "nuevo").unwrap();
        let saved = move_without_overwrite(&src.join("a.mp4"), &d).unwrap();
        assert_eq!(saved, d.join("a (2).mp4"));
        assert_eq!(std::fs::read_to_string(d.join("a.mp4")).unwrap(), "viejo");
    }

    #[test]
    fn cancelar_no_deja_restos() {
        let d = tmp("cancel");
        let bin = tmp("cancel-bin");
        // Un "yt-dlp" falso: ping tarda de sobra.
        std::fs::create_dir_all(bin.join("yt-dlp/v")).unwrap();
        std::fs::write(bin.join("yt-dlp/current"), "v").unwrap();
        let slow = if cfg!(windows) { "C:/Windows/System32/PING.EXE" } else { "/bin/sleep" };
        std::fs::copy(slow, bin.join("yt-dlp/v").join(Engine::YtDlp.exe())).unwrap();
        let cancel = CancelFlag::default();
        cancel.store(true, Ordering::Relaxed);
        let result = run(&request(Choice::Video(720), d.clone()), Backend::YtDlp, &Engines::new(bin), &cancel, &mut |_| {});
        assert_eq!(result.unwrap_err(), Error::Cancelled);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    }
}
