use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::config::Config;
use crate::listing::{self, Entry};
use crate::pathutil;
use crate::timeutil;

const MAX_LINE: usize = 4096;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ascii,
    Binary,
}

#[derive(Clone, Copy)]
enum ListKind {
    List,
    Nlst,
    Mlsd,
}

/// Slow down password guessing: wait after each failure, then disconnect.
const LOGIN_FAILURE_DELAY: Duration = Duration::from_secs(1);
const MAX_LOGIN_FAILURES: u32 = 5;

struct Session {
    cfg: Arc<Config>,
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    peer: SocketAddr,
    local_ip: IpAddr,
    cwd: String,
    user: Option<String>,
    logged_in: bool,
    failed_logins: u32,
    mode: Mode,
    rest: u64,
    rnfr: Option<String>,
    pasv: Option<TcpListener>,
    active: Option<SocketAddr>,
}

pub fn handle_connection(stream: TcpStream, cfg: Arc<Config>) {
    let peer = match stream.peer_addr() {
        Ok(a) => a,
        Err(_) => return,
    };
    let local_ip = match stream.local_addr() {
        Ok(a) => a.ip(),
        Err(_) => return,
    };
    let _ = stream.set_nodelay(true);
    let timeout = Duration::from_secs(cfg.timeout_secs);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut s = Session {
        cfg,
        writer: stream,
        reader: BufReader::new(reader_stream),
        peer,
        local_ip,
        cwd: "/".to_string(),
        user: None,
        logged_in: false,
        failed_logins: 0,
        mode: Mode::Binary,
        rest: 0,
        rnfr: None,
        pasv: None,
        active: None,
    };
    println!("[{}] connected", s.peer);
    let _ = s.send("220 WinFTP server ready.");
    loop {
        let mut line = String::new();
        match s.reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        if line.len() > MAX_LINE {
            let _ = s.send("500 Command line too long.");
            continue;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        let (cmd, arg) = match line.split_once(' ') {
            Some((c, a)) => (c.to_ascii_uppercase(), a.trim()),
            None => (line.to_ascii_uppercase(), ""),
        };
        if cmd.is_empty() {
            let _ = s.send("500 Command not understood.");
            continue;
        }
        log_command(&s, &cmd, arg);
        if !s.dispatch(&cmd, arg) {
            break;
        }
        if s.failed_logins >= MAX_LOGIN_FAILURES {
            let _ = s.send("421 Too many failed logins.");
            break;
        }
    }
    println!("[{}] disconnected", s.peer);
}

fn log_command(s: &Session, cmd: &str, arg: &str) {
    let shown = if cmd == "PASS" { "***" } else { arg };
    if shown.is_empty() {
        println!("[{}] {}", s.peer, cmd);
    } else {
        println!("[{}] {} {}", s.peer, cmd, shown);
    }
}

/// Compare without stopping at the first difference, so timing reveals nothing
/// about how much of the password was right.
fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

fn same_ip(a: IpAddr, b: IpAddr) -> bool {
    a == b || a.to_canonical() == b.to_canonical()
}

fn parse_port(arg: &str) -> Option<SocketAddr> {
    let nums: Vec<u16> = arg
        .split(',')
        .map(|p| p.trim().parse::<u16>().ok())
        .collect::<Option<Vec<u16>>>()?;
    if nums.len() != 6 {
        return None;
    }
    if nums[..4].iter().any(|&n| n > 255) {
        return None;
    }
    let ip = IpAddr::V4(Ipv4Addr::new(
        nums[0] as u8,
        nums[1] as u8,
        nums[2] as u8,
        nums[3] as u8,
    ));
    let port = nums[4] * 256 + nums[5];
    if port == 0 {
        return None;
    }
    Some(SocketAddr::new(ip, port))
}

fn parse_eprt(arg: &str) -> Option<SocketAddr> {
    let mut parts = arg.split('|');
    let _empty = parts.next()?;
    let proto = parts.next()?;
    let host = parts.next()?;
    let port = parts.next()?.parse::<u16>().ok()?;
    let ip: IpAddr = match proto {
        "1" => IpAddr::V4(host.parse::<Ipv4Addr>().ok()?),
        "2" => IpAddr::V6(host.parse::<Ipv6Addr>().ok()?),
        _ => return None,
    };
    if port == 0 {
        return None;
    }
    Some(SocketAddr::new(ip, port))
}

fn strip_list_options(arg: &str) -> &str {
    let arg = arg.trim();
    if arg.starts_with('-') {
        match arg.split_once(' ') {
            Some((_, rest)) => rest.trim(),
            None => "",
        }
    } else {
        arg
    }
}

fn copy_ascii_out(r: &mut impl Read, w: &mut impl Write) -> io::Result<()> {
    let mut buf = [0u8; 8192];
    let mut out: Vec<u8> = Vec::with_capacity(8192 + 1024);
    let mut prev_cr = false;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.clear();
        for &b in &buf[..n] {
            if b == b'\n' && !prev_cr {
                out.push(b'\r');
            }
            out.push(b);
            prev_cr = b == b'\r';
        }
        w.write_all(&out)?;
    }
    Ok(())
}

