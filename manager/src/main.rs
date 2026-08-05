mod config;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => eprintln!("helper mode not implemented yet"),
        _ => eprintln!("gui mode not implemented yet"),
    }
}
