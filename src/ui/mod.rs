use std::time::Instant;

use iced::widget::{Id, column, operation, text_input};
use iced::{Element, Size, Subscription, Task};

#[derive(Debug, Clone)]
enum Message {
    Input(String),
    FirstFrame,
}

struct App {
    input: String,
    start: Instant,
    drawn: bool,
}

pub fn run(start: Instant) -> iced::Result {
    iced::application(
        move || {
            let app = App { input: String::new(), start, drawn: false };
            (app, operation::focus(Id::new("link")))
        },
        App::update,
        App::view,
    )
    .title("multidown")
    .subscription(App::subscription)
    .window(iced::window::Settings {
        size: Size::new(760.0, 560.0),
        min_size: Some(Size::new(620.0, 420.0)),
        ..Default::default()
    })
    .run()
}

impl App {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Input(value) => self.input = value,
            Message::FirstFrame => {
                self.drawn = true;
                if let Some(path) = std::env::var_os("MULTIDOWN_TIMING") {
                    let ms = self.start.elapsed().as_millis();
                    let _ = std::fs::write(path, ms.to_string());
                    return iced::exit();
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.drawn {
            Subscription::none()
        } else {
            iced::window::frames().map(|_| Message::FirstFrame)
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let input = text_input("Pega un enlace", &self.input)
            .id(Id::new("link"))
            .on_input(Message::Input)
            .padding(12);
        column![input].padding(16).into()
    }
}