fn copy_ascii_in(r: &mut impl Read, w: &mut impl Write) -> io::Result<()> {
    let mut buf = [0u8; 8192];
    let mut out: Vec<u8> = Vec::with_capacity(8192);
    let mut prev_cr = false;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.clear();
        for &b in &buf[..n] {
            if prev_cr {
                if b != b'\n' {
                    out.push(b'\r');
                }
                prev_cr = false;
            }
            if b == b'\r' {
                prev_cr = true;
            } else {
                out.push(b);
            }
        }
        w.write_all(&out)?;
    }
    if prev_cr {
        w.write_all(b"\r")?;
    }
    Ok(())
}

impl Session {
    fn send(&mut self, msg: &str) -> io::Result<()> {
        self.writer.write_all(msg.as_bytes())?;
        self.writer.write_all(b"\r\n")?;
        self.writer.flush()
    }

    fn send_lines(&mut self, code: &str, first: &str, lines: &[String], last: &str) {
        let mut out = format!("{code}-{first}\r\n");
        for l in lines {
            out.push_str(l);
            out.push_str("\r\n");
        }
        out.push_str(&format!("{code} {last}\r\n"));
        let _ = self.writer.write_all(out.as_bytes());
        let _ = self.writer.flush();
    }

    fn require_login(&mut self) -> bool {
        if self.logged_in {
            true
        } else {
            let _ = self.send("530 Please login with USER and PASS.");
            false
        }
    }

    /// Resolve a path argument and check that it stays inside the shared root.
    fn resolve_arg(&mut self, arg: &str) -> Option<(String, PathBuf)> {
        let ftp = match pathutil::resolve(&self.cwd, arg) {
            Some(p) => p,
            None => {
                let _ = self.send("550 Invalid path.");
                return None;
            }
        };
        if !pathutil::is_inside(&self.cfg.root, &ftp) {
            let _ = self.send("550 Access denied.");
            return None;
        }
        let native = pathutil::to_native(&self.cfg.root, &ftp);
        Some((ftp, native))
    }

    /// Send 150 and open the data connection (passive or active).
    fn open_data(&mut self) -> Option<TcpStream> {
        let wait = Duration::from_secs(self.cfg.timeout_secs.min(30));
        if let Some(listener) = self.pasv.take() {
            match listener.accept() {
                Ok((s, _)) => {
                    let _ = s.set_read_timeout(Some(wait));
                    let _ = s.set_write_timeout(Some(wait));
                    return Some(s);
                }
                Err(_) => {
                    let _ = self.send("425 Cannot accept data connection.");
                    return None;
                }
            }
        }
        if let Some(addr) = self.active.take() {
            match TcpStream::connect_timeout(&addr, wait) {
                Ok(s) => {
                    let _ = s.set_read_timeout(Some(wait));
                    let _ = s.set_write_timeout(Some(wait));
                    return Some(s);
                }
                Err(_) => {
                    let _ = self.send("425 Cannot connect to data port.");
                    return None;
                }
            }
        }
        let _ = self.send("425 Use PASV, EPSV or PORT first.");
        None
    }

    fn start_data(&mut self, desc: &str) -> Option<TcpStream> {
        let _ = self.send(&format!("150 Opening {} data connection.", desc));
        self.open_data()
    }

    fn finish_data(&mut self, res: io::Result<()>) {
        match res {
            Ok(()) => {
                let _ = self.send("226 Transfer complete.");
            }
            Err(_) => {
                let _ = self.send("426 Connection closed; transfer aborted.");
            }
        }
    }

