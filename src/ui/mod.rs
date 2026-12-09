//! Estado de la ventana y reacción a cada acción.

mod theme;
mod view;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use iced::futures::channel::mpsc::{UnboundedSender, unbounded};
use iced::futures::{StreamExt, stream};
use iced::keyboard::{self, Key};
use iced::widget::{Id, image, operation};
use iced::{Event, Size, Subscription, Task, clipboard, event, window};

use crate::config::{Browser, Config, Session, config_path};
use crate::download::{self, Choice, Progress, Request};
use crate::engines::process::CancelFlag;
use crate::engines::{Engine, Engines, install};
use crate::i18n::{fill, t};
use crate::link::{self, Link, Site};
use crate::logo;
use crate::probe::{self, Backend, Content, Media, ProbeError};
use crate::update::{self, Release};

const INPUT: &str = "link";

#[derive(Debug, Clone)]
pub enum Message {
    FirstFrame,
    Input(String),
    Pasted(String),
    Submit,
    GlobalPaste,
    ClipboardAtStart(Option<String>),
    ClipboardPasted(Option<String>),
    Probed(u64, Result<(Media, Backend), (ProbeError, String)>),
    Preview(u64, usize, image::Handle),
    Pick(Choice),
    Job(u64, JobEvent),
    Cancel(u64),
    Dismiss(u64),
    Open(PathBuf),
    Reveal(PathBuf),
    PickFolder,
    FolderPicked(Option<PathBuf>),
    UseBrowser(Browser),
    PickCookies,
    CookiesPicked(Option<PathBuf>),
    ForgetSession,
    Retry,
    CopyDetail,
    Setup(SetupEvent),
    RetrySetup,
    UpdateEngines,
    Updated(Result<(), String>),
    SystemTheme(iced::theme::Mode),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, String>),
    InstallUpdate,
    UpdateInstalled(Result<(), String>),
    /// Un fotograma de la animación de espera.
    Tick,
    CloseRequested(window::Id),
    Quit(window::Id),
}

#[derive(Debug, Clone)]
pub enum JobEvent {
    Progress(Progress),
    Done(Result<download::Outcome, download::Error>),
}

#[derive(Debug, Clone)]
pub enum SetupEvent {
    Downloading(Engine, u64, u64),
    Installed(Engine),
    Failed(String),
    Finished,
}

#[derive(Debug)]
pub enum Analysis {
    Idle,
    /// El enlace espera a que los motores terminen de instalarse.
    Waiting(Link),
    Loading(Link),
    Done { link: Link, media: Media, backend: Backend },
    Failed { link: Link, error: ProbeError, detail: String },
}

#[derive(Debug)]
pub struct Job {
    pub id: u64,
    pub title: String,
    pub what: String,
    pub progress: Progress,
    pub result: Option<Result<download::Outcome, download::Error>>,
    cancel: CancelFlag,
}

/// Estado de la actualización de la propia aplicación.
#[derive(Debug)]
pub enum Update {
    Idle,
    Checking,
    Current,
    Available(Release),
    Installing,
    Failed(String),
}

pub struct App {
    pub release: Update,
    pub input: String,
    pub config: Config,
    engines: Engines,
    pub missing: Vec<Engine>,
    pub setup: Option<String>,
    pub setup_failed: bool,
    pub updating: bool,
    pub analysis: Analysis,
    /// Navegadores con perfil en este equipo; se miran al hacer falta.
    pub browsers: Vec<Browser>,
    /// Número del análisis en curso; los resultados de otros se ignoran.
    seq: u64,
    cancel: CancelFlag,
    pub previews: std::collections::HashMap<usize, image::Handle>,
    pub jobs: Vec<Job>,
    next_job: u64,
    pub dark: bool,
    pub logo: image::Handle,
    pub loading_since: Option<Instant>,
    closing: bool,
    start: Instant,
    drawn: bool,
    persist: bool,
}

