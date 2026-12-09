//! Una sola pantalla: enlace, opciones y descargas.

use iced::widget::{
    Column, Id, button, column, container, image, progress_bar, row, scrollable, space, stack, text,
    text_input,
};
use iced::{Alignment, Color, Element, Length, Theme};

use super::theme::{self, SIGN};
use super::{Analysis, App, INPUT, Job, Message, Update};
use crate::update::VERSION;
use crate::config::{Browser, Session};
use crate::download::{Choice, Error};
use crate::i18n::{decimal, fill, t};
use crate::link::Site;
use crate::probe::{AudioOption, Content, Item, ItemKind, Media, ProbeError};

type View<'a> = Element<'a, Message>;

pub fn view(app: &App) -> View<'_> {
    let mut top = column![header(app), column![link_field(app), pulse(app)].spacing(4)].spacing(16);
    if let Some(status) = &app.setup {
        let mut line = row![muted(status.clone())].spacing(12).align_y(Alignment::Center);
        if app.setup_failed {
            line = line.push(action(t().retry, Message::RetrySetup));
        }
        top = top.push(line);
    }
    let mut page = column![
        container(top).padding([0, 24]),
        scrollable(container(body(app)).padding([14, 24]))
            .height(Length::Fill)
            .spacing(2),
    ]
    .padding([18, 0]);
    if !app.jobs.is_empty() {
        let list = Column::with_children(app.jobs.iter().map(job)).spacing(8);
        page = page.push(
            container(container(scrollable(list).spacing(6)).max_height(170.0)).padding([0, 24]),
        );
    }
    page.into()
}

fn header(app: &App) -> View<'_> {
    let folder = app
        .config
        .dest
        .file_name()
        .map_or_else(|| app.config.dest.display().to_string(), |n| n.to_string_lossy().into_owned());
    let mut line = row![
        image(app.logo.clone()).width(26).height(26),
        text("multidown").font(SIGN).size(23),
        updater(app),
        space::horizontal()
    ]
    .spacing(9)
    .align_y(Alignment::Center);
    let session = match &app.config.session {
        Session::None => None,
        Session::Browser(browser) => Some(fill(t().session_of, browser.name())),
        Session::CookiesFile(_) => Some(fill(t().session_of, "cookies.txt")),
    };
    if let Some(session) = session {
        line = line.push(muted(session)).push(action(t().remove, Message::ForgetSession));
        line = line.push(space::horizontal().width(10));
    }
    line.push(muted(fill(t().save_in, folder)))
        .push(action(t().change, Message::PickFolder))
        .into()
}

/// El botón de actualizar la aplicación, siempre a la vista.
fn updater(app: &App) -> View<'_> {
    let t = t();
    match &app.release {
        Update::Idle => action(t.check_updates, Message::CheckUpdate),
        Update::Checking => muted(t.checking).into(),
        Update::Current => action(fill(t.up_to_date, VERSION), Message::CheckUpdate),
        Update::Available(release) => button(text(fill(t.update_to, &release.version)).size(13))
            .padding([4, 9])
            .style(theme::main_action)
            .on_press_maybe(app.jobs.iter().all(|j| j.result.is_some()).then_some(Message::InstallUpdate))
            .into(),
        Update::Installing => muted(t.updating).into(),
        Update::Failed(error) => iced::widget::tooltip(
            action(t.update_failed, Message::CheckUpdate),
            container(muted(error.as_str())).padding(8).style(theme::surface),
            iced::widget::tooltip::Position::Bottom,
        )
        .into(),
    }
}

fn link_field(app: &App) -> View<'_> {
    let field = text_input(t().paste_link, &app.input)
        .id(Id::new(INPUT))
        .on_input(Message::Input)
        .on_paste(Message::Pasted)
        .on_submit(Message::Submit)
        .size(17)
        .padding([13, 14])
        .style(theme::input);
    let paste = button(text(t().paste).font(SIGN).size(17))
        .padding([13, 22])
        .style(theme::main_action)
        .on_press(Message::GlobalPaste);
    row![field, paste].spacing(8).align_y(Alignment::Center).into()
}

