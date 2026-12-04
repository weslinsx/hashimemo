#[path = "../theme.rs"]
mod theme;
#[path = "../settings.rs"]
mod settings;
#[path = "../store.rs"]
mod store;
#[path = "../sync/mod.rs"]
mod sync;
#[path = "../cli.rs"]
mod cli;

fn main() {
    match cli::run() {
        Some(code) => std::process::exit(code),
        None => {
            let _ = cli::help();
            std::process::exit(2);
        }
    }
}
