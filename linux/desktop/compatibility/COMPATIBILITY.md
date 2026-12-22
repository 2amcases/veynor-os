# Veynor desktop app compatibility

The route column describes how the app can run. The last column records the Debian 13 amd64 UTM guest checks from December 11 and 13, 2026. A menu entry alone establishes only that the launcher was installed.

| App or file | Route | Guest acceptance check |
| --- | --- | --- |
| Google Chrome Stable | Native Linux | Chrome 159.0.8154.58 launched from the Veynor Internet menu and rendered Example Domain over HTTPS on two distinct guest boots. Chrome reported active namespace and seccomp sandboxing. |
| Software and GNOME Calculator | Native Linux | Software installed Debian GNOME Calculator 1:48.1-2+b1 and opened its native window. It returned 42 for 6 × 7. Software removed it and the guest acceptance check confirmed that the binary was gone. |
| Claude Desktop Linux beta | Native Linux | Installed version 19.9903.1 from Anthropic's signed APT repository. The Veynor menu opened the Claude for Linux welcome screen while signed out. [Claude downloads](https://claude.com/download) |
| Claude, ChatGPT, Grok and Gemini websites | Web | ChatGPT, Claude and Gemini rendered their signed-out screens in separate Chrome windows. Grok opened with missing styling on December 11. On December 13, its installed Web launcher loaded the styled signed-out page in its own Chrome window. |
| PuTTY 0.85 Windows x64 | Windows compatibility tested | The signed Windows executable ran under Wine 10.0 (Debian 10.0~repack-6) in the dedicated guest prefix. Its visible terminal received and logged a unique loopback TCP message. |
| The Looker, Steam app 1985690 | Untested | Valve lists Windows and macOS builds. The Windows build is a candidate for a per-title Proton test. A signed-in Steam test account and a game launch are still required to record a Veynor result. [Steam store](https://store.steampowered.com/app/1985690/The_Looker/) |
| Xcode and macOS application bundles or disk images | Needs another OS | Run Xcode on a Mac that meets the requirements for that Xcode version. Open Mac software distributed as `.app` or `.dmg` on macOS. [Xcode system requirements](https://developer.apple.com/xcode/system-requirements/) |
| Document editing normally done in Apple Pages | Native Linux | LibreOffice Writer on Debian is an alternative for document editing. Check import and export fidelity on a copy of the actual document. Use Pages on the Mac for exact layout. [Debian package](https://packages.debian.org/trixie/libreoffice-writer) |

## Windows pilot

Use the VM's signed-in desktop account. Wine is an optional guest experiment with its own package installation. The base desktop setup has no dependency on it. In a terminal in the **Debian guest**, install only the pilot prerequisites and run the check from the checkout root.

```sh
sudo apt-get install --no-install-recommends wine64 curl gpg gpgv xdotool
python3 linux/desktop/compatibility/pilot-putty.py
```

The pilot checks PuTTY's detached signature against the 2026 release-key fingerprint and verifies the SHA-256 digest of the x64 executable. It runs in `$XDG_DATA_HOME/veynor/wine-pilots/putty-x64` (default `~/.local/share/veynor/wine-pilots/putty-x64`). A temporary loopback server sends one unique message. A pass requires a visible PuTTY terminal with that title **and** the same message in the client's session log. The script closes its client and removes the temporary executable and test log. It keeps the dedicated prefix for repeat runs. This exercises terminal rendering and a loopback TCP session. SSH authentication and other Windows apps each require their own tests. [PuTTY release files](https://www.chiark.greenend.org.uk/~sgtatham/putty/latest.html) · [Signing keys](https://www.chiark.greenend.org.uk/~sgtatham/putty/keys.html) · [0.85 checksums](https://the.earth.li/~sgtatham/putty/0.85/sha256sums)

## Steam and Proton

The Looker is a free, single-player candidate with a playable Deck rating. Valve flags controller glyphs on Deck. Veynor has no measured result for this title. Valve's result applies to the Deck's input and graphics hardware. [Valve's title report](https://store.steampowered.com/saleaction/ajaxgetdeckappcompatibilityreport?nAppID=1985690) · [Valve compatibility criteria](https://www.steamdeck.com/en/verified)

For each requested title, record its Steam app ID and build, Windows or native Linux depot, Proton version if used, GPU and driver, and whether the test ran in UTM or on the intended hardware. For The Looker, open the first puzzle, verify movement, input, graphics and audio, then exit and relaunch. Record progress retention and any failure at the step where it occurs. Evaluate frame rate on the intended hardware. [Valve's per-game compatibility settings](https://help.steampowered.com/en/faqs/view/7DD4-C618-182E-0E49)
