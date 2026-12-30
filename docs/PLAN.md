# WinFTP: 100-step implementation plan

**Goal:** build a small FTP server in Rust that serves one folder on the local
PC, so Windows Explorer can open `ftp://<pc-ip>:3721/`, show the files, and copy,
paste, rename and delete them between Explorer and the PC. Test it locally. Then
publish the project on GitHub.

Status: all 100 steps are done. Checked on 2026-12-30 on the local Windows PC
(Rust 1.101, GNU toolchain, Python 3.12, `curl.exe`).

## Phase 1: Project setup (steps 1-10)

- [x] 1. Create a Rust binary project `winftp` with no external crates.
- [x] 2. Set edition 2021 and the MIT license.
- [x] 3. Set the release profile: size optimization, LTO, strip, abort on panic, one codegen unit.
- [x] 4. Add `.cargo/config.toml` with `+crt-static` for a standalone exe.
- [x] 5. Add `.gitignore` for `target/`.
- [x] 6. Add a `Config` struct and CLI argument parser.
- [x] 7. Add `--help` text and `--version`.
- [x] 8. Validate options: `--user` and `--pass` together, non-empty values, port 1-65535, timeout.
- [x] 9. Canonicalize `--root` at startup and refuse a missing path or a file.
- [x] 10. Print a startup banner with shared folder, port, login mode and Explorer URLs.

## Phase 2: Network core (steps 11-20)

- [x] 11. Bind a TCP listener on `--bind` and `--port` (default `0.0.0.0:3721`).
- [x] 12. Accept loop with one thread per control connection.
- [x] 13. Set control read/write timeouts and `TCP_NODELAY`.
- [x] 14. Send the `220` greeting on connect.
- [x] 15. Read command lines with a 4096-byte length limit.
- [x] 16. Split each line into an uppercase command and a trimmed argument.
- [x] 17. Log each command to stdout; mask the `PASS` argument.
- [x] 18. Close the session cleanly on EOF, timeout or write error.
- [x] 19. Add single-line and multi-line reply helpers.
- [x] 20. End every reply line with CRLF.

## Phase 3: Login and session (steps 21-30)

- [x] 21. `USER` in anonymous mode: accept any name, ask for a password.
- [x] 22. `USER`/`PASS` in protected mode: check the name and password from `--user`/`--pass`.
- [x] 23. Reply `530` on wrong user name or password and reset the login state.
- [x] 24. Reply `530` for file commands before login.
- [x] 25. Never echo or log the password.
- [x] 26. `PWD`/`XPWD` with the quoted current path.
- [x] 27. `CWD`/`XCWD`/`CDUP`/`XCUP` with a directory check; reply `550` on failure.
- [x] 28. Reset cwd, login state and rename state when a new `USER` arrives.
- [x] 29. `QUIT` replies `221` and closes the session.
- [x] 30. Add `NOOP`, `SYST`, `HELP`, `CLNT` and an `AUTH` refusal.

## Phase 4: Path safety (steps 31-40)

- [x] 31. Parse relative and absolute FTP paths.
- [x] 32. Collapse `.` and clamp `..` at the shared root.
- [x] 33. Strip one pair of surrounding double quotes.
- [x] 34. Reject backslash, colon, NUL and control characters in names.
- [x] 35. Map an FTP path to a native path under the root.
- [x] 36. Check that the target, or its nearest existing parent, stays inside the root.
- [x] 37. Block symlinks and junctions that point outside the shared folder.
- [x] 38. Block `RMD` on the shared root.
- [x] 39. Unit tests for path resolution and unsafe names (`cargo test`).
- [x] 40. Test traversal attempts (`..`, backslash, drive letter) from the Python client.

## Phase 5: Directory listing (steps 41-50)

- [x] 41. Read directory entries with file metadata.
- [x] 42. Sort names case-insensitively.
- [x] 43. Format Unix `LIST` lines that Windows Explorer can parse.
- [x] 44. Add permission strings for folders, files and read-only mode.
- [x] 45. Format listing dates: `Mon DD HH:MM` for recent, `Mon DD  YYYY` for older files.
- [x] 46. Replace CR and LF in listed names so one name cannot add a fake line.
- [x] 47. Add `NLST` name-only listing.
- [x] 48. Add `MLSD` facts: type, size, modify time and permissions.
- [x] 49. Add `MLST` facts for one path.
- [x] 50. Make `LIST` ignore leading options such as `-la` and list a single file path.

