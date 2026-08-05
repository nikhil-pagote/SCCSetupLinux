mod config;
mod geocode;
mod gui;
mod helper;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => helper::run(),
        _ => gui::run(),
    }
}
