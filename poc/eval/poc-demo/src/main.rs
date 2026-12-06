fn main() {
    if std::env::args().any(|arg| arg == "--bench") {
        match poc_demo::run_bench() {
            Ok(report) => {
                println!("{report}");
                std::process::exit(0);
            }
            Err(error) => {
                eprintln!("POC bench failed: {error}");
                std::process::exit(1);
            }
        }
    }
    match poc_demo::run_demo() {
        Ok(()) => std::process::exit(0),
        Err(error) => {
            eprintln!("POC demo failed: {error}");
            std::process::exit(1);
        }
    }
}