pub fn run(start: Instant) -> iced::Result {
    iced::application(
        move || {
            let config = Config::load_from(&config_path());
            let mut app = App::new(config, Engines::new(Engines::default_root()), start);
            app.persist = true;
            let boot = Task::batch([
                operation::focus(Id::new(INPUT)),
                iced::system::theme().map(Message::SystemTheme),
            ]);
            (app, boot)
        },
        App::update,
        view::view,
    )
    .title("multidown")
    .subscription(App::subscription)
    .theme(theme::of)
    .default_font(theme::TEXT)
    .window(window::Settings {
        size: Size::new(760.0, 600.0),
        min_size: Some(Size::new(620.0, 420.0)),
        exit_on_close_request: false,
        icon: window::icon::from_rgba(logo::rgba(LOGO), LOGO, LOGO).ok(),
        ..Default::default()
    })
    .run()
}

fn check_update() -> Task<Message> {
    background(|tx| {
        if let Ok(exe) = std::env::current_exe() {
            update::cleanup(&exe);
        }
        let _ = tx.unbounded_send(Message::UpdateChecked(update::check()));
    })
}

/// Trabajo en un hilo propio; no arranca hasta que la interfaz ejecuta la tarea.
fn background<T: Send + 'static>(work: impl FnOnce(UnboundedSender<T>) + Send + 'static) -> Task<T> {
    Task::run(
        stream::once(async move {
            let (sender, receiver) = unbounded();
            std::thread::spawn(move || work(sender));
            receiver
        })
        .flatten(),
        |item| item,
    )
}

