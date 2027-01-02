<h1 align="center">📁 WinRust-FTP (WinFTP)</h1>

<p align="center">
  <strong>Zero-dependency native Rust FTP server built for Windows Explorer</strong><br />
  Share any folder over <code>ftp://&lt;ip&gt;:3721/</code> — copy, paste, rename &amp; manage files like a native drive
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Language-Rust-f97316?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Dependencies-Zero%20Crates-10b981?style=for-the-badge" alt="Zero Dependencies" />
  <img src="https://img.shields.io/badge/Platform-Windows%20Explorer-0078D4?style=for-the-badge&amp;logo=windows11&amp;logoColor=white" alt="Windows" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1e293b?style=for-the-badge" alt="MIT License" /></a>
</p>

---

**Turn any folder on your PC into an FTP address that Windows Explorer can open.**

WinFTP is a small FTP server written in Rust with no external crates. Start it
on a folder, type `ftp://192.168.10.150:3721/` in Windows Explorer, and the
folder shows up like a normal drive. You can copy files to your PC, paste files
from your PC, rename, make folders and delete.

It is a sibling project of [WinRust](https://github.com/alimul-avro/WinRust):
same idea (native, tiny, Rust), different job.

<!-- tour:start (made from the release notes and the tour on alimul-avro.github.io, so edit it there) -->
## Guided tour

Turn any folder into an address Windows Explorer can open. **[Take the interactive tour](https://alimul-avro.github.io/projects/winrust-ftp/)**

**Share a folder.** One command. Nothing else to install.

```text
winftp.exe --root D:\Share --port 3721
```

**It tells you the address.** Type the address in Explorer on the other PC.

```text
WinFTP 0.1.0 - FTP server for Windows Explorer
  Root   : D:\Share
  Listen : 0.0.0.0:3721
  Login  : anonymous (any user name and password)
  Open in Windows Explorer:
    ftp://192.168.10.150:3721/
    ftp://127.0.0.1:3721/
```

**Add a password.** Use a name and password whenever other people share your network.

```text
winftp.exe --root D:\Share --port 3721 --user alice --pass secret
```

**Or share to read only.** People can copy files from you but cannot change or delete them.

```text
winftp.exe --root D:\Share --read-only
```
<!-- tour:end -->

## Quick start

1. Get `winftp.exe` (build it below, or download it from Releases).
2. Share a folder and start the server:

```text
winftp.exe --root D:\Share --port 3721
```

3. The banner shows the address to use:

```text
WinFTP 0.1.0 - FTP server for Windows Explorer
  Root   : D:\Share
  Listen : 0.0.0.0:3721
  Login  : anonymous (any user name and password)
  Open in Windows Explorer:
    ftp://192.168.10.150:3721/
    ftp://127.0.0.1:3721/
```

4. Open Windows Explorer, click the address bar, type the address and press Enter.
5. Copy, paste, rename or delete files like in a normal folder. The changes go
   straight to `D:\Share` (or from it).

To use a password instead of anonymous access:

```text
winftp.exe --root D:\Share --port 3721 --user alice --pass secret
```

Type `ftp://192.168.10.150:3721/` in Explorer and enter the user name and
password in the login box.

## Build

```text
cargo build --release
```

The exe is at `target\release\winftp.exe` and uses the static C runtime, so it
needs no extra DLLs. The project has no dependencies.

On this PC the MSVC linker was not in PATH, so the release exe was built with
the installed GNU toolchain:

```text
cargo +stable-x86_64-pc-windows-gnu build --release
```

Either toolchain works. `.cargo/config.toml` sets `+crt-static` for both.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `--root <DIR>` | current folder | Folder to share |
| `--bind <IP>` | `0.0.0.0` | Address to listen on |
| `--port <PORT>` | `3721` | Port to listen on |
| `--user <NAME>` | none | Require this user name |
| `--pass <PASS>` | none | Require this password (with `--user`) |
| `--pasv-addr <IP>` | control-connection IP | Address to announce in passive mode (for NAT) |
| `--read-only` | off | Block upload, delete, rename, mkdir and rmdir |
| `--timeout <SECS>` | `300` | Idle and data connection timeout |
| `-h`, `--help` | | Show help |
| `-V`, `--version` | | Show version |

## What works

- Browse, make folders, rename, delete files and folders from Windows Explorer.
- Copy from the shared folder to your PC (download, `RETR`).
- Copy from your PC to the shared folder (upload, `STOR`), overwrite, and
  append (`APPE`).
- Resume a transfer at an offset (`REST`).
- Binary and ASCII mode (`TYPE I` / `TYPE A`). ASCII mode uses LF on disk and
  CRLF on the network.
- Passive mode (`PASV`, `EPSV`) and active mode (`PORT`, `EPRT`).
- Machine listings (`MLSD`, `MLST`) and Unix listings (`LIST`, `NLST`) that
  Windows Explorer can read, including names with spaces.
- `SIZE`, `MDTM`, `FEAT`, `OPTS UTF8 ON`, `SYST`, `STAT`, `NOOP`, `ABOR`.
- Several clients at the same time (one thread per connection).
- The shared folder is a hard boundary. `..`, backslashes, drive letters,
  colons and symlinks that point outside the folder are blocked or clamped.
- Read-only mode and one user/password pair.

Not included: TLS (FTPS), multiple users, quotas, or a Windows service wrapper.
See [docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) for those plans.

## Open the FTP folder in Windows Explorer

Windows Explorer has a built-in FTP client. If the address does not open:

1. Open **Internet Options** (search it in Start), go to the **Advanced** tab.
2. Tick **Enable FTP folder view (outside of Internet Explorer)**.
3. Under **Browsing**, tick **Use Passive FTP (for firewall and DSL modem
   compatibility)**. WinFTP supports both modes, but passive is the safer default.
4. Allow `winftp.exe` through Windows Defender Firewall on Private networks when
   Windows asks, or add a rule for TCP port 3721.
5. Use the full address with the port: `ftp://192.168.10.150:3721/`.
   The port cannot be left out when it is not 21.
6. FTP folder view is for files and folders. Preview thumbnails and the details
   pane may stay empty, because Explorer treats the folder as an internet folder.

The PC in the address must run WinFTP. On the same PC use `127.0.0.1`. From
another device on your LAN use the IPv4 address shown in the banner (check with
`ipconfig` if the banner shows a VPN address).

## Security notes

- By default anyone who can reach the port can read and write the shared folder
  without a password. That is convenient for a short test on a home/office LAN,
  but not for the internet.
- To require a login, start with `--user` and `--pass`.
- To give read access only, add `--read-only`.
- Do not share a folder with private files unless you use a password.
- Do not forward the port on your router. WinFTP sends passwords in clear text
  because FTP has no encryption. FTPS is on the improvement list.
- The server only serves files below `--root`.

## Test it locally

```text
cargo test
python tools/smoke_test.py
```

`tools/smoke_test.py` starts the built exe against temporary folders and runs
55 checks: login, listing, upload, download, resume, append, ASCII mode, rename,
active mode, path-traversal protection, a 2 MB round trip, four concurrent
clients, read-only mode and password mode. It uses only the Python standard
library. Pass the exe path if it is not at `target\release\winftp.exe`.

On 2026-12-30 on this PC, all 5 unit tests and all 55 smoke checks passed. A
manual run on port 3721 with `curl.exe` also passed list, download, upload and
delete. The Explorer window itself was not viewed by the automation.

Checked again on 2026-12-30 after the first publish: 5/5 unit tests and 55/55
smoke checks passed.

## Plans

- [docs/PLAN.md](docs/PLAN.md): the 100-step implementation plan used to build
  and test this version, with every step marked done.
- [docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md): the next 100 improvements plan.

## License

MIT. See [LICENSE](LICENSE).
