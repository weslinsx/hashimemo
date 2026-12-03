fn main() {
    match hashimemo::cli::run() {
        Some(code) => std::process::exit(code),
        None => {
            let _ = hashimemo::cli::help();
            std::process::exit(2);
        }
    }
}