impl App {
    pub fn new(config: Config, engines: Engines, start: Instant) -> Self {
        let missing = engines.missing();
        App {
            release: Update::Idle,
            input: String::new(),
            config,
            engines,
            missing,
            setup: None,
            setup_failed: false,
            updating: false,
            analysis: Analysis::Idle,
            browsers: Vec::new(),
            seq: 0,
            cancel: CancelFlag::default(),
            previews: Default::default(),
            jobs: Vec::new(),
            next_job: 0,
            dark: false,
            logo: image::Handle::from_rgba(LOGO, LOGO, logo::rgba(LOGO)),
            loading_since: None,
            closing: false,
            start,
            drawn: false,
            persist: false,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::FirstFrame => return self.first_frame(),
            Message::Input(value) => self.input = value,
            Message::Pasted(text) => return self.pasted(text),
            Message::Submit => {
                if let Some(link) = link::parse(&self.input) {
                    return self.analyze(link);
                }
            }
            Message::GlobalPaste => return clipboard::read().map(Message::ClipboardPasted),
            Message::ClipboardAtStart(text) => {
                let idle = matches!(self.analysis, Analysis::Idle) && self.input.is_empty();
                let link = text.as_deref().and_then(link::parse).filter(|l| l.site != Site::Other);
                if let (true, Some(link)) = (idle, link) {
                    return self.analyze(link);
                }
            }
            Message::ClipboardPasted(text) => {
                if let Some(text) = text {
                    return self.pasted(text);
                }
            }
            Message::Probed(seq, result) if seq == self.seq => {
                let Analysis::Loading(link) = &self.analysis else { return Task::none() };
                let link = link.clone();
                match result {
                    Ok((media, backend)) => {
                        let previews = self.fetch_previews(&media, &link);
                        self.analysis = Analysis::Done { link, media, backend };
                        return previews;
                    }
                    Err((error, detail)) => {
                        self.browsers = Browser::installed();
                        self.analysis = Analysis::Failed { link, error, detail };
                    }
                }
            }
            Message::Preview(seq, index, handle) if seq == self.seq => {
                self.previews.insert(index, handle);
            }
            Message::Probed(..) | Message::Preview(..) => {}
            Message::Pick(choice) => return self.download(choice),
            Message::Job(id, event) => {
                let finished = matches!(event, JobEvent::Done(_));
                if matches!(event, JobEvent::Done(Err(download::Error::Cancelled))) {
                    self.jobs.retain(|j| j.id != id);
                } else if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                    match event {
                        JobEvent::Progress(progress) => job.progress = progress,
                        JobEvent::Done(result) => job.result = Some(result),
                    }
                }
                if finished && self.ready_to_quit() {
                    return iced::exit();
                }
            }
            Message::Cancel(id) => {
                if let Some(job) = self.jobs.iter().find(|j| j.id == id) {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
            Message::Dismiss(id) => self.jobs.retain(|j| j.id != id || j.result.is_none()),
            Message::Open(path) if openable(&path) => {
                open_with_system(&path);
            }
            Message::Open(_) => {}
            Message::Reveal(path) => reveal(&path),
            Message::PickFolder => {
                let dialog = rfd::AsyncFileDialog::new().set_directory(&self.config.dest);
                return Task::perform(dialog.pick_folder(), |f| {
                    Message::FolderPicked(f.map(|f| f.path().to_owned()))
                });
            }
            Message::FolderPicked(Some(folder)) => {
                self.config.dest = folder;
                self.save();
            }
            Message::UseBrowser(browser) => return self.set_session(Session::Browser(browser)),
            Message::PickCookies => {
                let dialog = rfd::AsyncFileDialog::new().add_filter("cookies.txt", &["txt"]);
                return Task::perform(dialog.pick_file(), |f| {
                    Message::CookiesPicked(f.map(|f| f.path().to_owned()))
                });
            }
            Message::CookiesPicked(Some(file)) => return self.set_session(Session::CookiesFile(file)),
            Message::FolderPicked(None) | Message::CookiesPicked(None) => {}
            Message::ForgetSession => {
                self.config.session = Session::None;
                self.save();
            }
            Message::Retry => return self.retry(),
            Message::CopyDetail => {
                if let Analysis::Failed { detail, .. } = &self.analysis {
                    return clipboard::write(detail.clone());
                }
            }
            Message::Setup(event) => return self.setup_event(event),
            Message::RetrySetup => return self.prepare_engines(),
            Message::UpdateEngines if self.updating => {}
            Message::UpdateEngines => {
                self.updating = true;
                let engines = self.engines.clone();
                return background(move |tx| {
                    let _ = tx.unbounded_send(Message::Updated(install::update(&engines)));
                });
            }
            Message::Updated(result) => {
                let asked = std::mem::take(&mut self.updating);
                match result {
                    Ok(()) if asked => return self.retry(),
                    Err(error) if asked => {
                        if let Analysis::Failed { detail, .. } = &mut self.analysis {
                            *detail = error;
                        }
                    }
                    // La comprobación diaria no molesta si falla.
                    _ => {}
                }
            }
            Message::SystemTheme(mode) => self.dark = mode == iced::theme::Mode::Dark,
            Message::CheckUpdate => {
                self.release = Update::Checking;
                return check_update();
            }
            Message::UpdateChecked(result) => {
                // La comprobación del arranque no molesta si falla.
                let asked = matches!(self.release, Update::Checking);
                match result {
                    Ok(Some(release)) => self.release = Update::Available(release),
                    Ok(None) => self.release = Update::Current,
                    Err(error) if asked => self.release = Update::Failed(error),
                    Err(_) => {}
                }
            }
            // Reiniciar cortaría las descargas en marcha.
            Message::InstallUpdate if self.jobs.iter().all(|j| j.result.is_some()) => {
                if let Update::Available(release) = &self.release {
                    let release = release.clone();
                    self.release = Update::Installing;
                    return background(move |tx| {
                        let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
                            update::apply(&release, &exe)?;
                            std::process::Command::new(exe).spawn().map(drop).map_err(|e| e.to_string())
                        });
                        let _ = tx.unbounded_send(Message::UpdateInstalled(result));
                    });
                }
            }
            Message::InstallUpdate => {}
            Message::UpdateInstalled(Ok(())) => return iced::exit(),
            Message::UpdateInstalled(Err(error)) => self.release = Update::Failed(error),
            Message::CloseRequested(id) => {
                self.closing = true;
                let active: Vec<&Job> = self.jobs.iter().filter(|j| j.result.is_none()).collect();
                if active.is_empty() {
                    return iced::exit();
                }
                for job in active {
                    job.cancel.store(true, Ordering::Relaxed);
                }
                // Se sale cuando todas hayan limpiado; esto es solo el tope.
                return background(move |tx| {
                    std::thread::sleep(Duration::from_secs(6));
                    let _ = tx.unbounded_send(Message::Quit(id));
                });
            }
            Message::Quit(_) => return iced::exit(),
            Message::Tick => {}
        }
        Task::none()
    }

    fn first_frame(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.drawn, true) {
            return Task::none();
        }
        if let Some(path) = std::env::var_os("MULTIDOWN_TIMING") {
            let _ = std::fs::write(path, self.start.elapsed().as_millis().to_string());
            return iced::exit();
        }
        // MULTIDOWN_LINK abre la app con un enlace puesto, para probarla sin teclado.
        let start = match std::env::var("MULTIDOWN_LINK") {
            Ok(link) => Task::done(Message::Pasted(link)),
            Err(_) => clipboard::read().map(Message::ClipboardAtStart),
        };
        Task::batch([start, self.prepare_engines(), check_update()])
    }

    /// Instala lo que falte y después busca versiones nuevas.
    fn prepare_engines(&mut self) -> Task<Message> {
        self.setup_failed = false;
        let engines = self.engines.clone();
        let missing = self.missing.clone();
        background(move |tx| {
            let send = |message| {
                let _ = tx.unbounded_send(message);
            };
            // ffmpeg, el más grande, al final: analizar no lo necesita.
            let order = [Engine::YtDlp, Engine::GalleryDl, Engine::Deno, Engine::Ffmpeg];
            let fresh = !missing.is_empty();
            for engine in order.into_iter().filter(|e| missing.contains(e)) {
                let mut shown = Instant::now() - Duration::from_secs(1);
                let result = install::install(&engines, engine, &mut |done, total| {
                    if shown.elapsed() > Duration::from_millis(150) {
                        shown = Instant::now();
                        send(Message::Setup(SetupEvent::Downloading(engine, done, total)));
                    }
                });
                match result {
                    Ok(()) => send(Message::Setup(SetupEvent::Installed(engine))),
                    Err(e) => return send(Message::Setup(SetupEvent::Failed(e))),
                }
            }
            send(Message::Setup(SetupEvent::Finished));
            if fresh {
                install::mark_checked(&engines, SystemTime::now());
            } else {
                send(Message::Updated(install::update_if_stale(&engines, SystemTime::now())));
            }
        })
    }

    fn setup_event(&mut self, event: SetupEvent) -> Task<Message> {
        match event {
            SetupEvent::Downloading(engine, done, total) => {
                let amount = match done.saturating_mul(100).checked_div(total) {
                    Some(percent) => format!("{percent} %"),
                    None => format!("{} MB", done / 1_000_000),
                };
                self.setup = Some(fill(t().setting_up, format!("{} {amount}", engine.name())));
            }
            SetupEvent::Installed(engine) => {
                self.missing.retain(|e| *e != engine);
                if let Analysis::Waiting(link) = &self.analysis
                    && self.can_analyze() {
                        let link = link.clone();
                        return self.analyze(link);
                    }
            }
            SetupEvent::Failed(error) => {
                self.setup = Some(error);
                self.setup_failed = true;
            }
            SetupEvent::Finished => self.setup = None,
        }
        Task::none()
    }

    fn can_analyze(&self) -> bool {
        self.missing.iter().all(|e| *e == Engine::Ffmpeg)
    }

    pub fn can_download(&self) -> bool {
        self.missing.is_empty()
    }

    fn pasted(&mut self, text: String) -> Task<Message> {
        match link::parse(&text) {
            Some(link) => self.analyze(link),
            None => {
                self.input = text;
                Task::none()
            }
        }
    }

    fn analyze(&mut self, link: Link) -> Task<Message> {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = CancelFlag::default();
        self.seq += 1;
        self.previews.clear();
        self.input = link.url.clone();
        // Seleccionado, el siguiente pegado sustituye al enlace.
        let select = Task::batch([
            operation::focus(Id::new(INPUT)),
            operation::select_all(Id::new(INPUT)),
        ]);
        if !self.can_analyze() {
            self.analysis = Analysis::Waiting(link);
            return select;
        }
        self.analysis = Analysis::Loading(link.clone());
        self.loading_since = Some(Instant::now());
        let (seq, cancel) = (self.seq, self.cancel.clone());
        let (config, engines) = (self.config.clone(), self.engines.clone());
        let probe = background(move |tx| {
            let result = probe::probe(&link, &config, &engines, &cancel);
            let _ = tx.unbounded_send(Message::Probed(seq, result));
        });
        Task::batch([select, probe])
    }

    fn retry(&mut self) -> Task<Message> {
        match &self.analysis {
            Analysis::Failed { link, .. } | Analysis::Done { link, .. } => {
                let link = link.clone();
                self.analyze(link)
            }
            _ => Task::none(),
        }
    }

    fn set_session(&mut self, session: Session) -> Task<Message> {
        self.config.session = session;
        self.save();
        self.retry()
    }

    fn save(&self) {
        if self.persist {
            let _ = self.config.save_to(&config_path());
        }
    }

    /// Las miniaturas llegan después de las opciones: nunca las retrasan.
    fn fetch_previews(&self, media: &Media, link: &Link) -> Task<Message> {
        let urls: Vec<(usize, String)> = match &media.content {
            Content::Video { .. } => media.thumbnail.iter().map(|u| (0, u.clone())).collect(),
            Content::Gallery(items) => items
                .iter()
                .filter_map(|i| Some((i.index, i.preview.clone()?)))
                .collect(),
        };
        let (seq, cancel, referer) = (self.seq, self.cancel.clone(), link.url.clone());
        background(move |tx| {
            for (index, url) in urls {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                // La ficha de vídeo es 16:9; las casillas de la galería, 15:13.
                let size = if index == 0 { (320, 180) } else { (300, 260) };
                if let Some(handle) = preview(&url, &referer, size) {
                    let _ = tx.unbounded_send(Message::Preview(seq, index, handle));
                }
            }
        })
    }

    fn download(&mut self, choice: Choice) -> Task<Message> {
        if !self.can_download() {
            return Task::none();
        }
        let Analysis::Done { link, media, backend } = &self.analysis else { return Task::none() };
        self.next_job += 1;
        let id = self.next_job;
        let cancel = CancelFlag::default();
        let request = Request { link: link.clone(), choice, config: self.config.clone() };
        let (backend, engines) = (*backend, self.engines.clone());
        let job = Job {
            id,
            title: media.title.clone(),
            what: view::describe(choice, media),
            progress: Progress::default(),
            result: None,
            cancel: cancel.clone(),
        };
        self.jobs.insert(0, job);
        background(move |tx| {
            let mut shown = Instant::now() - Duration::from_secs(1);
            let result = download::run(&request, backend, &engines, &cancel, &mut |progress| {
                if shown.elapsed() > Duration::from_millis(100) {
                    shown = Instant::now();
                    let _ = tx.unbounded_send(Message::Job(id, JobEvent::Progress(progress)));
                }
            });
            let _ = tx.unbounded_send(Message::Job(id, JobEvent::Done(result)));
        })
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            event::listen_with(shortcut),
            window::close_requests().map(Message::CloseRequested),
            iced::system::theme_changes().map(Message::SystemTheme),
        ];
        if matches!(self.analysis, Analysis::Loading(_)) {
            all.push(window::frames().map(|_| Message::Tick));
        }
        if !self.drawn {
            all.push(window::frames().map(|_| Message::FirstFrame));
        }
        Subscription::batch(all)
    }
}

