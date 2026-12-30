mod config;
mod ftp;
mod listing;
mod pathutil;
mod timeutil;

use std::io::Write;
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", config::HELP);
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("winftp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let cfg = match config::Config::from_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}\n\n{}", config::HELP);
            std::process::exit(2);
        }
    };
    let root = match std::fs::canonicalize(&cfg.root) {
        Ok(p) if p.is_dir() => p,
        Ok(_) => {
            eprintln!("error: root is not a folder: {}", cfg.root.display());
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("error: cannot open root {}: {e}", cfg.root.display());
            std::process::exit(2);
        }
    };
    let cfg = Arc::new(config::Config { root, ..cfg });

    let listener = match TcpListener::bind((cfg.bind, cfg.port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("error: cannot listen on {}:{}: {e}", cfg.bind, cfg.port);
            std::process::exit(1);
        }
    };

    print_banner(&cfg);
    let _ = std::io::stdout().flush();

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let cfg = Arc::clone(&cfg);
                std::thread::spawn(move || ftp::handle_connection(s, cfg));
            }
            Err(e) => eprintln!("accept error: {e}"),
        }
    }
}

fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_unspecified() || ip.is_loopback() {
        None
    } else {
        Some(ip)
    }
}

fn print_banner(cfg: &config::Config) {
    println!("WinFTP {} - FTP server for Windows Explorer", env!("CARGO_PKG_VERSION"));
    println!("  Root   : {}", cfg.root.display());
    println!("  Listen : {}:{}", cfg.bind, cfg.port);
    match (&cfg.user, &cfg.pass) {
        (Some(u), Some(_)) => println!("  Login  : user \"{}\" with the password you set", u),
        _ => println!("  Login  : anonymous (any user name and password)"),
    }
    if cfg.read_only {
        println!("  Mode   : read-only");
    }
    println!("  Open in Windows Explorer:");
    if let Some(ip) = lan_ip() {
        if cfg.bind.is_unspecified() || cfg.bind == ip {
            println!("    ftp://{}:{}/", ip, cfg.port);
        }
    }
    if cfg.bind.is_unspecified() || cfg.bind.is_loopback() {
        println!("    ftp://127.0.0.1:{}/", cfg.port);
    }
    println!("  Press Ctrl+C to stop.\n");
}
