fn main() {
    match poc_demo::run_demo() {
        Ok(()) => std::process::exit(0),
        Err(error) => {
            eprintln!("POC demo failed: {error}");
            std::process::exit(1);
        }
    }
}