#[cfg(windows)]
fn open_with_system(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

#[cfg(windows)]
fn reveal(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

#[cfg(unix)]
fn open_with_system(path: &std::path::Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// No hay una orden común para señalar un archivo: se abre su carpeta.
#[cfg(unix)]
fn reveal(path: &std::path::Path) {
    open_with_system(path.parent().unwrap_or(path));
}

pub fn openable(path: &std::path::Path) -> bool {
    const MEDIA: [&str; 15] = [
        "mp4", "m4v", "mov", "mkv", "webm", "mp3", "m4a", "opus", "ogg", "wav", "jpg", "jpeg",
        "png", "webp", "gif",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MEDIA.iter().any(|m| m.eq_ignore_ascii_case(e)))
}

impl App {
    fn ready_to_quit(&self) -> bool {
        self.closing && self.jobs.iter().all(|j| j.result.is_some())
    }
}

const LOGO: u32 = 64;

/// Ctrl+V fuera del campo; dentro lo gestiona el propio campo.
fn shortcut(event: Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match (event, status) {
        (Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }), event::Status::Ignored)
            if modifiers.command() && matches!(key.as_ref(), Key::Character("v" | "V")) =>
        {
            Some(Message::GlobalPaste)
        }
        _ => None,
    }
}

fn preview(url: &str, referer: &str, (w, h): (u32, u32)) -> Option<image::Handle> {
    use std::io::Read;
    let response = ureq::get(url)
        .set("Referer", referer)
        .set("User-Agent", "Mozilla/5.0")
        .timeout(Duration::from_secs(15))
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    response.into_reader().take(15_000_000).read_to_end(&mut bytes).ok()?;
    let small = ::image::load_from_memory(&bytes)
        .ok()?
        .resize_to_fill(w, h, ::image::imageops::FilterType::Triangle)
        .to_rgba8();
    let (width, height) = small.dimensions();
    Some(image::Handle::from_rgba(width, height, small.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let config = Config { dest: std::env::temp_dir(), session: Session::None };
        let mut app = App::new(config, Engines::new("C:/no".into()), Instant::now());
        app.missing.clear();
        app
    }

    fn media() -> Media {
        Media { title: "t".into(), content: Content::Gallery(vec![]), ..Media::default() }
    }

    fn paste(app: &mut App, text: &str) {
        let _ = app.update(Message::Pasted(text.into()));
    }

    #[test]
    fn pegar_enlace_empieza_el_analisis_sin_boton() {
        let mut a = app();
        paste(&mut a, "mira https://youtu.be/a");
        assert!(matches!(&a.analysis, Analysis::Loading(l) if l.url == "https://youtu.be/a"));
        assert_eq!(a.input, "https://youtu.be/a");
    }

    #[test]
    fn texto_sin_enlace_no_analiza() {
        let mut a = app();
        paste(&mut a, "hola");
        assert!(matches!(a.analysis, Analysis::Idle));
        let _ = a.update(Message::Input("youtu.be/a".into()));
        assert!(matches!(a.analysis, Analysis::Idle), "teclear no analiza hasta Intro");
        let _ = a.update(Message::Submit);
        assert!(matches!(a.analysis, Analysis::Loading(_)));
    }

    #[test]
    fn resultado_viejo_se_ignora() {
        let mut a = app();
        paste(&mut a, "https://youtu.be/uno");
        let old = a.seq;
        paste(&mut a, "https://youtu.be/dos");
        let _ = a.update(Message::Probed(old, Ok((media(), Backend::YtDlp))));
        assert!(matches!(&a.analysis, Analysis::Loading(l) if l.url.ends_with("dos")));
        let _ = a.update(Message::Probed(a.seq, Ok((media(), Backend::YtDlp))));
        assert!(matches!(a.analysis, Analysis::Done { .. }));
    }

    #[test]
    fn portapapeles_al_abrir_solo_si_es_sitio_conocido() {
        let mut a = app();
        let _ = a.update(Message::ClipboardAtStart(Some("https://intranet.example/a".into())));
        assert!(matches!(a.analysis, Analysis::Idle));
        let _ = a.update(Message::ClipboardAtStart(Some("https://youtu.be/a".into())));
        assert!(matches!(a.analysis, Analysis::Loading(_)));
    }

    #[test]
    fn otro_enlace_no_corta_descargas_en_marcha() {
        let mut a = app();
        paste(&mut a, "https://youtu.be/a");
        let _ = a.update(Message::Probed(a.seq, Ok((media(), Backend::YtDlp))));
        let _ = a.update(Message::Pick(Choice::Video(720)));
        paste(&mut a, "https://youtu.be/b");
        assert_eq!(a.jobs.len(), 1);
        assert!(!a.jobs[0].cancel.load(Ordering::Relaxed) && a.jobs[0].result.is_none());
    }

    #[test]
    fn enlace_pegado_sin_motor_espera_y_sigue() {
        let mut a = app();
        a.missing = vec![Engine::YtDlp, Engine::Ffmpeg];
        paste(&mut a, "https://youtu.be/a");
        assert!(matches!(a.analysis, Analysis::Waiting(_)));
        // ffmpeg solo hace falta para descargar: no retiene el análisis.
        let _ = a.update(Message::Setup(SetupEvent::Installed(Engine::YtDlp)));
        assert!(matches!(a.analysis, Analysis::Loading(_)));
    }

    #[test]
    fn cerrar_espera_a_que_se_borre_lo_que_esta_a_medias() {
        let mut a = app();
        paste(&mut a, "https://youtu.be/a");
        let _ = a.update(Message::Probed(a.seq, Ok((media(), Backend::YtDlp))));
        let _ = a.update(Message::Pick(Choice::Video(720)));
        let _ = a.update(Message::CloseRequested(window::Id::unique()));
        assert!(a.jobs[0].cancel.load(Ordering::Relaxed));
        assert!(!a.ready_to_quit(), "aún no ha terminado de limpiar");
        let _ = a.update(Message::Job(a.jobs[0].id, JobEvent::Done(Err(download::Error::Cancelled))));
        assert!(a.ready_to_quit());
    }

    #[test]
    fn abrir_solo_archivos_multimedia() {
        for name in ["a.mp4", "a.MP3", "a.m4a", "a.jpg", "a.png", "a.webp", "a.gif"] {
            assert!(openable(std::path::Path::new(name)), "{name}");
        }
        for name in ["a.exe", "a.hta", "a.js", "a.scr", "a.bat", "a.lnk", "a"] {
            assert!(!openable(std::path::Path::new(name)), "{name}");
        }
    }

    #[test]
    fn el_boton_de_actualizar_sigue_el_estado() {
        let mut a = app();
        let release = crate::update::Release { version: "9.0.0".into(), exe_url: String::new(), sums_url: String::new() };
        let _ = a.update(Message::CheckUpdate);
        assert!(matches!(a.release, Update::Checking));
        let _ = a.update(Message::UpdateChecked(Ok(Some(release.clone()))));
        assert!(matches!(&a.release, Update::Available(r) if r.version == "9.0.0"));
        let _ = a.update(Message::InstallUpdate);
        assert!(matches!(a.release, Update::Installing));
        let _ = a.update(Message::UpdateInstalled(Err("x".into())));
        assert!(matches!(a.release, Update::Failed(_)));
        let _ = a.update(Message::UpdateChecked(Ok(None)));
        assert!(matches!(a.release, Update::Current));
    }

    #[test]
    fn no_se_reinicia_con_descargas_en_marcha() {
        let mut a = app();
        paste(&mut a, "https://youtu.be/a");
        let _ = a.update(Message::Probed(a.seq, Ok((media(), Backend::YtDlp))));
        let _ = a.update(Message::Pick(Choice::Video(720)));
        a.release = Update::Available(crate::update::Release { version: "9.0.0".into(), exe_url: String::new(), sums_url: String::new() });
        let _ = a.update(Message::InstallUpdate);
        assert!(matches!(a.release, Update::Available(_)));
    }

    #[test]
    fn cada_error_tiene_frase_y_accion() {
        use ProbeError::*;
        let browsers = [Browser::Firefox, Browser::Edge];
        for e in [NeedsLogin, Blocked, RateLimited, Cookies, Unsupported, Offline, Outdated, Playlist, Engine("x".into())] {
            let (text, actions) = view::explain(&e, &browsers);
            assert!(!text.is_empty());
            assert_eq!(actions.is_empty(), matches!(e, Unsupported | Playlist), "{e:?}");
            // Donde ayuda la sesión, un botón por navegador y otro para el archivo.
            let sessions = actions.iter().filter(|a| matches!(a.1, Message::UseBrowser(_))).count();
            assert_eq!(sessions, if matches!(e, NeedsLogin | Blocked | Cookies) { 2 } else { 0 }, "{e:?}");
        }
    }
}