    fn dispatch(&mut self, cmd: &str, arg: &str) -> bool {
        match cmd {
            "USER" => self.cmd_user(arg),
            "PASS" => self.cmd_pass(arg),
            "QUIT" => {
                let _ = self.send("221 Goodbye.");
                return false;
            }
            "NOOP" => {
                let _ = self.send("200 NOOP ok.");
            }
            "SYST" => {
                let _ = self.send("215 UNIX Type: L8");
            }
            "FEAT" => self.cmd_feat(),
            "OPTS" => {
                if arg.to_ascii_uppercase().starts_with("UTF8") {
                    let _ = self.send("200 Always in UTF-8 mode.");
                } else {
                    let _ = self.send("501 Option not supported.");
                }
            }
            "HELP" => {
                let _ = self.send("214 Commands: USER PASS QUIT SYST FEAT OPTS PWD CWD CDUP TYPE MODE STRU PASV EPSV PORT EPRT LIST NLST MLSD MLST RETR STOR APPE DELE MKD RMD RNFR RNTO SIZE MDTM REST ABOR NOOP STAT");
            }
            "CLNT" => {
                let _ = self.send("200 Client noted.");
            }
            "AUTH" => {
                let _ = self.send("534 TLS is not supported.");
            }
            "PWD" | "XPWD" => {
                if self.require_login() {
                    let cwd = self.cwd.clone();
                    let _ = self.send(&format!("257 \"{}\" is the current directory.", cwd));
                }
            }
            "CWD" | "XCWD" => self.cmd_cwd(arg),
            "CDUP" | "XCUP" => self.cmd_cwd(".."),
            "TYPE" => self.cmd_type(arg),
            "MODE" => {
                if arg.eq_ignore_ascii_case("S") {
                    let _ = self.send("200 Mode S ok.");
                } else {
                    let _ = self.send("504 Only stream mode is supported.");
                }
            }
            "STRU" => {
                if arg.eq_ignore_ascii_case("F") {
                    let _ = self.send("200 Structure F ok.");
                } else {
                    let _ = self.send("504 Only file structure is supported.");
                }
            }
            "ALLO" => {
                let _ = self.send("202 ALLO not needed.");
            }
            "PASV" => self.cmd_pasv(),
            "EPSV" => self.cmd_epsv(arg),
            "PORT" => self.cmd_port(arg),
            "EPRT" => self.cmd_eprt(arg),
            "LIST" => self.cmd_list(arg, ListKind::List),
            "NLST" => self.cmd_list(arg, ListKind::Nlst),
            "MLSD" => self.cmd_list(arg, ListKind::Mlsd),
            "MLST" => self.cmd_mlst(arg),
            "RETR" => self.cmd_retr(arg),
            "STOR" => self.cmd_stor(arg, false),
            "APPE" => self.cmd_stor(arg, true),
            "DELE" => self.cmd_dele(arg),
            "MKD" | "XMKD" => self.cmd_mkd(arg),
            "RMD" | "XRMD" => self.cmd_rmd(arg),
            "RNFR" => self.cmd_rnfr(arg),
            "RNTO" => self.cmd_rnto(arg),
            "SIZE" => self.cmd_size(arg),
            "MDTM" => self.cmd_mdtm(arg),
            "REST" => {
                match arg.parse::<u64>() {
                    Ok(n) => {
                        self.rest = n;
                        let _ = self.send(&format!(
                            "350 Restarting at {}. Send STORE or RETRIEVE.",
                            n
                        ));
                    }
                    Err(_) => {
                        let _ = self.send("501 Invalid restart offset.");
                    }
                }
            }
            "ABOR" => {
                self.pasv = None;
                self.active = None;
                let _ = self.send("226 ABOR command successful.");
            }
            "STAT" => self.cmd_stat(arg),
            "SITE" => {
                let _ = self.send("502 SITE not implemented.");
            }
            _ => {
                let _ = self.send("502 Command not implemented.");
            }
        }
        true
    }

    fn cmd_user(&mut self, arg: &str) {
        self.logged_in = false;
        self.cwd = "/".to_string();
        self.rest = 0;
        self.rnfr = None;
        if arg.is_empty() {
            self.user = None;
            let _ = self.send("501 Missing user name.");
            return;
        }
        self.user = Some(arg.to_string());
        match self.cfg.user.as_deref() {
            Some(_) => {
                let _ = self.send("331 User name OK. Password required.");
            }
            None => {
                let _ = self.send("331 Anonymous login OK. Send any password.");
            }
        }
    }

