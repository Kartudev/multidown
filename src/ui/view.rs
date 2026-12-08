//! Una sola pantalla: enlace, opciones y descargas.

use iced::widget::{
    Column, Id, button, column, container, image, progress_bar, row, rule, scrollable, space, text,
    text_input,
};
use iced::{Alignment, Element, Length, Theme};

use super::theme::{self, BOLD, MONO};
use super::{Analysis, App, INPUT, Job, Message};
use crate::config::Session;
use crate::download::{Choice, Error};
use crate::link::Site;
use crate::probe::{AudioOption, Content, Item, ItemKind, Media, ProbeError};

type View<'a> = Element<'a, Message>;

pub fn view(app: &App) -> View<'_> {
    let mut page = column![header(app), link_field(app)].spacing(14);
    if let Some(status) = &app.setup {
        let mut line = row![muted(status.clone())].spacing(12).align_y(Alignment::Center);
        if app.setup_failed {
            line = line.push(action("Reintentar", Message::RetrySetup));
        }
        page = page.push(line);
    }
    page = page.push(scrollable(body(app)).height(Length::Fill).spacing(6));
    if !app.jobs.is_empty() {
        let list = Column::with_children(app.jobs.iter().map(job)).spacing(8);
        page = page.push(rule::horizontal(1));
        page = page.push(container(scrollable(list).spacing(6)).max_height(170.0));
    }
    container(page).padding(20).width(Length::Fill).height(Length::Fill).into()
}

fn header(app: &App) -> View<'_> {
    let folder = app
        .config
        .dest
        .file_name()
        .map_or_else(|| app.config.dest.display().to_string(), |n| n.to_string_lossy().into_owned());
    let mut line = row![text("multidown").font(BOLD).size(20), space::horizontal()]
        .spacing(10)
        .align_y(Alignment::Center);
    let session = match &app.config.session {
        Session::None => None,
        Session::Firefox => Some("Sesión: Firefox"),
        Session::CookiesFile(_) => Some("Sesión: cookies.txt"),
    };
    if let Some(session) = session {
        line = line.push(muted(session)).push(action("quitar", Message::ForgetSession));
        line = line.push(space::horizontal().width(8));
    }
    line.push(muted(format!("Guardar en {folder}")))
        .push(action("cambiar", Message::PickFolder))
        .into()
}

fn link_field(app: &App) -> View<'_> {
    text_input("Pega un enlace", &app.input)
        .id(Id::new(INPUT))
        .on_input(Message::Input)
        .on_paste(Message::Pasted)
        .on_submit(Message::Submit)
        .size(18)
        .padding(12)
        .style(theme::input)
        .into()
}

fn body(app: &App) -> View<'_> {
    match &app.analysis {
        Analysis::Idle => muted(
            "Ctrl+V en cualquier sitio. YouTube, X, Instagram, TikTok, Facebook, Reddit, Pinterest y más.",
        )
        .into(),
        Analysis::Waiting(_) => {
            muted("Enlace anotado. Empieza en cuanto terminen de instalarse los motores.").into()
        }
        Analysis::Loading(link) => {
            text(format!("Analizando {}…", site_name(link.site))).size(16).into()
        }
        Analysis::Failed { error, .. } => failure(app, error),
        Analysis::Done { link, media, .. } => match &media.content {
            Content::Video { video, audio } => {
                let mut columns = row![].spacing(22);
                if !video.is_empty() {
                    let mut list = column![heading("VÍDEO MP4")].spacing(2);
                    for v in video {
                        let choice = Choice::Video(v.height);
                        list = list.push(option(app, v.label.clone(), size(v.bytes), choice));
                    }
                    columns = columns.push(list.width(Length::Fill));
                }
                if !audio.is_empty() {
                    let mut list = column![heading("AUDIO")].spacing(2);
                    for a in audio {
                        let choice = Choice::Audio(a.kind);
                        list = list.push(option(app, audio_name(a.kind), size(a.bytes), choice));
                    }
                    columns = columns.push(list.width(Length::Fill));
                }
                if media.thumbnail.is_some() {
                    let thumbnail = option(app, "Miniatura".into(), "JPG".into(), Choice::Thumbnail);
                    let list = column![heading("OTROS"), thumbnail].spacing(2);
                    columns = columns.push(list.width(Length::Fill));
                }
                column![card(app, link.site, media), columns].spacing(18).into()
            }
            Content::Gallery(items) => gallery(app, link.site, media, items),
        },
    }
}

