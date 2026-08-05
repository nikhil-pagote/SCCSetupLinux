mod config;
mod helper;
#[allow(dead_code)] // geocode/service_active/daemon_version are consumed by the GUI in Task 4
mod geocode;

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--helper") => helper::run(),
        _ => eprintln!("gui mode not implemented yet"),
    }
}