/// Tramo que recorre la línea mientras se analiza. Quieta, no ocupa CPU.
fn pulse(app: &App) -> View<'_> {
    let Some(since) = app.loading_since.filter(|_| matches!(app.analysis, Analysis::Loading(_))) else {
        return space().height(3).into();
    };
    let before = pulse_offset(since.elapsed().as_millis());
    row![
        space().width(Length::FillPortion(before)),
        container(space())
            .width(Length::FillPortion(240))
            .height(3)
            .style(|theme: &Theme| theme::fill(theme.palette().primary)),
        space().width(Length::FillPortion(1000 - 240 - before)),
    ]
    .into()
}

/// Milésimas a la izquierda del tramo.
fn pulse_offset(millis: u128) -> u16 {
    // En u32: 1099 × 758 no cabe en u16.
    1 + ((millis % 1100) as u32 * 758 / 1100) as u16
}

fn body(app: &App) -> View<'_> {
    match &app.analysis {
        Analysis::Idle => welcome(),
        Analysis::Waiting(_) => muted(t().waiting).into(),
        Analysis::Loading(link) => text(fill(t().analyzing, site_name(link.site)))
            .font(SIGN)
            .size(19)
            .into(),
        Analysis::Failed { error, .. } => failure(app, error),
        Analysis::Done { link, media, .. } => match &media.content {
            Content::Video { video, audio } => {
                let mut columns = row![].spacing(18);
                if !video.is_empty() {
                    let largest = video.iter().filter_map(|v| v.bytes).max();
                    let mut list = column![heading(t().video)].spacing(4);
                    for v in video {
                        list = list.push(option(
                            app,
                            v.label.clone(),
                            quality(&v.label),
                            size(v.bytes),
                            share(v.bytes, largest),
                            |theme| theme.palette().primary,
                            Choice::Video(v.height),
                        ));
                    }
                    columns = columns.push(list.width(Length::Fill));
                }
                let mut side = column![].spacing(4);
                if !audio.is_empty() {
                    let largest = audio.iter().filter_map(|a| a.bytes).max();
                    side = side.push(heading(t().audio));
                    for a in audio {
                        side = side.push(option(
                            app,
                            audio_name(a.kind),
                            "",
                            size(a.bytes),
                            share(a.bytes, largest),
                            |theme| theme.palette().success,
                            Choice::Audio(a.kind),
                        ));
                    }
                }
                if media.thumbnail.is_some() {
                    side = side.push(space().height(10)).push(heading(t().image)).push(option(
                        app,
                        t().thumbnail.into(),
                        "",
                        "JPG".into(),
                        0,
                        |theme| theme.palette().primary,
                        Choice::Thumbnail,
                    ));
                }
                columns = columns.push(side.width(Length::Fill));
                column![card(app, link.site, media), columns].spacing(18).into()
            }
            Content::Gallery(items) => gallery(app, link.site, media, items),
        },
    }
}

fn welcome<'a>() -> View<'a> {
    let key = |label: &'a str| {
        container(text(label).font(SIGN).size(22))
            .padding([6, 14])
            .style(theme::surface)
    };
    let shortcut = row![
        text(t().copy_and_press).font(SIGN).size(22),
        key("Ctrl"),
        key("V"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let sites = [
        "YouTube", "X", "Instagram", "TikTok", "Facebook", "Reddit", "Pinterest", "Twitch",
        "SoundCloud", "Bluesky", "LinkedIn", "Vimeo",
    ];
    let chips = sites.map(|name| {
        container(muted(name)).padding([4, 10]).style(theme::surface).into()
    });
    column![shortcut, row(chips).spacing(6).wrap()]
        .spacing(22)
        .padding([28, 0])
        .into()
}

/// Título y, debajo, de dónde viene.
fn about<'a>(site: Site, media: &'a Media) -> Column<'a, Message> {
    let mut facts = row![
        container(text(site_name(site)).font(SIGN).size(13))
            .padding([2, 8])
            .style(theme::surface)
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if let Some(author) = &media.author {
        facts = facts.push(muted(author.as_str()));
    }
    if let Some(duration) = media.duration {
        facts = facts.push(muted(clock(duration)));
    }
    column![text(&media.title).font(SIGN).size(20), facts]
        .spacing(8)
        .width(Length::Fill)
}