## Phase 6: Data channel (steps 51-60)

- [x] 51. Add `PASV`: bind a passive listener on an ephemeral port.
- [x] 52. Send the control connection's local IP in the `227` reply.
- [x] 53. Add `--pasv-addr` to override the announced IP for NAT.
- [x] 54. Add `EPSV` and `EPSV ALL`.
- [x] 55. Add `PORT` active mode with a check that the target IP equals the client IP.
- [x] 56. Add `EPRT` active mode with the same IP check.
- [x] 57. Send `150` before opening the data connection.
- [x] 58. Reply `226` on success, `425` when no data connection opens, `426` on a failed transfer.
- [x] 59. Copy binary data with `std::io::copy`.
- [x] 60. Apply read/write timeouts to every data connection.

## Phase 7: File operations (steps 61-70)

- [x] 61. Add `TYPE I`, `TYPE L 8` and `TYPE A`.
- [x] 62. ASCII download converts LF to CRLF without doubling an existing CRLF.
- [x] 63. ASCII upload converts CRLF to LF and keeps other bytes.
- [x] 64. Add `REST` offset for downloads.
- [x] 65. Add `REST` offset for uploads without truncating the file.
- [x] 66. Add `APPE` append upload.
- [x] 67. Add `SIZE` for files.
- [x] 68. Add `MDTM` in UTC with a 14-digit stamp.
- [x] 69. Add `DELE` for files only; reject folders with a hint to use `RMD`.
- [x] 70. Add `MKD`, `RMD`, `RNFR` and `RNTO`.

## Phase 8: Windows Explorer fit (steps 71-80)

- [x] 71. `FEAT` advertises UTF8, MDTM, SIZE, REST STREAM, MLST, MLSD, EPSV and PASV.
- [x] 72. `OPTS UTF8 ON` replies `200`.
- [x] 73. Add `MODE S`, `STRU F`, `ALLO` and `ABOR` replies.
- [x] 74. Reject unsupported `TYPE`, `MODE` and `STRU` values with `504`.
- [x] 75. Add `STAT` with session info, and `STAT <path>` with a listing.
- [x] 76. Reply `502` for unknown commands.
- [x] 77. Reply `502` for `SITE` commands.
- [x] 78. Test with `curl.exe`: list, download, upload and `DELE` on port 3721.
- [x] 79. Check the server log shows a passive `LIST` sequence and file transfers.
- [x] 80. Document the Explorer steps, firewall rule and Internet Options settings in the README.

## Phase 9: Protection, modes and concurrency tests (steps 81-90)

- [x] 81. Add `--read-only`: block `STOR`, `APPE`, `DELE`, `MKD`, `RMD` and `RNFR`.
- [x] 82. Show read-only permissions in `LIST` and `MLSD`.
- [x] 83. Add `--timeout` with a default of 300 seconds.
- [x] 84. Guard command line length.
- [x] 85. Confirm the password never appears in the server log.
- [x] 86. Smoke test with four concurrent clients doing upload and download.
- [x] 87. Smoke test a 2 MB round trip with SHA-256 comparison.
- [x] 88. Smoke test the read-only server: read works, writes are blocked.
- [x] 89. Smoke test the password server: wrong user, wrong password, right login.
- [x] 90. Make `tools/smoke_test.py` start servers, clean up temp folders and set its exit code.

## Phase 10: Release and publish (steps 91-100)

- [x] 91. Build the release exe. On this PC the MSVC linker was not in PATH, so built with `cargo +stable-x86_64-pc-windows-gnu build --release`.
- [x] 92. Check the exe: standalone, about 356 KB (365,056 bytes).
- [x] 93. Run `cargo test`: 5 unit tests pass.
- [x] 94. Run `python tools/smoke_test.py`: 55 checks pass.
- [x] 95. Write `README.md` with quick start, options, Explorer help and security notes.
- [x] 96. Write this plan, `docs/PLAN.md`.
- [x] 97. Write the next 100 improvements, `docs/IMPROVEMENTS.md`.
- [x] 98. Add the MIT `LICENSE`.
- [x] 99. Create the public GitHub repository `alimul-avro/WinRust-FTP`.
- [x] 100. Push `main` and verify the remote files.

## Daily use

```text
cd D:\Projects\Winrust_Ftp
target\release\winftp.exe --root D:\Share --port 3721
```

Then open `ftp://<this-pc-ip>:3721/` in Windows Explorer.