fn card<'a>(app: &'a App, site: Site, media: &'a Media) -> View<'a> {
    let mut facts = vec![site_name(site).to_owned()];
    facts.extend(media.author.clone());
    facts.extend(media.duration.map(clock));
    let about = column![text(&media.title).font(BOLD).size(17), muted(facts.join("  ·  "))]
        .spacing(4)
        .width(Length::Fill);
    let mut line = row![].spacing(14);
    if let Some(handle) = app.previews.get(&0) {
        line = line.push(image(handle).width(160).height(90));
    }
    line.push(about).into()
}

fn gallery<'a>(app: &'a App, site: Site, media: &'a Media, items: &'a [Item]) -> View<'a> {
    let all = if items.len() == 1 {
        "Descargar".to_owned()
    } else {
        format!("Todas ({})", items.len())
    };
    let by = match &media.author {
        Some(author) => format!("{}  ·  {author}", site_name(site)),
        None => site_name(site).to_owned(),
    };
    let title = column![text(&media.title).font(BOLD).size(17), muted(by)]
        .spacing(4)
        .width(Length::Fill);
    let pick = |choice| app.can_download().then_some(Message::Pick(choice));
    let everything = button(text(all).font(BOLD))
        .padding([8, 16])
        .style(theme::outline)
        .on_press_maybe(pick(Choice::AllItems));
    let tiles = items.iter().map(|item| {
        let kind = match item.kind {
            ItemKind::Image => "foto",
            ItemKind::Video => "vídeo",
            ItemKind::Gif => "gif",
        };
        let picture: View<'a> = match app.previews.get(&item.index) {
            Some(handle) => image(handle).width(150).height(130).into(),
            None => container(muted(kind))
                .center_x(150)
                .center_y(130)
                .style(theme::frame)
                .into(),
        };
        let save = button(picture)
            .padding(3)
            .style(theme::outline)
            .on_press_maybe(pick(Choice::Item(item.index)));
        let mut under = row![muted(format!("{} · {kind}", item.index)), space::horizontal()]
            .align_y(Alignment::Center)
            .width(156);
        if item.kind == ItemKind::Gif {
            under = under.push(
                button(text("como .gif").size(12))
                    .padding([2, 6])
                    .style(theme::outline)
                    .on_press_maybe(pick(Choice::ItemAsGif(item.index))),
            );
        }
        column![save, under].spacing(4).into()
    });
    column![row![title, everything].spacing(14), row(tiles).spacing(10).wrap()]
        .spacing(16)
        .into()
}

fn option<'a>(app: &App, name: String, detail: String, choice: Choice) -> View<'a> {
    let line = row![text(name).size(15), space::horizontal(), text(detail).font(MONO).size(13)]
        .align_y(Alignment::Center);
    button(line)
        .width(Length::Fill)
        .padding([7, 8])
        .style(theme::option)
        .on_press_maybe(app.can_download().then_some(Message::Pick(choice)))
        .into()
}

/// Frase y salidas posibles de cada fallo.
pub fn explain(error: &ProbeError) -> (&'static str, Vec<(&'static str, Message)>) {
    match error {
        ProbeError::NeedsLogin => (
            "Esta publicación pide iniciar sesión.",
            vec![
                ("Usar Firefox", Message::UseFirefox),
                ("Elegir cookies.txt", Message::PickCookies),
                ("Reintentar", Message::Retry),
            ],
        ),
        ProbeError::Unsupported => ("Enlace no compatible, o no hay nada que descargar.", vec![]),
        ProbeError::Offline => ("Sin conexión.", vec![("Reintentar", Message::Retry)]),
        ProbeError::Outdated => (
            "El motor está desactualizado.",
            vec![("Actualizar", Message::UpdateEngines)],
        ),
        ProbeError::Playlist => {
            ("Eso es una lista o un perfil: pega el enlace de una publicación.", vec![])
        }
        ProbeError::Engine(_) => {
            ("No se pudo analizar el enlace.", vec![("Reintentar", Message::Retry)])
        }
    }
}

fn failure<'a>(app: &'a App, error: &ProbeError) -> View<'a> {
    let (sentence, actions) = explain(error);
    let mut buttons = row![].spacing(10);
    for (label, message) in actions {
        buttons = buttons.push(action(label, message));
    }
    if matches!(&app.analysis, Analysis::Failed { detail, .. } if !detail.is_empty()) {
        buttons = buttons.push(action("Copiar detalle", Message::CopyDetail));
    }
    let mut all = column![text(sentence).size(17).style(text::danger), buttons].spacing(12);
    if let ProbeError::Engine(line) = error {
        all = all.push(muted(line.clone()));
    }
    if app.updating {
        all = all.push(muted("Actualizando…"));
    }
    all.into()
}

