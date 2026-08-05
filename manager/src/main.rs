mod config;
mod helper;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => helper::run(),
        _ => eprintln!("gui mode not implemented yet"),
    }
}
