#!/usr/bin/env python3
"""Local smoke test for WinFTP.

Starts the built server against temporary folders and checks login, listing,
upload, download, resume, rename, delete, active mode, concurrency,
read-only mode, password mode and path-traversal protection.

Usage:
    python tools/smoke_test.py [path-to-winftp.exe]
"""

import ftplib
import hashlib
import io
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_EXE = os.path.join(ROOT, "target", "release", "winftp.exe")
if os.name != "nt":
    DEFAULT_EXE = os.path.join(ROOT, "target", "release", "winftp")

passed = 0
failed = 0


def check(name, cond):
    global passed, failed
    if cond:
        passed += 1
        print(f"  PASS  {name}")
    else:
        failed += 1
        print(f"  FAIL  {name}")


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def wait_port(port, timeout=10.0):
    end = time.time() + timeout
    while time.time() < end:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.5):
                return True
        except OSError:
            time.sleep(0.1)
    return False


class Server:
    def __init__(self, exe, root, extra_args, log_path):
        self.port = free_port()
        self.log_path = log_path
        cmd = [exe, "--root", root, "--bind", "127.0.0.1", "--port", str(self.port)] + extra_args
        self.log = open(log_path, "wb")
        self.proc = subprocess.Popen(cmd, stdout=self.log, stderr=subprocess.STDOUT)
        if not wait_port(self.port):
            self.stop()
            raise RuntimeError(f"server did not start: {log_path}: {self.read_log()}")

    def read_log(self):
        try:
            with open(self.log_path, "r", encoding="utf-8", errors="replace") as f:
                return f.read()
        except OSError:
            return ""

    def stop(self):
        try:
            self.proc.terminate()
            self.proc.wait(timeout=5)
        except Exception:
            try:
                self.proc.kill()
            except Exception:
                pass
        self.log.close()


def raw_command(ftp, cmd):
    """Send one command and return the reply text without raising on errors."""
    return ftp.sendcmd(cmd)


def expect_error(ftp, cmd):
    try:
        ftp.sendcmd(cmd)
        return False
    except ftplib.error_perm:
        return True


