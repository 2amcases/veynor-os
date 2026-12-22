//! Local control socket ($XDG_RUNTIME_DIR/veynor-hand.sock, owner-only).
//! Out: one JSON status line about 15 times a second (state, timings, 2D hand skeletons) for the
//! Veynor Gesture Control panel. In: one allow-listed command per line.
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// Commands the control socket accepts. `sensitivity 0.55` is the Gesture Control slider.
fn accept(line: &str) -> Option<String> {
    if matches!(
        line,
        "cancel-and-pause" | "pause" | "resume" | "toggle" | "calibrate" | "quit" | "desk-left" | "desk-right" | "desk-cancel"
            | "volume-on" | "volume-off" | "media-on" | "media-off" | "relative-on" | "relative-off" | "snap-on" | "snap-off" | "target-snap-on" | "target-snap-off" | "undo-window" | "run-stop" | "run-save" | "camera-off" | "workspace-swipe-on" | "workspace-swipe-off" | "holo-on" | "holo-off" | "hand-left" | "hand-right" | "hand-auto" | "one-hand-on" | "one-hand-off" | "short-reach-on" | "short-reach-off" | "sounds-on" | "sounds-off" | "momentum-on" | "momentum-off" | "zone-on" | "zone-off" | "learn-cancel" | "custom-delete"
    ) {
        return Some(line.to_string());
    }
    // `learn <action>`: record a custom pose for an allow-listed action (not default or nothing).
    if let Some(action) = line.strip_prefix("learn ") {
        if crate::config::BIND_ACTIONS.contains(&action) && !matches!(action, "default" | "nothing") {
            return Some(format!("learn {action}"));
        }
        return None;
    }
    // `bind <gesture> <action>`, both from the allow-lists.
    if let Some(rest) = line.strip_prefix("bind ") {
        let mut parts = rest.split(' ');
        let (key, action) = (parts.next()?, parts.next()?);
        if parts.next().is_none() && crate::config::action_allowed(key, action) {
            return Some(format!("bind {key} {action}"));
        }
        return None;
    }
    // `app-bind <wm-class> <gesture> <action|global>`: one app's override, names from the lists.
    if let Some(rest) = line.strip_prefix("app-bind ") {
        let mut parts = rest.split(' ');
        let (class, key, action) = (parts.next()?, parts.next()?, parts.next()?);
        let class = crate::config::app_class(class).filter(|c| c == class)?;
        let ok = if action == "global" { crate::config::BIND_KEYS.contains(&key) } else { crate::config::action_allowed(key, action) };
        if parts.next().is_none() && ok {
            return Some(format!("app-bind {class} {key} {action}"));
        }
        return None;
    }
    // `app-clear <wm-class>`: remove one app's profile.
    if let Some(class) = line.strip_prefix("app-clear ") {
        return crate::config::app_class(class).filter(|c| c == class).map(|c| format!("app-clear {c}"));
    }
    // Test runs: `run-start <gate>` and `mark <result>`, names from fixed lists.
    if let Some(gate) = line.strip_prefix("run-start ") {
        return crate::metrics::GATES.contains(&gate).then(|| format!("run-start {gate}"));
    }
    if let Some(mark) = line.strip_prefix("mark ") {
        return crate::metrics::MARKS.contains(&mark).then(|| format!("mark {mark}"));
    }
    // `gesture <name> on|off`, only for gestures that may be switched off.
    if let Some(rest) = line.strip_prefix("gesture ") {
        let mut parts = rest.split(' ');
        let (name, state) = (parts.next()?, parts.next()?);
        if parts.next().is_none() && crate::config::SWITCHABLE.contains(&name) && matches!(state, "on" | "off") {
            return Some(format!("gesture {name} {state}"));
        }
        return None;
    }
    let rest = line.strip_prefix("sensitivity ")?.trim();
    if rest.len() > 8 || rest.contains(' ') {
        return None;
    }
    let v: f32 = rest.parse().ok()?;
    if v.is_finite() {
        Some(format!("sensitivity {v:.2}"))
    } else {
        None
    }
}

/// The control socket lives in the session's private runtime folder (XDG_RUNTIME_DIR, else
/// /run/user/<uid>), never in shared /tmp, where another user could plant a socket.
pub fn path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let uid = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0);
        PathBuf::from(format!("/run/user/{uid}"))
    });
    dir.join("veynor-hand.sock")
}

/// The folder must be ours and closed to everyone else (mode 0700 or tighter).
fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let me = std::fs::metadata("/proc/self")?.uid();
    let m = std::fs::metadata(dir)?;
    if m.uid() != me || m.mode() & 0o077 != 0 {
        return Err(std::io::Error::new(ErrorKind::PermissionDenied, format!("{} is not a private folder", dir.display())));
    }
    Ok(())
}

pub struct Status {
    listener: UnixListener,
    clients: Vec<(UnixStream, BufReader<UnixStream>)>,
}

impl Status {
    pub fn bind() -> std::io::Result<Self> {
        let p = path();
        private_dir(p.parent().unwrap_or(std::path::Path::new("/")))?;
        let _ = std::fs::remove_file(&p);
        let listener = UnixListener::bind(&p)?;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Self { listener, clients: vec![] })
    }

    /// Accept new clients and collect their commands (non-blocking).
    pub fn poll(&mut self) -> Vec<String> {
        while let Ok((s, _)) = self.listener.accept() {
            if s.set_nonblocking(true).is_ok() {
                if let Ok(r) = s.try_clone() {
                    self.clients.push((s, BufReader::new(r)));
                }
            }
        }
        let mut cmds = vec![];
        self.clients.retain_mut(|(_, r)| {
            let mut line = String::new();
            loop {
                line.clear();
                match r.read_line(&mut line) {
                    Ok(0) => return false,
                    Ok(_) => {
                        if let Some(c) = accept(line.trim()) {
                            cmds.push(c);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return true,
                    Err(_) => return false,
                }
            }
        });
        cmds
    }

    pub fn broadcast(&mut self, line: &str) {
        self.clients.retain_mut(|(w, _)| match w.write_all(line.as_bytes()).and_then(|_| w.write_all(b"\n")) {
            Ok(()) => true,
            Err(e) => e.kind() == ErrorKind::WouldBlock,
        });
    }
}

impl Drop for Status {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(path());
    }
}

#[cfg(test)]
mod tests {
    use super::accept;

    #[test]
    fn accepts_known_commands_only() {
        for c in ["learn play-pause", "custom-delete", "bind search show-desktop", "pause", "desk-left", "volume-on", "media-off", "relative-on", "gesture swipe off", "gesture media on", "bind zoom-in zoom-out", "bind media-next nothing", "app-bind firefox-esr swipe-right next-track", "app-bind thunar search global", "app-clear thunar", "run-start click", "run-stop", "camera-off", "run-save", "mark hit", "undo-window", "target-snap-on"] {
            assert_eq!(accept(c).as_deref(), Some(c), "{c}");
        }
        assert_eq!(accept("sensitivity 0.5").as_deref(), Some("sensitivity 0.50"));
        for c in ["learn nothing", "learn rm", "bind pinch search", "bind search rm", "gesture cursor off", "gesture fist off", "gesture swipe maybe", "gesture swipe off now", "rm -rf", "sensitivity abc", "bind zoom-in search", "app-bind Thunar search nothing", "app-bind a;b search nothing", "app-bind thunar pinch search", "app-bind thunar search ctrl+w", "app-bind thunar search nothing x", "app-clear Thunar", "app-clear a b", "run-start everything", "mark great", "mark hit now"] {
            assert_eq!(accept(c), None, "{c}");
        }
    }
}
