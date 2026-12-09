#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn attach_parent_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first().map(|s| s.as_str()) {
        match first {
            "--version" => {
                attach_parent_console();
                println!("Simple Harness {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--install" | "--uninstall" | "--setup" | "--doctor" | "--doctor-fix" | "backup"
            | "restore" => {
                attach_parent_console();
                eprintln!("CLI mode '{first}' will be completed in Milestone 10.");
                std::process::exit(2);
            }
            _ => {}
        }
    }

    // First non-flag argument is the project folder (03 §2.3)
    let workspace_arg = args.into_iter().find(|a| !a.starts_with("--"));
    harness_lib::run(workspace_arg);
}