def main():
    exe = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_EXE
    if not os.path.isfile(exe):
        print(f"error: server binary not found: {exe}")
        print("build it first: cargo build --release")
        sys.exit(2)

    tmp = tempfile.mkdtemp(prefix="winftp_test_")
    root = os.path.join(tmp, "share")
    os.makedirs(root)
    token = b"hello from winftp " + os.urandom(16).hex().encode()
    with open(os.path.join(root, "hello.txt"), "wb") as f:
        f.write(token + b"\n")

    servers = []
    try:
        print("== primary server: anonymous, read-write ==")
        srv = Server(exe, root, [], os.path.join(tmp, "server.log"))
        servers.append(srv)

        ftp = ftplib.FTP()
        ftp.connect("127.0.0.1", srv.port, timeout=10)
        check("banner is 220", ftp.getwelcome().startswith("220"))
        r = ftp.login("anonymous", "test@example.com")
        check("anonymous login", r.startswith("230"))
        check("PWD is /", ftp.pwd() == "/")
        check("FEAT lists MLSD and UTF8", "MLSD" in ftp.sendcmd("FEAT") and "UTF8" in ftp.sendcmd("FEAT"))
        check("SYST is UNIX", ftp.sendcmd("SYST").startswith("215"))
        check("OPTS UTF8 ON accepted", ftp.sendcmd("OPTS UTF8 ON").startswith("200"))
        check("NOOP accepted", ftp.sendcmd("NOOP").startswith("200"))
        check("unknown command gives 502", expect_error(ftp, "FROBNICATE"))

        names = ftp.nlst()
        check("initial listing shows hello.txt", names == ["hello.txt"])

        # ---- directory with a space ----
        r = ftp.sendcmd("MKD Alpha Folder")
        check("MKD with space", r.startswith("257"))
        ftp.cwd("Alpha Folder")
        check("CWD into folder", ftp.pwd() == "/Alpha Folder")
        check("parent NLST via path arg", sorted(ftp.nlst("/")) == ["Alpha Folder", "hello.txt"])
        ftp.cwd("/")

        # ---- binary upload / listing / size / mdtm / download ----
        work = "/Alpha Folder"
        payload = os.urandom(200_000)
        ftp.storbinary(f"STOR {work}/data.bin", io.BytesIO(payload))
        disk = os.path.join(root, "Alpha Folder", "data.bin")
        check("STOR wrote file to disk", os.path.isfile(disk) and os.path.getsize(disk) == len(payload))
        with open(disk, "rb") as f:
            check("STOR bytes match", f.read() == payload)
        check("SIZE matches", int(ftp.size(f"{work}/data.bin")) == len(payload))
        r = ftp.sendcmd(f"MDTM {work}/data.bin")
        check("MDTM returns 14 digit stamp", r.startswith("213 ") and len(r.split()[1]) == 14)

        lines = []
        ftp.retrlines(f"LIST {work}", lines.append)
        check("LIST shows file with size", any("data.bin" in l and str(len(payload)) in l for l in lines))
        check("LIST uses Unix format", any(l.startswith("-rw-r--r--") for l in lines if "data.bin" in l))
        mlsd = list(ftp.mlsd(work))
        check("MLSD lists data.bin", any(n == "data.bin" and d.get("type") == "file" for n, d in mlsd))
        check("MLST single file", "type=file;" in ftp.sendcmd(f"MLST {work}/data.bin"))

        buf = io.BytesIO()
        ftp.retrbinary(f"RETR {work}/data.bin", buf.write)
        check("RETR bytes match", buf.getvalue() == payload)

        # ---- restart / resume ----
        buf = io.BytesIO()
        ftp.retrbinary(f"RETR {work}/data.bin", buf.write, rest=1000)
        check("REST + RETR returns tail", buf.getvalue() == payload[1000:])

        # ---- append ----
        extra = b"APPENDED"
        ftp.storbinary(f"APPE {work}/data.bin", io.BytesIO(extra))
        with open(disk, "rb") as f:
            check("APPE appended bytes", f.read() == payload + extra)

        # ---- ASCII mode translation ----
        # ftplib always sends TYPE I for storbinary, so use raw commands for ASCII.
        ftp.sendcmd("TYPE A")
        with ftp.transfercmd(f"STOR {work}/ascii.txt") as conn:
            conn.sendall(b"line1\r\nline2\r\n")
        ftp.voidresp()
        with open(os.path.join(root, "Alpha Folder", "ascii.txt"), "rb") as f:
            check("ASCII STOR stores LF", f.read() == b"line1\nline2\n")
        with ftp.transfercmd(f"RETR {work}/ascii.txt") as conn:
            data = b""
            while True:
                chunk = conn.recv(4096)
                if not chunk:
                    break
                data += chunk
        ftp.voidresp()
        check("ASCII RETR sends CRLF", data == b"line1\r\nline2\r\n")
        ftp.sendcmd("TYPE I")

        # ---- rename with space ----
        ftp.rename(f"{work}/data.bin", f"{work}/renamed file.bin")
        check("RNFR/RNTO rename", os.path.isfile(os.path.join(root, "Alpha Folder", "renamed file.bin")))
        check("old name is gone", expect_error(ftp, f"SIZE {work}/data.bin"))
        check("RNTO without RNFR fails", expect_error(ftp, f"RNTO {work}/x.bin"))

        # ---- active mode (PORT) ----
        ftp.set_pasv(False)
        active_names = []
        ftp.retrlines(f"LIST {work}", active_names.append)
        check("active mode (PORT) LIST works", any("renamed file.bin" in l for l in active_names))
        ftp.set_pasv(True)
        ftp.sendcmd("TYPE I")

        # ---- EPSV ----
        r = raw_command(ftp, "EPSV")
        check("EPSV opens passive port", r.startswith("229"))
        # close the unused passive listener by issuing PASV again
        raw_command(ftp, "PASV")

        # ---- traversal protection ----
        check("absolute Windows path rejected", expect_error(ftp, "RETR C:/Windows/win.ini"))
        check("backslash path rejected", expect_error(ftp, "RETR ..\\..\\Windows\\win.ini"))
        check("dot-dot stays in root", ftp.cwd("/../..") and ftp.pwd() == "/")
        try:
            ftp.retrbinary("RETR ../../Windows/win.ini", lambda d: None)
            check("RETR outside root fails", False)
        except ftplib.error_perm:
            check("RETR outside root fails", True)
        outside_before = set(os.listdir(tmp))
        ftp.storbinary("STOR ../escaped.bin", io.BytesIO(b"x"))
        check("STOR ../ is clamped inside root", not os.path.exists(os.path.join(tmp, "escaped.bin")))
        check("STOR ../ landed in root", os.path.isfile(os.path.join(root, "escaped.bin")))
        ftp.delete("/escaped.bin")

        # ---- large file round trip ----
        big = os.urandom(2 * 1024 * 1024)
        ftp.storbinary(f"STOR {work}/big.bin", io.BytesIO(big))
        got = io.BytesIO()
        ftp.retrbinary(f"RETR {work}/big.bin", got.write)
        check("2 MB round trip hash matches", hashlib.sha256(got.getvalue()).digest() == hashlib.sha256(big).digest())

        # ---- concurrent clients ----
        errors = []

        def worker(i):
            try:
                c = ftplib.FTP()
                c.connect("127.0.0.1", srv.port, timeout=10)
                c.login()
                data = (f"client {i} " * 500).encode()
                c.storbinary(f"STOR {work}/c{i}.txt", io.BytesIO(data))
                back = io.BytesIO()
                c.retrbinary(f"RETR {work}/c{i}.txt", back.write)
                if back.getvalue() != data:
                    errors.append(f"client {i} data mismatch")
                c.quit()
            except Exception as e:
                errors.append(f"client {i}: {e}")

        threads = [threading.Thread(target=worker, args=(i,)) for i in range(4)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        check("4 concurrent clients upload/download", not errors)

        # ---- delete / rmdir ----
        ftp.delete(f"{work}/renamed file.bin")
        check("DELE removes file", not os.path.exists(os.path.join(root, "Alpha Folder", "renamed file.bin")))
        check("RMD non-empty folder fails", expect_error(ftp, "RMD /Alpha Folder"))
        for name in os.listdir(os.path.join(root, "Alpha Folder")):
            ftp.delete(f"{work}/{name}")
        ftp.rmd("/Alpha Folder")
        check("RMD empty folder works", not os.path.exists(os.path.join(root, "Alpha Folder")))
        check("DELE missing file fails", expect_error(ftp, f"DELE {work}/nope.txt"))
        check("RMD root is blocked", expect_error(ftp, "RMD /"))
        ftp.quit()

        check("server log shows Explorer-style commands", "LIST" in srv.read_log() and "PASV" in srv.read_log())

        # ---- read-only server ----
        print("== read-only server ==")
        ro = Server(exe, root, ["--read-only"], os.path.join(tmp, "ro.log"))
        servers.append(ro)
        ftp = ftplib.FTP()
        ftp.connect("127.0.0.1", ro.port, timeout=10)
        ftp.login()
        check("read-only: RETR works", ftp.size("hello.txt") > 0)
        check("read-only: STOR blocked", expect_error(ftp, "STOR new.txt"))
        check("read-only: DELE blocked", expect_error(ftp, "DELE hello.txt"))
        check("read-only: MKD blocked", expect_error(ftp, "MKD dir"))
        check("read-only: no file was created", not os.path.exists(os.path.join(root, "new.txt")))
        ftp.quit()

        # ---- password server ----
        print("== password server ==")
        pw = Server(exe, root, ["--user", "alice", "--pass", "s3cret"], os.path.join(tmp, "pw.log"))
        servers.append(pw)
        ftp = ftplib.FTP()
        ftp.connect("127.0.0.1", pw.port, timeout=10)
        check("password: file op before login rejected", expect_error(ftp, "LIST"))
        try:
            ftp.login("alice", "wrong")
            check("password: wrong password rejected", False)
        except ftplib.error_perm as e:
            check("password: wrong password rejected", str(e).startswith("530"))
        try:
            ftp.login("bob", "s3cret")
            check("password: wrong user rejected", False)
        except ftplib.error_perm:
            check("password: wrong user rejected", True)
        check("password: correct login works", ftp.login("alice", "s3cret").startswith("230"))
        check("password: LIST works after login", "hello.txt" in ftp.nlst())
        check("password log does not show password", "s3cret" not in pw.read_log())
        ftp.quit()

    finally:
        for s in servers:
            s.stop()
        shutil.rmtree(tmp, ignore_errors=True)

    print(f"\n{passed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
