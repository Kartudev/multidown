#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> iced::Result {
    multidown::ui::run(std::time::Instant::now())
}
