//! Volume gestures use the signed-in Linux audio server. Audio commands run off the input loop.
use std::process::Command;
use std::str;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};
use std::thread;

const PERCENT_PER_STEP: i32 = 3;

#[derive(Clone)]
struct Snapshot {
    sink: String,
    channels: Vec<i32>,
    muted: bool,
}

pub struct Level {
    pub percent: u32,
    pub muted: bool,
}

struct Drag {
    live: Arc<AtomicBool>,
    base: Option<Snapshot>,
    latest: i32,
    sent: Option<i32>,
    pending: Option<Receiver<Result<Snapshot, &'static str>>>,
    failed: bool,
}

#[derive(Default)]
pub struct Volume {
    drag: Option<Drag>,
}

impl Volume {
    pub fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub fn move_to(&mut self, steps: i32) {
        let drag = self.drag.get_or_insert_with(|| Drag {
            live: Arc::new(AtomicBool::new(true)),
            base: None,
            latest: 0,
            sent: None,
            pending: None,
            failed: false,
        });
        drag.latest = steps;
    }

    pub fn stop(&mut self) {
        if let Some(drag) = self.drag.take() {
            drag.live.store(false, Ordering::Relaxed);
        }
    }

    pub fn tick(&mut self) -> Option<Result<Level, &'static str>> {
        let drag = self.drag.as_mut()?;
        if drag.failed {
            return None;
        }

        if let Some(pending) = &drag.pending {
            let result = match pending.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("Volume control stopped"),
            };
            drag.pending = None;
            match result {
                Ok(state) => {
                    if drag.base.is_none() {
                        drag.base = Some(state.clone());
                        drag.sent = Some(0);
                    }
                    let count = state.channels.len() as i32;
                    let percent = (state.channels.iter().sum::<i32>() + count / 2) / count;
                    return Some(Ok(Level {
                        percent: percent as u32,
                        muted: state.muted,
                    }));
                }
                Err(reason) => {
                    drag.failed = true;
                    return Some(Err(reason));
                }
            }
        }

        if drag.sent != Some(drag.latest) {
            let (send, receive) = mpsc::channel();
            let live = Arc::clone(&drag.live);
            let base = drag.base.clone();
            let steps = drag.latest;
            if thread::Builder::new()
                .name("vhand-volume".into())
                .spawn(move || {
                    let _ = send.send(apply(base, steps, &live));
                })
                .is_err()
            {
                drag.failed = true;
                return Some(Err("Volume control could not start"));
            }
            drag.sent = Some(steps);
            drag.pending = Some(receive);
        }

        None
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pactl(args: &[&str]) -> Result<String, &'static str> {
    let output = Command::new("/usr/bin/timeout")
        .args(["1s", "/usr/bin/pactl"])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|_| "Linux audio helper unavailable")?;
    if !output.status.success() {
        return Err("Linux audio output unavailable");
    }
    String::from_utf8(output.stdout).map_err(|_| "Could not read Linux audio state")
}

fn default_sink() -> Result<String, &'static str> {
    let sink = pactl(&["get-default-sink"])?;
    let sink = sink.trim();
    if sink.is_empty()
        || sink.starts_with('-')
        || !sink
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
    {
        return Err("No default audio output");
    }
    Ok(sink.to_owned())
}

fn read(sink: String) -> Result<Snapshot, &'static str> {
    let volume = pactl(&["get-sink-volume", &sink])?;
    // The Volume line contains one percentage per channel. Ignore the separate balance line.
    let line = volume.lines().next().ok_or("Could not read volume")?;
    let channels: Vec<i32> = line
        .split_whitespace()
        .filter_map(|field| field.strip_suffix('%')?.parse().ok())
        .collect();
    if channels.is_empty()
        || channels.len() > 32
        || channels.iter().any(|&v| !(0..=200).contains(&v))
    {
        return Err("Could not read volume");
    }
    let muted = match pactl(&["get-sink-mute", &sink])?.trim() {
        "Mute: yes" => true,
        "Mute: no" => false,
        _ => return Err("Could not read mute state"),
    };
    Ok(Snapshot {
        sink,
        channels,
        muted,
    })
}

fn apply(base: Option<Snapshot>, steps: i32, live: &AtomicBool) -> Result<Snapshot, &'static str> {
    let sink = default_sink()?;
    let Some(base) = base else { return read(sink) };
    if base.sink != sink {
        return Err("Audio output changed. Release and pinch again.");
    }
    if !live.load(Ordering::Relaxed) {
        return Err("Volume gesture ended");
    }

    let current = read(sink)?;
    if current.channels.len() != base.channels.len() {
        return Err("Audio output changed. Release and pinch again.");
    }
    let offset = steps.clamp(-40, 40) * PERCENT_PER_STEP;
    let desired: Vec<_> = base
        .channels
        .iter()
        .map(|&initial| {
            // Avoid jumping down from existing amplification when the user asks to raise it.
            (initial + offset).clamp(0, initial.max(100))
        })
        .collect();
    if desired != current.channels {
        let levels: Vec<_> = desired.iter().map(|value| format!("{value}%")).collect();
        let mut args = vec!["set-sink-volume", current.sink.as_str()];
        args.extend(levels.iter().map(String::as_str));
        if default_sink()? != current.sink || !live.load(Ordering::Relaxed) {
            return Err("Audio output or gesture changed");
        }
        pactl(&args)?;
        return read(current.sink);
    }
    Ok(current)
}