    fn cmd_pass(&mut self, arg: &str) {
        let pending = match self.user.clone() {
            Some(u) => u,
            None => {
                let _ = self.send("503 Login with USER first.");
                return;
            }
        };
        match (self.cfg.user.as_deref(), self.cfg.pass.as_deref()) {
            (Some(u), Some(p)) => {
                if pending.eq_ignore_ascii_case(u) && same_secret(arg, p) {
                    self.failed_logins = 0;
                    self.logged_in = true;
                    let _ = self.send("230 Login successful.");
                } else {
                    self.user = None;
                    self.logged_in = false;
                    self.failed_logins += 1;
                    std::thread::sleep(LOGIN_FAILURE_DELAY);
                    let _ = self.send("530 Login incorrect.");
                }
            }
            _ => {
                self.logged_in = true;
                let _ = self.send("230 Anonymous login successful.");
            }
        }
    }

    fn cmd_feat(&mut self) {
        let lines = vec![
            " UTF8".to_string(),
            " MDTM".to_string(),
            " SIZE".to_string(),
            " REST STREAM".to_string(),
            " MLST type*;size*;modify*;perm*;".to_string(),
            " MLSD".to_string(),
            " EPSV".to_string(),
            " PASV".to_string(),
        ];
        self.send_lines("211", "Features:", &lines, "End");
    }

    fn cmd_cwd(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        if native.is_dir() {
            self.cwd = ftp;
            let _ = self.send("250 Directory successfully changed.");
        } else {
            let _ = self.send("550 Failed to change directory.");
        }
    }

    fn cmd_type(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let up = arg.to_ascii_uppercase();
        if up == "I" || up.starts_with("L") {
            self.mode = Mode::Binary;
            let _ = self.send("200 Type set to I.");
        } else if up == "A" || up.starts_with("A ") {
            self.mode = Mode::Ascii;
            let _ = self.send("200 Type set to A.");
        } else {
            let _ = self.send("504 Type not supported.");
        }
    }

    fn cmd_pasv(&mut self) {
        if !self.require_login() {
            return;
        }
        self.pasv = None;
        self.active = None;
        let bind_ip = match self.local_ip {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        };
        let listener = match TcpListener::bind(SocketAddr::new(bind_ip, 0)) {
            Ok(l) => l,
            Err(_) => {
                let _ = self.send("425 Cannot open passive listener.");
                return;
            }
        };
        let port = match listener.local_addr() {
            Ok(a) => a.port(),
            Err(_) => {
                let _ = self.send("425 Cannot open passive listener.");
                return;
            }
        };
        let ip = self.cfg.pasv_addr.unwrap_or(self.local_ip);
        match ip {
            IpAddr::V4(v4) => {
                let o = v4.octets();
                let _ = self.send(&format!(
                    "227 Entering Passive Mode ({},{},{},{},{},{}).",
                    o[0],
                    o[1],
                    o[2],
                    o[3],
                    port / 256,
                    port % 256
                ));
                self.pasv = Some(listener);
            }
            IpAddr::V6(_) => {
                let _ = self.send("522 Use EPSV for IPv6.");
            }
        }
    }

    fn cmd_epsv(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        self.pasv = None;
        self.active = None;
        if arg.eq_ignore_ascii_case("ALL") {
            let _ = self.send("200 EPSV ALL ok.");
            return;
        }
        let bind_ip = match self.local_ip {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        };
        let listener = match TcpListener::bind(SocketAddr::new(bind_ip, 0)) {
            Ok(l) => l,
            Err(_) => {
                let _ = self.send("425 Cannot open passive listener.");
                return;
            }
        };
        let port = match listener.local_addr() {
            Ok(a) => a.port(),
            Err(_) => {
                let _ = self.send("425 Cannot open passive listener.");
                return;
            }
        };
        self.pasv = Some(listener);
        let _ = self.send(&format!(
            "229 Entering Extended Passive Mode (|||{}|).",
            port
        ));
    }

    fn cmd_port(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        match parse_port(arg) {
            Some(addr) if same_ip(addr.ip(), self.peer.ip()) => {
                self.pasv = None;
                self.active = Some(addr);
                let _ = self.send("200 PORT command successful.");
            }
            _ => {
                let _ = self.send("501 Illegal PORT command.");
            }
        }
    }

    fn cmd_eprt(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        match parse_eprt(arg) {
            Some(addr) if same_ip(addr.ip(), self.peer.ip()) => {
                self.pasv = None;
                self.active = Some(addr);
                let _ = self.send("200 EPRT command successful.");
            }
            _ => {
                let _ = self.send("501 Illegal EPRT command.");
            }
        }
    }

