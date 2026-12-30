# WinFTP: next 100 improvements plan

These are ideas for after version 0.1.0, in 10 groups of 10. None are done yet.

## A. Security and access control (1-10)

1. Add FTPS with TLS (`AUTH TLS`, `PBSZ`, `PROT P`) so Explorer and other clients can encrypt passwords and files.
2. Store password hashes instead of plain text in a config file.
3. Add a `winftp.toml` config file so options do not need long command lines.
4. Support several users, each with its own folder, read-only flag and write flag.
5. Add IP allow/deny lists for LAN-only or specific-host access.
6. Add a login attempt limit with a short lockout per IP.
7. Add an idle session limit and a maximum connection count.
8. Add an option to hide dot-files and listed hidden/system files on Windows.
9. Add a "confirm before overwrite" mode for `STOR` that replies `350` first.
10. Add an audit log file with time, IP, user and action for every write and delete.

## B. Windows Explorer experience (11-20)

11. Test directly in Windows Explorer on Windows 10 and 11 and log its exact commands.
12. Add a Command Prompt one-click launcher that starts WinFTP with a folder path.
13. Add a right-click menu on folders: "Share with WinFTP".
14. Add a small tray icon that shows the server state, URL, connected clients and a Stop button.
15. Add a "Copy FTP address" tray action.
16. Package the tray app as a single exe with an embedded icon.
17. Add an option to open the FTP URL in Explorer at startup.
18. Add a firewall rule helper that asks for admin rights once and adds a Private-network rule.
19. Add localized Explorer instructions in Bengali and English.
20. Add friendly names in listings for common errors: "folder is not empty", "file is in use".

## C. Explorer shell and desktop integration (21-30)

21. Add a Windows Explorer address-bar helper that understands `ftp://` inside the WinRust file manager.
22. Add a drive letter mapping option using `DefineDosDevice` or `net use`-free Win32 calls.
23. Add a WinRust mod package that adds an FTP panel to the WinRust file manager.
24. Add a shell context menu entry "Start FTP share here".
25. Add drag-and-drop support from Explorer when the WinRust shell is active.
26. Add a QR code in the tray window so phones can open the FTP URL.
27. Add a status line in WinRust's own explorer that shows the FTP connection.
28. Add an option to start the server on login with the Windows Task Scheduler.
29. Add a Windows service mode (`winftp service`) with start/stop/status.
30. Add a proper installer with uninstall that removes the firewall rule and autostart.

## D. Protocol coverage (31-40)

31. Add `SITE CHMOD` as a no-op reply for clients that send it.
32. Add `SITE UTIME` and `MFMT` to keep file times after upload.
33. Add `MLST` and `MLSD` permission facts that match the read-only flag exactly.
34. Add `MDTM` set support (`MDTM <file> <stamp>`).
35. Add `APPE` and `REST` tests for combined resume-and-append cases.
36. Add IPv6 listening and IPv6 passive mode.
37. Add `LANG` negotiation with a simple UTF-8 reply.
38. Add `HELP <COMMAND>` with a short line for each command.
39. Add `REIN` to reset a session without disconnecting.
40. Add `REST` stream validation and reset after each transfer.

## E. Path and file-system safety (41-50)

41. Resolve Windows short (8.3) names and long names consistently.
42. Block reserved device names (`CON`, `NUL`, `COM1`, `LPT1`) with a clear `550` message.
43. Reject names ending in a space or dot, which Windows strips.
44. Add an option to follow symlinks that stay inside the root.
45. Handle long paths over 260 characters for deep folders.
46. Add per-folder case sensitivity handling on case-sensitive Windows folders.
47. Return a clear error when a file is locked by another program.
48. Add protection against deleting files that are open by the same server.
49. Add clean handling for folders that vanish during a listing.
50. Add tests with Unicode names (Bengali, emoji, CJK) and very long names.

## F. Transfers and reliability (51-60)

51. Add bandwidth limits per session and per server.
52. Add write buffers sized to the socket so 100 MB+ files copy faster.
53. Add `sendfile`/`TransmitFile` on Windows for zero-copy downloads.
54. Add partial-file cleanup on failed uploads (optional temp name then rename).
55. Add sparse-file and disk-full error messages.
56. Add a transfer progress line in the server log every few seconds.
57. Add `ABOR` that really stops a running transfer.
58. Add graceful shutdown: stop accepting, finish active transfers, then exit.
59. Add keep-alive on the control connection and clean timeout messages.
60. Add tests with 1 GB files and many small files.

## G. Performance and robustness (61-70)

61. Replace thread-per-connection with a small thread pool or async I/O if needed.
62. Cache directory listings for a short time for slow network shares.
63. Limit concurrent transfers per connection.
64. Fix slow listing of folders with 50,000+ files.
65. Add a stress test with 100 parallel connections.
66. Add Windows file-change watching to push listing updates to a connected client.
67. Reduce per-connection memory and measure idle memory use.
68. Add startup time and throughput benchmarks to the README.
69. Add fuzz tests for the command parser and path resolver.
70. Add a crash-safe panic hook that logs the error and closes the client cleanly.

## H. Configuration and operations (71-80)

71. Add config hot-reload when `winftp.toml` changes.
72. Print the effective config at startup when `--verbose` is set.
73. Add `--quiet` for no per-command log lines.
74. Add `--log-file` with rotation.
75. Add a Windows Event Log option for errors.
76. Add `--once` to serve one client session and exit, for scripted tests.
77. Add health-check command `winftp --check-config`.
78. Add a share list mode where one server port serves several folders by first path segment.
79. Add an environment variable form of every option, such as `WINFTP_ROOT`.
80. Add a `winftp stop` command that finds the running server and stops it safely.

## I. Diagnostics and testing (81-90)

81. Add a Windows Defender/SmartScreen note and code signing guide like WinRust's.
82. Add a GitHub Actions workflow that builds on Windows and runs `cargo test`.
83. Add the Python smoke test to CI on Windows.
84. Add a raw-socket protocol test for exact reply codes and multiline formats.
85. Add an Explorer-compatibility capture file: save real Explorer command traces and replay them in tests.
86. Add a `--trace` option that dumps raw commands and replies with masks.
87. Add a diagnostic screen in the tray app with the last 20 commands.
88. Add a troubleshooting doc with firewall, passive mode and Internet Options steps.
89. Add unit tests for ASCII translation edge cases (CR alone, CRCRLF, trailing CR).
90. Add a test for concurrent rename and delete on the same file.

## J. Packaging, docs and community (91-100)

91. Publish a GitHub Release with the built `winftp.exe` and a checksum.
92. Add an icon and a Windows manifest for DPI and version info.
93. Add `winget` or Scoop install instructions.
94. Add a small demo script that creates sample files and opens the URL in Explorer.
95. Add a short demo GIF to the README.
96. Add README translations (Bengali, Russian, Chinese) like the WinRust style.
97. Add CONTRIBUTING.md and issue templates.
98. Add a SECURITY.md that explains the plain-text FTP limit clearly.
99. Add a Changelog and version tagging plan (v0.1.0, v0.2.0, ...).
100. Add download and traffic badges, and link WinFTP from the WinRust README as a companion tool.
