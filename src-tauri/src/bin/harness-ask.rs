fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("harness-ask {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    eprintln!("harness-ask protocol will be implemented in Milestone 3.");
    std::process::exit(2);
}