fn card<'a>(app: &'a App, site: Site, media: &'a Media) -> View<'a> {
    let mut line = row![].spacing(16);
    if let Some(handle) = app.previews.get(&0) {
        line = line.push(image(handle).width(192).height(108).border_radius(8.0));
    }
    line.push(about(site, media)).into()
}

fn gallery<'a>(app: &'a App, site: Site, media: &'a Media, items: &'a [Item]) -> View<'a> {
    let all = if items.len() == 1 {
        t().download.to_owned()
    } else {
        fill(t().download_all, items.len())
    };
    let pick = |choice| app.can_download().then_some(Message::Pick(choice));
    let everything = button(text(all).font(SIGN).size(17))
        .padding([11, 20])
        .style(theme::main_action)
        .on_press_maybe(pick(Choice::AllItems));
    let tiles = items.iter().map(|item| {
        let kind = match item.kind {
            ItemKind::Image => t().photo,
            ItemKind::Video => t().clip,
            ItemKind::Gif => "GIF",
        };
        let picture: View<'a> = match app.previews.get(&item.index) {
            Some(handle) => image(handle).width(150).height(130).border_radius(6.0).into(),
            None => container(text(kind).font(SIGN).size(20))
                .center_x(150)
                .center_y(130)
                .style(theme::surface)
                .into(),
        };
        let save = button(picture)
            .padding(3)
            .style(theme::tile)
            .on_press_maybe(pick(Choice::Item(item.index)));
        let mut under = row![muted(format!("{kind} {}", item.index)), space::horizontal()]
            .align_y(Alignment::Center)
            .padding([0, 3])
            .width(156);
        if item.kind == ItemKind::Gif {
            under = under.push(
                button(text(t().as_gif).size(12))
                    .padding([2, 6])
                    .style(theme::quiet)
                    .on_press_maybe(pick(Choice::ItemAsGif(item.index))),
            );
        }
        column![save, under].spacing(4).into()
    });
    column![
        row![about(site, media), everything].spacing(14),
        row(tiles).spacing(8).wrap()
    ]
    .spacing(16)
    .into()
}

/// Una calidad. La barra del fondo dice cuánto pesa frente a la mayor.
fn option<'a>(
    app: &App,
    name: String,
    note: &'a str,
    detail: String,
    share: u16,
    color: fn(&Theme) -> Color,
    choice: Choice,
) -> View<'a> {
    let line = row![
        text(name).font(SIGN).size(17),
        text(note).size(12),
        space::horizontal(),
        text(detail).size(13)
    ]
    .spacing(8)
    .padding([8, 12])
    .align_y(Alignment::Center);
    let mut layers = stack![line];
    if share > 0 {
        let bar = row![
            container(space())
                .width(Length::FillPortion(share))
                .height(Length::Fill)
                .style(move |theme: &Theme| theme::weight(color(theme))),
            space().width(Length::FillPortion(1001 - share)),
        ];
        layers = layers.push_under(bar);
    }
    button(layers)
        .width(Length::Fill)
        .padding(0)
        .style(theme::block)
        .on_press_maybe(app.can_download().then_some(Message::Pick(choice)))
        .into()
}

