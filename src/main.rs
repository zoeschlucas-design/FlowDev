fn main() {
    if let Err(e) = flow::cli(false) {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
