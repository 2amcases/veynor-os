//! Dispatch one supported MPRIS command at a time on the user's audio session.
use crate::gestures::MediaCommand;
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant};

type Result = std::result::Result<&'static str, &'static str>;

#[derive(Default)]
pub struct Media {
    pending: Option<(Arc<AtomicBool>, Receiver<Result>)>,
}

impl Media {
    pub fn request(&mut self, command: MediaCommand) {
        if self.pending.is_some() {
            return;
        }
        let (send, receive) = mpsc::channel();
        let live = Arc::new(AtomicBool::new(true));
        let worker_live = Arc::clone(&live);
        let deadline = Instant::now() + Duration::from_millis(1000);
        if thread::Builder::new()
            .name("vhand-media".into())
            .spawn(move || {
                let _ = send.send(apply(command, &worker_live, deadline));
            })
            .is_ok()
        {
            self.pending = Some((live, receive));
        }
    }

    pub fn cancel(&mut self) {
        if let Some((live, _)) = self.pending.take() {
            live.store(false, Ordering::Release);
        }
    }

    pub fn tick(&mut self) -> Option<Result> {
        let (_, pending) = self.pending.as_ref()?;
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Media control stopped"),
        };
        self.pending = None;
        Some(result)
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn playerctl(args: &[&str]) -> std::result::Result<String, &'static str> {
    let output = Command::new("/usr/bin/timeout")
        .args(["0.3s", "/usr/bin/playerctl"])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| "Media helper unavailable")?;
    if !output.status.success() {
        return Err(if output.status.code() == Some(127) {
            "Media control needs playerctl"
        } else {
            "No controllable media player"
        });
    }
    String::from_utf8(output.stdout).map_err(|_| "Could not read player state")
}

fn apply(command: MediaCommand, live: &AtomicBool, deadline: Instant) -> Result {
    let list = playerctl(&["--list-all"])?;
    let mut playing = None;
    let mut paused = None;
    for player in list
        .lines()
        .map(str::trim)
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 120
                && !name.starts_with('-')
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
        .take(12)
    {
        if !live.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err("Media gesture expired");
        }
        match playerctl(&["--player", player, "status"])
            .as_deref()
            .map(str::trim)
        {
            Ok("Playing") => {
                playing = Some(player);
                break;
            }
            Ok("Paused") if paused.is_none() => paused = Some(player),
            _ => {}
        }
    }
    let target = playing.or(paused).ok_or("No active media player")?;
    let (verb, feedback) = match command {
        MediaCommand::PlayPause => (
            "play-pause",
            if playing.is_some() {
                "Paused"
            } else {
                "Playing"
            },
        ),
        MediaCommand::Next => ("next", "Next track"),
        MediaCommand::Previous => ("previous", "Previous track"),
    };
    if !live.load(Ordering::Acquire) || Instant::now() >= deadline {
        return Err("Media gesture expired");
    }
    playerctl(&["--player", target, verb]).map_err(|_| "Player did not accept this action")?;
    Ok(feedback)
}
