# ProBro for Veynor Linux

This revives the archived Night.inc ProBro dashboard without its old Electron runtime. Run `sh linux/desktop/probro/install.sh` inside the Debian guest as the desktop user. Launch **Veynor → Internet → ProBro Browser**. No sudo, no new browser download, and no default browser change. Uses Chrome Stable, then Chromium, then Firefox ESR. Each engine has its own separate ProBro profile.

Restored: the dark start page, search, quick links and 25-minute focus timer. The installed browser provides tabs, bookmarks, history, downloads and TLS indicators. The preview does not implement the old ad-block or site-block feature, or replace the browser's stock Ctrl+T page. The ProBro page opens from its own launcher. No `probro.cc` or backend dependency. No telemetry is added; searching or clicking a shortcut goes directly to the named provider.

To uninstall, remove `~/.local/share/applications/veynor-probro.desktop` and `~/.local/share/veynor-probro` (or their XDG equivalents). Profile data is separate and is not removed by uninstall.
