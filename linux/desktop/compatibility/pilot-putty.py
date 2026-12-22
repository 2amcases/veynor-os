#!/usr/bin/env python3
"""Run the upstream x64 Windows PuTTY client against a local guest-only fixture."""

import hashlib
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time


VERSION = "0.85"
RELEASE = f"https://the.earth.li/~sgtatham/putty/{VERSION}/w64"
KEY = "https://www.chiark.greenend.org.uk/~sgtatham/putty/keys/release-2026.asc"
FINGERPRINT = "1A07DAC0F220CF12248EA7195C67D0F88BC3E5B5"
SHA256 = "d01fdb5aae8f112526040a39b0bfb9e27d813003178645e65f8d1cfdb2a26c87"
WINE = "/usr/lib/wine/wine64"


def verified_client(work):
    exe = work / "putty.exe"
    for url, name in [(KEY, "release.asc"), (f"{RELEASE}/putty.exe.gpg", "putty.sig"),
                      (f"{RELEASE}/putty.exe", exe.name)]:
        subprocess.run(["curl", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
                        "--connect-timeout", "15", "--max-time", "120", "-o", work / name, url],
                       check=True)
    subprocess.run(["gpg", "--homedir", work, "--batch", "--dearmor", "-o", work / "release.gpg",
                    work / "release.asc"], check=True)
    verification = subprocess.check_output(
        ["gpgv", "--homedir", work, "--keyring", work / "release.gpg", "--status-fd", "1",
         work / "putty.sig", exe], text=True)
    signers = [line.split()[2] for line in verification.splitlines()
               if line.startswith("[GNUPG:] VALIDSIG ")]
    if signers != [FINGERPRINT] or hashlib.sha256(exe.read_bytes()).hexdigest() != SHA256:
        raise RuntimeError("PuTTY release signer or binary digest differs from the pinned release.")
    return exe


def exercise(exe, prefix):
    # A prefix isolates registry settings and the Windows drive, not OS permissions.
    env = dict(os.environ, WINEPREFIX=str(prefix), WINEARCH="win64",
               WINEDLLOVERRIDES="winemenubuilder.exe=d")
    token = secrets.token_hex(12)
    marker = f"Veynor PuTTY {token}".encode("ascii")
    log_name = f"veynor-loopback-{token}.log"
    log = prefix / "drive_c" / log_name
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as server:
        server.bind(("127.0.0.1", 0))
        server.listen(1)
        server.settimeout(150)
        args = [WINE, exe, "-raw", "-P", str(server.getsockname()[1]), "-sessionlog",
                "C:\\" + log_name, "127.0.0.1"]
        client = subprocess.Popen(args, env=env)
        try:
            channel, _ = server.accept()
            with channel:
                # Set this session's title and print the same unique text to its terminal.
                channel.sendall(b"\x1b]2;" + marker + b"\x07" + marker + b"\r\n")
                window = subprocess.check_output(
                    ["timeout", "20", "xdotool", "search", "--sync", "--onlyvisible",
                     "--name", marker.decode("ascii")], text=True).splitlines()[0]
                title = subprocess.check_output(["xdotool", "getwindowname", window],
                                                text=True).strip()
            # PuTTY flushes its session log when the peer closes the connection.
            for _ in range(100):
                if log.is_file() and marker in log.read_bytes():
                    return title
                time.sleep(0.1)
            raise RuntimeError("PuTTY did not record the loopback message.")
        finally:
            if client.poll() is None:
                client.terminate()
                try:
                    client.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    client.kill()
                    client.wait()
            log.unlink(missing_ok=True)


def main():
    if sys.platform != "linux" or os.getuid() == 0 or not os.environ.get("DISPLAY"):
        sys.exit("Run as the signed-in desktop user in the Debian guest.")
    release = Path("/etc/os-release").read_text().splitlines()
    if ("ID=debian" not in release or 'VERSION_ID="13"' not in release
            or subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip() != "amd64"):
        sys.exit("This pilot targets Debian 13 amd64.")
    if not os.access(WINE, os.X_OK) or not all(shutil.which(tool) for tool in
                                              ["curl", "gpg", "gpgv", "timeout", "xdotool"]):
        sys.exit("Install the optional guest prerequisites in COMPATIBILITY.md first.")
    data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share")
    prefix = data / "veynor" / "wine-pilots" / "putty-x64"
    prefix.mkdir(parents=True, mode=0o700, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="veynor-putty-") as work:
        exe = verified_client(Path(work))
        title = exercise(exe, prefix)
    wine_version = subprocess.check_output([WINE, "--version"], text=True).strip()
    print(f"PASS: PuTTY {VERSION} x64, {wine_version}, visible window {title!r}. "
          f"The Windows client received and logged a fresh loopback message. Prefix: {prefix}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"Pilot incomplete: {error}")