    fn collect_entries(&mut self, ftp: &str, native: &PathBuf) -> Option<Vec<Entry>> {
        let meta = match fs::metadata(native) {
            Ok(m) => m,
            Err(_) => {
                let _ = self.send("550 Path not found.");
                return None;
            }
        };
        if meta.is_dir() {
            match listing::read_dir(native) {
                Ok(v) => Some(v),
                Err(_) => {
                    let _ = self.send("550 Cannot read directory.");
                    None
                }
            }
        } else {
            let name = native
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| ftp.to_string());
            match listing::entry_from(native, name) {
                Ok(e) => Some(vec![e]),
                Err(_) => {
                    let _ = self.send("550 Path not found.");
                    None
                }
            }
        }
    }

    fn cmd_list(&mut self, arg: &str, kind: ListKind) {
        if !self.require_login() {
            return;
        }
        let target = strip_list_options(arg);
        let Some((ftp, native)) = self.resolve_arg(target) else {
            return;
        };
        let Some(entries) = self.collect_entries(&ftp, &native) else {
            return;
        };
        let now = timeutil::now_unix();
        let mut payload = String::new();
        match kind {
            ListKind::List => {
                for e in &entries {
                    payload.push_str(&listing::list_line(e, now, self.cfg.read_only));
                    payload.push_str("\r\n");
                }
            }
            ListKind::Nlst => {
                for e in &entries {
                    payload.push_str(&listing::clean(&e.name));
                    payload.push_str("\r\n");
                }
            }
            ListKind::Mlsd => {
                for e in &entries {
                    payload.push_str(&listing::mlsd_line(e, self.cfg.read_only));
                    payload.push_str("\r\n");
                }
            }
        }
        let desc = match kind {
            ListKind::List => "directory listing",
            ListKind::Nlst => "name list",
            ListKind::Mlsd => "MLSD listing",
        };
        let Some(mut data) = self.start_data(desc) else {
            return;
        };
        let res = data.write_all(payload.as_bytes());
        drop(data);
        self.finish_data(res);
    }

    fn cmd_mlst(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        let meta = match fs::metadata(&native) {
            Ok(m) => m,
            Err(_) => {
                let _ = self.send("550 Path not found.");
                return;
            }
        };
        let name = native
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ftp.clone());
        let entry = match listing::entry_from(&native, name) {
            Ok(e) => e,
            Err(_) => {
                let _ = self.send("550 Path not found.");
                return;
            }
        };
        let _ = meta;
        let line = format!(" {} {}", listing::facts(&entry, self.cfg.read_only), ftp);
        let lines = vec![line];
        self.send_lines("250", "Listing:", &lines, "End");
    }

    fn cmd_retr(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        let meta = match fs::metadata(&native) {
            Ok(m) if m.is_file() => m,
            _ => {
                let _ = self.send("550 File not found.");
                return;
            }
        };
        let mut file = match File::open(&native) {
            Ok(f) => f,
            Err(_) => {
                let _ = self.send("550 Cannot open file.");
                return;
            }
        };
        let offset = std::mem::take(&mut self.rest);
        if offset > 0 && file.seek(SeekFrom::Start(offset)).is_err() {
            let _ = self.send("550 Cannot seek file.");
            return;
        }
        let ascii = self.mode == Mode::Ascii;
        println!("[{}] RETR {} ({} bytes)", self.peer, ftp, meta.len());
        let Some(mut data) = self.start_data("file") else {
            return;
        };
        let res = if ascii {
            copy_ascii_out(&mut file, &mut data)
        } else {
            io::copy(&mut file, &mut data).map(|_| ())
        };
        drop(data);
        self.finish_data(res);
    }

    fn cmd_stor(&mut self, arg: &str, append: bool) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        let offset = std::mem::take(&mut self.rest);
        let mut opts = OpenOptions::new();
        if append {
            opts.write(true).append(true).create(true);
        } else if offset > 0 {
            opts.write(true).create(true);
        } else {
            opts.write(true).create(true).truncate(true);
        }
        let mut file = match opts.open(&native) {
            Ok(f) => f,
            Err(_) => {
                let _ = self.send("550 Cannot create file.");
                return;
            }
        };
        if !append && offset > 0 && file.seek(SeekFrom::Start(offset)).is_err() {
            let _ = self.send("550 Cannot seek file.");
            return;
        }
        let ascii = self.mode == Mode::Ascii;
        println!("[{}] {} {}", self.peer, if append { "APPE" } else { "STOR" }, ftp);
        let Some(mut data) = self.start_data("file") else {
            return;
        };
        let res = if ascii {
            copy_ascii_in(&mut data, &mut file)
        } else {
            io::copy(&mut data, &mut file).map(|_| ())
        };
        let flushed = file.flush();
        drop(data);
        self.finish_data(res.and(flushed));
    }

    fn cmd_dele(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        match fs::metadata(&native) {
            Ok(m) if m.is_dir() => {
                let _ = self.send("550 Is a directory. Use RMD.");
                return;
            }
            Ok(_) => {}
            Err(_) => {
                let _ = self.send("550 File not found.");
                return;
            }
        }
        if fs::remove_file(&native).is_ok() {
            println!("[{}] DELETED {}", self.peer, ftp);
            let _ = self.send("250 File deleted.");
        } else {
            let _ = self.send("550 Cannot delete file.");
        }
    }

    fn cmd_mkd(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        match fs::create_dir(&native) {
            Ok(()) => {
                println!("[{}] MKD {}", self.peer, ftp);
                let _ = self.send(&format!("257 \"{}\" created.", ftp));
            }
            Err(_) => {
                let _ = self.send("550 Cannot create directory.");
            }
        }
    }

    fn cmd_rmd(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        if native == self.cfg.root || ftp == "/" {
            let _ = self.send("550 Cannot remove the shared root.");
            return;
        }
        match fs::remove_dir(&native) {
            Ok(()) => {
                println!("[{}] RMD {}", self.peer, ftp);
                let _ = self.send("250 Directory removed.");
            }
            Err(_) => {
                let _ = self.send("550 Cannot remove directory. It may not be empty.");
            }
        }
    }

    fn cmd_rnfr(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some((ftp, native)) = self.resolve_arg(arg) else {
            return;
        };
        if native.exists() {
            self.rnfr = Some(ftp);
            let _ = self.send("350 Ready for RNTO.");
        } else {
            let _ = self.send("550 File not found.");
        }
    }

    fn cmd_rnto(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        if self.cfg.read_only {
            let _ = self.send("550 Read-only server.");
            return;
        }
        let Some(from) = self.rnfr.clone() else {
            let _ = self.send("503 RNFR required first.");
            return;
        };
        let Some((to, native_to)) = self.resolve_arg(arg) else {
            self.rnfr = None;
            return;
        };
        self.rnfr = None;
        let native_from = pathutil::to_native(&self.cfg.root, &from);
        if native_to.exists() {
            let _ = self.send("550 Target already exists.");
            return;
        }
        match fs::rename(&native_from, &native_to) {
            Ok(()) => {
                println!("[{}] RENAME {} -> {}", self.peer, from, to);
                let _ = self.send("250 Rename successful.");
            }
            Err(_) => {
                let _ = self.send("550 Rename failed.");
            }
        }
    }

    fn cmd_size(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let Some((_, native)) = self.resolve_arg(arg) else {
            return;
        };
        match fs::metadata(&native) {
            Ok(m) if m.is_file() => {
                let _ = self.send(&format!("213 {}", m.len()));
            }
            _ => {
                let _ = self.send("550 File not found.");
            }
        }
    }

    fn cmd_mdtm(&mut self, arg: &str) {
        if !self.require_login() {
            return;
        }
        let Some((_, native)) = self.resolve_arg(arg) else {
            return;
        };
        let meta = match fs::metadata(&native) {
            Ok(m) if m.is_file() => m,
            _ => {
                let _ = self.send("550 File not found.");
                return;
            }
        };
        let secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let _ = self.send(&format!("213 {}", timeutil::stamp(secs)));
    }

    fn cmd_stat(&mut self, arg: &str) {
        if arg.is_empty() {
            let user = self.user.clone().unwrap_or_else(|| "(not logged in)".into());
            let lines = vec![
                format!(" Connected from {}", self.peer),
                format!(" User: {}", user),
                format!(" Type: {}", if self.mode == Mode::Ascii { "ASCII" } else { "Binary" }),
                format!(" Current directory: {}", self.cwd),
            ];
            self.send_lines("211", "FTP server status:", &lines, "End");
            return;
        }
        if !self.require_login() {
            return;
        }
        let target = strip_list_options(arg);
        let Some((ftp, native)) = self.resolve_arg(target) else {
            return;
        };
        let Some(entries) = self.collect_entries(&ftp, &native) else {
            return;
        };
        let now = timeutil::now_unix();
        let lines: Vec<String> = entries
            .iter()
            .map(|e| listing::list_line(e, now, self.cfg.read_only))
            .collect();
        self.send_lines("213", "Status:", &lines, "End");
    }
}