/// Ancho de la barra en milésimas. Raíz cuadrada para que las pequeñas se vean.
fn share(bytes: Option<u64>, largest: Option<u64>) -> u16 {
    match (bytes, largest) {
        (Some(bytes), Some(largest)) if largest > 0 => {
            ((bytes as f64 / largest as f64).sqrt() * 1000.0).clamp(1.0, 1000.0) as u16
        }
        _ => 0,
    }
}

fn quality(label: &str) -> &'static str {
    match label {
        "4320p" => "8K",
        "2160p" => "4K",
        "1440p" => "2K",
        "1080p" => "Full HD",
        "720p" => "HD",
        _ => "",
    }
}

/// Frase y salidas posibles de cada fallo.
pub fn explain(error: &ProbeError, browsers: &[Browser]) -> (&'static str, Vec<(String, Message)>) {
    let t = t();
    let one = |label: &str, message| vec![(label.to_owned(), message)];
    // Un botón por navegador instalado, el archivo y volver a probar.
    let session = || {
        let mut all: Vec<(String, Message)> = browsers
            .iter()
            .map(|b| (fill(t.use_browser, b.name()), Message::UseBrowser(*b)))
            .collect();
        all.push((t.pick_cookies.to_owned(), Message::PickCookies));
        all.push((t.retry.to_owned(), Message::Retry));
        all
    };
    match error {
        ProbeError::NeedsLogin => (t.needs_login, session()),
        ProbeError::Blocked => (t.blocked, session()),
        ProbeError::Cookies => (t.cookies, session()),
        ProbeError::RateLimited => (t.rate_limited, one(t.retry, Message::Retry)),
        ProbeError::Unsupported => (t.unsupported, vec![]),
        ProbeError::Offline => (t.offline, one(t.retry, Message::Retry)),
        ProbeError::Outdated => (t.outdated, one(t.update, Message::UpdateEngines)),
        ProbeError::Playlist => (t.playlist, vec![]),
        ProbeError::Engine(_) => (t.failed, one(t.retry, Message::Retry)),
    }
}

fn failure<'a>(app: &'a App, error: &ProbeError) -> View<'a> {
    let (sentence, actions) = explain(error, &app.browsers);
    let offers_session = actions.iter().any(|a| matches!(a.1, Message::UseBrowser(_)));
    let mut buttons: Vec<View<'a>> = actions.into_iter().map(|(l, m)| action(l, m)).collect();
    if matches!(&app.analysis, Analysis::Failed { detail, .. } if !detail.is_empty()) {
        buttons.push(action(t().copy_detail, Message::CopyDetail));
    }
    let mut all = column![
        text(sentence).font(SIGN).size(19).style(text::danger),
        row(buttons).spacing(6).wrap()
    ]
    .spacing(12);
    // Solo se nombran los que están en este equipo.
    // Solo Windows cifra las cookies de esos navegadores de modo que no se pueden leer.
    let locked: Vec<&str> = app
        .browsers
        .iter()
        .filter(|b| cfg!(windows) && matches!(b, Browser::Chrome | Browser::Edge | Browser::Brave))
        .map(|b| b.name())
        .collect();
    if offers_session && !locked.is_empty() {
        all = all.push(muted(fill(t().cookies_hint, locked.join(", "))));
    }
    if let ProbeError::Engine(line) = error {
        all = all.push(muted(line.clone()));
    }
    if app.updating {
        all = all.push(muted(t().updating));
    }
    all.into()
}

