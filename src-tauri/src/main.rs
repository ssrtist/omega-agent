#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use omega_lib::backup::{state_backup, state_restore};
use omega_lib::config::{load_config_at, sh_home};
use omega_lib::doctor::run_doctor;
use omega_lib::engine::agy::AgyBackend;
use omega_lib::engine::EngineBackend;
use omega_lib::installer::{
    default_install_dest, run_install, run_uninstall, InstallOptions, UninstallOptions,
};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn attach_parent_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn write_out_json(out_path: Option<String>, val: &Value) {
    let pretty = serde_json::to_string_pretty(val).unwrap_or_else(|_| "{}".into());
    if let Some(p) = out_path {
        let _ = fs::write(p, &pretty);
    } else {
        println!("{pretty}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first().map(|s| s.as_str()) {
        match first {
            "--version" => {
                attach_parent_console();
                println!("Omega Agent {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--doctor" => {
                attach_parent_console();
                let home = sh_home();
                let cfg = load_config_at(&home);
                let agy_cfg = cfg.get("agyPath").and_then(|v| v.as_str()).unwrap_or("agy");
                let backend = AgyBackend::new();
                let eng = backend.resolve(agy_cfg);
                let res = run_doctor(&eng, None, true);
                write_out_json(flag_value(&args, "--out"), &res);
                let ok = res.get("coreOk").and_then(|v| v.as_bool()).unwrap_or(false);
                std::process::exit(if ok { 0 } else { 1 });
            }
            "--install" => {
                attach_parent_console();
                let quiet = has_flag(&args, "--quiet");
                let close_running = has_flag(&args, "--close-running");
                let src_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_else(|| PathBuf::from("."));
                let dest_dir = flag_value(&args, "--dest")
                    .map(PathBuf::from)
                    .unwrap_or_else(default_install_dest);
                if close_running {
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        let self_pid = std::process::id();
                        let exe_name = std::env::current_exe()
                            .ok()
                            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                            .unwrap_or_else(|| "omega.exe".to_string());
                        let _ = std::process::Command::new("taskkill")
                            .args(["/F", "/FI", &format!("PID ne {self_pid}"), "/IM", &exe_name])
                            .creation_flags(0x0800_0000)
                            .output();
                    }
                    #[cfg(unix)]
                    {
                        let self_pid = std::process::id();
                        if let Ok(out) = std::process::Command::new("ps")
                            .args(["-axo", "pid=,comm="])
                            .output()
                        {
                            for line in String::from_utf8_lossy(&out.stdout).lines() {
                                let mut parts = line.split_whitespace();
                                let Some(pid_s) = parts.next() else { continue };
                                let Some(comm) = parts.next() else { continue };
                                let base = comm.rsplit('/').next().unwrap_or(comm);
                                if base == "omega" {
                                    if let Ok(pid) = pid_s.parse::<u32>() {
                                        if pid != self_pid {
                                            unsafe {
                                                libc::kill(pid as libc::pid_t, libc::SIGTERM);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let opts = InstallOptions {
                    src_dir,
                    dest_dir,
                    add_path: !has_flag(&args, "--no-path"),
                    start_menu: !has_flag(&args, "--no-shortcut"),
                    desktop: has_flag(&args, "--desktop"),
                };
                let mut res = run_install(&opts);
                let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                if ok && !has_flag(&args, "--no-doctor") {
                    let home = sh_home();
                    let cfg = load_config_at(&home);
                    let agy_cfg = cfg.get("agyPath").and_then(|v| v.as_str()).unwrap_or("agy");
                    let backend = AgyBackend::new();
                    let eng = backend.resolve(agy_cfg);
                    res["doctor"] = run_doctor(&eng, None, false);
                }
                let out_path = flag_value(&args, "--out");
                if out_path.is_some() || !quiet {
                    write_out_json(out_path, &res);
                }
                std::process::exit(if ok { 0 } else { 1 });
            }
            "--uninstall" => {
                attach_parent_console();
                let dest_dir = flag_value(&args, "--dest")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    })
                    .unwrap_or_else(default_install_dest);
                let res = run_uninstall(&UninstallOptions {
                    dest_dir,
                    delete_data: has_flag(&args, "--delete-data"),
                    delete_secrets: has_flag(&args, "--delete-secrets"),
                });
                let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                write_out_json(flag_value(&args, "--out"), &res);
                std::process::exit(if ok { 0 } else { 1 });
            }
            "backup" => {
                attach_parent_console();
                let include_wc = has_flag(&args, "--include-work-caches");
                let out_zip = args
                    .iter()
                    .skip(1)
                    .find(|a| !a.starts_with("--"))
                    .map(PathBuf::from);
                let home = sh_home();
                match state_backup(&home, out_zip.as_deref(), include_wc) {
                    Ok(v) => {
                        write_out_json(flag_value(&args, "--out"), &v);
                        std::process::exit(0);
                    }
                    Err(e) => {
                        write_out_json(flag_value(&args, "--out"), &json!({ "ok": false, "error": e }));
                        std::process::exit(1);
                    }
                }
            }
            "restore" => {
                attach_parent_console();
                let Some(arc) = args.iter().skip(1).find(|a| !a.starts_with("--")) else {
                    eprintln!("Usage: omega.exe restore <archive.zip> [--out FILE]");
                    std::process::exit(2);
                };
                let home = sh_home();
                match state_restore(&home, &PathBuf::from(arc)) {
                    Ok(v) => {
                        write_out_json(flag_value(&args, "--out"), &v);
                        std::process::exit(0);
                    }
                    Err(e) => {
                        write_out_json(flag_value(&args, "--out"), &json!({ "ok": false, "error": e }));
                        std::process::exit(1);
                    }
                }
            }
            "--setup" => {
                // Launch the GUI directly into the Setup Wizard (SWZ-01..06)
                std::env::set_var("SH_LAUNCH_SETUP", "1");
            }
            _ => {}
        }
    }

    // First non-flag argument is the project folder (03 §2.3)
    let workspace_arg = args.into_iter().find(|a| !a.starts_with("--"));
    omega_lib::run(workspace_arg);
}
