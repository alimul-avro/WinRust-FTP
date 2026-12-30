use std::net::IpAddr;
use std::path::PathBuf;

pub const HELP: &str = "\
WinFTP - tiny FTP server for Windows Explorer

USAGE:
    winftp [OPTIONS]

OPTIONS:
    --root <DIR>       Folder to share (default: current folder)
    --bind <IP>        Address to listen on (default: 0.0.0.0)
    --port <PORT>      Port to listen on (default: 3721)
    --user <NAME>      Login user name (default: anonymous access)
    --pass <PASS>      Login password (must be given with --user)
    --pasv-addr <IP>   Address to announce in passive mode (for NAT)
    --read-only        Block upload, delete, rename, mkdir and rmdir
    --timeout <SECS>   Idle and data timeout (default: 300)
    -h, --help         Show this help
    -V, --version      Show the version

EXAMPLE:
    winftp --root D:\\Share --port 3721
    winftp --root D:\\Share --port 3721 --user alice --pass secret

Then open ftp://192.168.10.150:3721/ in Windows Explorer.
";

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: IpAddr,
    pub port: u16,
    pub root: PathBuf,
    pub user: Option<String>,
    pub pass: Option<String>,
    pub pasv_addr: Option<IpAddr>,
    pub read_only: bool,
    pub timeout_secs: u64,
}

impl Config {
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let mut cfg = Config {
            bind: "0.0.0.0".parse().unwrap(),
            port: 3721,
            root: PathBuf::from("."),
            user: None,
            pass: None,
            pasv_addr: None,
            read_only: false,
            timeout_secs: 300,
        };
        let mut i = 0;
        while i < args.len() {
            let a = args[i].clone();
            let mut next = |name: &str| -> Result<String, String> {
                i += 1;
                args.get(i)
                    .cloned()
                    .ok_or_else(|| format!("missing value for {name}"))
            };
            match a.as_str() {
                "--root" => cfg.root = PathBuf::from(next("--root")?),
                "--bind" => {
                    cfg.bind = next("--bind")?
                        .parse()
                        .map_err(|_| "invalid IP for --bind".to_string())?
                }
                "--port" => {
                    cfg.port = next("--port")?
                        .parse()
                        .map_err(|_| "invalid port".to_string())?;
                    if cfg.port == 0 {
                        return Err("port must be 1-65535".into());
                    }
                }
                "--user" => cfg.user = Some(next("--user")?),
                "--pass" => cfg.pass = Some(next("--pass")?),
                "--pasv-addr" => {
                    cfg.pasv_addr = Some(
                        next("--pasv-addr")?
                            .parse()
                            .map_err(|_| "invalid IP for --pasv-addr".to_string())?,
                    )
                }
                "--read-only" => cfg.read_only = true,
                "--timeout" => {
                    cfg.timeout_secs = next("--timeout")?
                        .parse()
                        .map_err(|_| "invalid number for --timeout".to_string())?
                }
                other => return Err(format!("unknown argument: {other}")),
            }
            i += 1;
        }
        if cfg.user.is_some() != cfg.pass.is_some() {
            return Err("--user and --pass must be given together".into());
        }
        if cfg.user.as_deref() == Some("") {
            return Err("--user must not be empty".into());
        }
        if cfg.pass.as_deref() == Some("") {
            return Err("--pass must not be empty".into());
        }
        if cfg.timeout_secs == 0 {
            cfg.timeout_secs = 300;
        }
        Ok(cfg)
    }
}