fn job(job: &Job) -> View<'_> {
    let name = column![
        text(shorten(&job.title, 52)).size(13),
        muted(job.what.clone())
    ];
    let line = match &job.result {
        None => return running(job, name),
        Some(Ok(outcome)) => {
            let first = outcome.files[0].clone();
            let mut line = row![name, space::horizontal()];
            if outcome.incomplete {
                line = line.push(text(t().incomplete).size(13).style(text::danger));
            } else {
                line = line.push(text(t().saved).font(SIGN).size(14).style(text::success));
            }
            if super::openable(&first) {
                line = line.push(action(t().open, Message::Open(first.clone())));
            }
            line.push(action(t().reveal, Message::Reveal(first)))
        }
        Some(Err(error)) => {
            let reason = match error {
                Error::Failed(ProbeError::Engine(line)) => shorten(line, 60),
                Error::Failed(other) => explain(other, &[]).0.to_owned(),
                Error::Cancelled => t().cancelled.to_owned(),
            };
            row![name, space::horizontal(), text(reason).size(13).style(text::danger)]
        }
    };
    let line = line
        .push(action("×", Message::Dismiss(job.id)))
        .spacing(8)
        .align_y(Alignment::Center);
    container(line).padding([8, 12]).style(theme::surface).into()
}

fn running<'a>(job: &Job, name: Column<'a, Message>) -> View<'a> {
    let p = job.progress;
    let fraction = p.total.filter(|t| *t > 0).map_or(0.0, |t| p.done as f32 / t as f32);
    let mut status = Vec::new();
    if p.files > 0 {
        status.push(fill(t().files, p.files));
    }
    if p.total.is_some() {
        status.push(format!("{:.0} %", fraction * 100.0));
    }
    status.extend(p.speed.map(|s| decimal(format!("{:.1} MB/s", s / 1_000_000.0))));
    status.extend(p.eta.map(|s| fill(t().time_left, clock(s))));
    if status.is_empty() {
        status.push(t().starting.into());
    }
    let line = row![
        name,
        space::horizontal(),
        text(status.join("   ")).size(13),
        action(t().cancel, Message::Cancel(job.id))
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let bar = progress_bar(0.0..=1.0, fraction).girth(6).style(theme::progress);
    container(column![line, bar].spacing(6))
        .padding([8, 12])
        .style(theme::surface)
        .into()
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
        Choice::Thumbnail => t().thumbnail.to_owned(),
        Choice::Item(n) => fill(t().item, n),
        Choice::AllItems => t().all.to_owned(),
        Choice::ItemAsGif(n) => format!("GIF {n}"),
    }
}

fn action<'a>(label: impl text::IntoFragment<'a>, message: Message) -> View<'a> {
    button(text(label).size(13))
        .padding([4, 9])
        .style(theme::quiet)
        .on_press(message)
        .into()
}

fn muted<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(content)
        .size(13)
        .style(|theme: &Theme| text::Style { color: Some(theme::faded(theme, 0.66)) })
}

fn heading<'a>(label: &'a str) -> View<'a> {
    container(text(label).font(SIGN).size(15)).padding([0, 2]).into()
}

fn audio_name(kind: AudioOption) -> String {
    match kind {
        AudioOption::Mp3(kbps) => format!("MP3 {kbps}"),
        AudioOption::M4a => t().original.to_owned(),
    }
}

fn size(bytes: Option<u64>) -> String {
    match bytes {
        None => "—".to_owned(),
        Some(b) if b >= 1_000_000_000 => decimal(format!("{:.1} GB", b as f64 / 1e9)),
        Some(b) if b >= 10_000_000 => format!("{:.0} MB", b as f64 / 1e6),
        Some(b) => decimal(format!("{:.1} MB", b as f64 / 1e6)),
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
        Site::Other => t().the_link,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_animacion_no_se_sale_de_la_linea() {
        for millis in 0..2500 {
            let before = pulse_offset(millis);
            assert!((1..=759).contains(&before), "{millis}: {before}");
        }
    }

    #[test]
    fn la_barra_de_peso_va_de_nada_a_todo() {
        assert_eq!(share(Some(100), Some(100)), 1000);
        assert_eq!(share(Some(25), Some(100)), 500);
        assert_eq!(share(Some(0), Some(100)), 1);
        assert_eq!(share(None, Some(100)), 0);
    }
}
