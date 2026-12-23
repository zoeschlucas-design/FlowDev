fn main() {
    if let Err(e) = flow::cli(true) {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