fn job(job: &Job) -> View<'_> {
    let name = text(format!("{}  —  {}", job.what, shorten(&job.title, 48))).size(13);
    let line = match &job.result {
        None => return running(job, name),
        Some(Ok(outcome)) => {
            let first = outcome.files[0].clone();
            let mut line = row![name, space::horizontal()];
            if outcome.incomplete {
                line = line.push(text("faltan algunas").size(13).style(text::danger));
            }
            if super::openable(&first) {
                line = line.push(action("Abrir", Message::Open(first.clone())));
            }
            line.push(action("Mostrar en carpeta", Message::Reveal(first)))
        }
        Some(Err(error)) => {
            let reason = match error {
                Error::Failed(ProbeError::Engine(line)) => shorten(line, 60),
                Error::Failed(other) => explain(other).0.to_owned(),
                Error::Cancelled => "Cancelada".to_owned(),
            };
            row![name, space::horizontal(), text(reason).size(13).style(text::danger)]
        }
    };
    line.push(action("×", Message::Dismiss(job.id)))
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn running<'a>(job: &Job, name: iced::widget::Text<'a>) -> View<'a> {
    let p = job.progress;
    let fraction = p.total.filter(|t| *t > 0).map_or(0.0, |t| p.done as f32 / t as f32);
    let mut status = Vec::new();
    if p.files > 0 {
        status.push(format!("{} archivos", p.files));
    }
    if p.total.is_some() {
        status.push(format!("{:.0} %", fraction * 100.0));
    }
    status.extend(p.speed.map(|s| format!("{:.1} MB/s", s / 1_000_000.0)));
    status.extend(p.eta.map(clock));
    if status.is_empty() {
        status.push("Empezando…".into());
    }
    let line = row![
        name,
        space::horizontal(),
        text(status.join("  ")).font(MONO).size(12),
        action("cancelar", Message::Cancel(job.id))
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    column![line, progress_bar(0.0..=1.0, fraction).girth(4)].spacing(4).into()
}

pub fn describe(choice: Choice, media: &Media) -> String {
    match choice {
        Choice::Video(height) => match &media.content {
            Content::Video { video, .. } => video
                .iter()
                .find(|v| v.height == height)
                .map_or_else(|| "MP4".to_owned(), |v| format!("MP4 {}", v.label)),
            Content::Gallery(_) => "MP4".to_owned(),
        },
        Choice::Audio(kind) => audio_name(kind),
        Choice::Thumbnail => "Miniatura".to_owned(),
        Choice::Item(n) => format!("Archivo {n}"),
        Choice::AllItems => "Todas".to_owned(),
        Choice::ItemAsGif(n) => format!("GIF {n}"),
    }
}

fn action<'a>(label: &'a str, message: Message) -> View<'a> {
    button(text(label).size(13))
        .padding([3, 10])
        .style(theme::outline)
        .on_press(message)
        .into()
}

fn muted<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(content)
        .size(13)
        .style(|theme: &Theme| text::Style { color: Some(theme::faded(theme, 0.65)) })
}

fn heading<'a>(label: &'a str) -> View<'a> {
    column![text(label).font(BOLD).size(12).style(text::primary), rule::horizontal(1)]
        .spacing(4)
        .into()
}

fn audio_name(kind: AudioOption) -> String {
    match kind {
        AudioOption::Mp3(kbps) => format!("MP3 {kbps}"),
        AudioOption::M4a => "M4A original".to_owned(),
    }
}

fn size(bytes: Option<u64>) -> String {
    match bytes {
        None => "—".to_owned(),
        Some(b) if b >= 1_000_000_000 => format!("{:.1} GB", b as f64 / 1e9).replace('.', ","),
        Some(b) if b >= 10_000_000 => format!("{:.0} MB", b as f64 / 1e6),
        Some(b) => format!("{:.1} MB", b as f64 / 1e6).replace('.', ","),
    }
}

fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn shorten(value: &str, max: usize) -> String {
    match value.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value.to_owned(),
    }
}

fn site_name(site: Site) -> &'static str {
    match site {
        Site::YouTube => "YouTube",
        Site::X => "X",
        Site::Instagram => "Instagram",
        Site::TikTok => "TikTok",
        Site::Facebook => "Facebook",
        Site::Reddit => "Reddit",
        Site::Pinterest => "Pinterest",
        Site::Twitch => "Twitch",
        Site::Vimeo => "Vimeo",
        Site::Dailymotion => "Dailymotion",
        Site::SoundCloud => "SoundCloud",
        Site::LinkedIn => "LinkedIn",
        Site::Bluesky => "Bluesky",
        Site::Tumblr => "Tumblr",
        Site::Snapchat => "Snapchat",
        Site::Threads => "Threads",
        Site::Other => "enlace",
    }
}
