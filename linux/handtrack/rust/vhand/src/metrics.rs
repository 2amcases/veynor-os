//! Built-in measurement for the release gates (GESTURE_DESKTOP_PLAN.md). Counts and timings
//! only: no camera frames, no landmarks, no window titles, no typed keys. Kept in memory for the
//! current test run, and written to a file only when you press Save in Gesture Control.
use crate::gestures::{Action, WindowAction};
use std::collections::BTreeMap;

/// The test runs Gesture Control offers.
pub const GATES: &[&str] = &[
    "rest", "click", "search", "switch", "minimize", "workspace", "cancel", "free",
];
/// What you can record by hand after an attempt (the recognizer cannot see its own misses).
pub const MARKS: &[&str] = &["hit", "miss", "wrong", "duplicate"];

/// Two of the same discrete action this close together count as a possible duplicate.
const DUPLICATE_S: f64 = 0.6;
/// Smart Search must come to the front within this long to count as opened.
const SEARCH_OPEN_TIMEOUT_S: f64 = 5.0;
/// Most timing samples kept per series (the oldest are dropped).
const MAX_SAMPLES: usize = 4096;
/// Smart Search's window class as config::app_class stores it.
pub const SEARCH_CLASS: &str = "veynorsmartsearch";

#[derive(Default)]
struct Series(Vec<f32>);

impl Series {
    fn push(&mut self, v: f32) {
        if v.is_finite() {
            if self.0.len() == MAX_SAMPLES {
                self.0.remove(0);
            }
            self.0.push(v);
        }
    }

    /// Nearest-rank percentile, or None with no samples.
    fn percentile(&self, p: f32) -> Option<f32> {
        if self.0.is_empty() {
            return None;
        }
        let mut v = self.0.clone();
        v.sort_by(f32::total_cmp);
        let rank = ((p / 100.0) * v.len() as f32).ceil().max(1.0) as usize;
        Some(v[rank.min(v.len()) - 1])
    }

    fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "n": self.0.len(),
            "p50": self.percentile(50.0).map(round2),
            "p95": self.percentile(95.0).map(round2),
            "max": self.0.iter().copied().reduce(f32::max).map(round2),
        })
    }
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// The gate a discrete action counts toward, or None for continuous output (moves, wheel
/// ticks, previews) that is not one deliberate action.
pub fn action_label(a: &Action) -> Option<&'static str> {
    Some(match a {
        Action::Click(..) => "click",
        Action::Down(..) => "drag",
        Action::MomentumStart => "momentum",
        Action::Run(_, "Smart Search") => "search",
        Action::Run(..) => "launch",
        Action::Keys(_, "next workspace" | "previous workspace") => "workspace",
        Action::Keys(_, "zoom in" | "zoom out") => "zoom",
        Action::Keys(..) => "keys",
        Action::Pause => "pause",
        Action::Resume => "resume",
        Action::Window(WindowAction::Finish(Some(_))) => "window",
        Action::Window(WindowAction::Workspace(_)) => "workspace",
        Action::Window(WindowAction::Media(_)) => "media",
        Action::Pose(_) => "pose",
        _ => return None,
    })
}

/// What the first-use lessons in Gesture Control wait for: any action label, plus pointing
/// (cursor moves) and scrolling, which action_label leaves out as continuous output.
pub fn lesson_label(a: &Action) -> Option<&'static str> {
    match a {
        Action::Move(..) => Some("point"),
        Action::Scroll(..) | Action::MomentumScroll(..) => Some("scroll"),
        _ => action_label(a),
    }
}

/// Counts since vhand started of what the lessons look for. Only how many, never where or when.
#[derive(Default)]
pub struct Seen(BTreeMap<&'static str, u32>);

impl Seen {
    pub fn add(&mut self, actions: &[Action]) {
        for label in actions.iter().filter_map(lesson_label) {
            let n = self.0.entry(label).or_default();
            *n = n.saturating_add(1);
        }
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!(self.0)
    }
}

#[derive(Default)]
pub struct Metrics {
    gate: Option<&'static str>,
    started: f64,
    stopped: Option<f64>,
    actions: BTreeMap<&'static str, u32>,
    cancels: BTreeMap<&'static str, u32>,
    duplicates: u32,
    marks: BTreeMap<&'static str, u32>,
    last_action: Option<(&'static str, f64)>,
    /// Packet received to actions dispatched, every frame (ms).
    frame_ms: Series,
    /// The same, only for frames that dispatched a discrete action (ms).
    dispatch_ms: Series,
    /// Camera capture to send on the Mac, as the Mac reports it (ms).
    mac_ms: Series,
    /// Smart Search dispatched to its window in front (ms).
    search_open_ms: Series,
    search_pending: Option<f64>,
    search_timeouts: u32,
}

impl Metrics {
    /// Start a test run (resets every count). False if the gate name is not offered.
    pub fn start(&mut self, gate: &str, t: f64) -> bool {
        let Some(gate) = GATES.iter().copied().find(|g| *g == gate) else { return false };
        *self = Self { gate: Some(gate), started: t, ..Self::default() };
        true
    }

    pub fn stop(&mut self, t: f64) {
        if self.gate.is_some() && self.stopped.is_none() {
            self.stopped = Some(t);
            self.search_pending = None;
        }
    }

    fn running(&self) -> bool {
        self.gate.is_some() && self.stopped.is_none()
    }

    /// One processed frame: its processing time and the discrete actions it dispatched.
    pub fn frame(&mut self, t: f64, processing_ms: f32, mac_ms: Option<f32>, actions: &[Action]) {
        if !self.running() {
            return;
        }
        self.frame_ms.push(processing_ms);
        if let Some(mac) = mac_ms {
            self.mac_ms.push(mac);
        }
        let mut dispatched = false;
        for label in actions.iter().filter_map(action_label) {
            dispatched = true;
            *self.actions.entry(label).or_default() += 1;
            if self.last_action.is_some_and(|(last, at)| last == label && t - at < DUPLICATE_S && label != "pause" && label != "resume") {
                self.duplicates += 1;
            }
            self.last_action = Some((label, t));
            if label == "search" {
                self.search_pending = Some(t);
            }
        }
        if dispatched {
            self.dispatch_ms.push(processing_ms);
        }
    }

    pub fn cancel(&mut self, reason: &'static str) {
        if self.running() {
            *self.cancels.entry(reason).or_default() += 1;
        }
    }

    /// A hand-recorded result. False if the mark is not offered or no run is active.
    pub fn mark(&mut self, mark: &str) -> bool {
        let Some(mark) = MARKS.iter().copied().find(|m| *m == mark) else { return false };
        if !self.running() {
            return false;
        }
        *self.marks.entry(mark).or_default() += 1;
        true
    }

    /// The focused app's class, every frame: times Smart Search coming to the front.
    pub fn focused(&mut self, t: f64, class: Option<&str>) {
        let Some(since) = self.search_pending else { return };
        if class == Some(SEARCH_CLASS) {
            self.search_open_ms.push(((t - since) * 1000.0) as f32);
            self.search_pending = None;
        } else if t - since > SEARCH_OPEN_TIMEOUT_S {
            self.search_timeouts += 1;
            self.search_pending = None;
        }
    }

    /// The run as reported in the status line and saved to a file. None before any run.
    pub fn report(&self, t: f64) -> Option<serde_json::Value> {
        let gate = self.gate?;
        let end = self.stopped.unwrap_or(t);
        Some(serde_json::json!({
            "gate": gate,
            "running": self.stopped.is_none(),
            "seconds": ((end - self.started).max(0.0) * 10.0).round() / 10.0,
            "actions": self.actions,
            "cancels": self.cancels,
            "duplicates": self.duplicates,
            "marks": self.marks,
            "frameMs": self.frame_ms.summary(),
            "dispatchMs": self.dispatch_ms.summary(),
            "macMs": self.mac_ms.summary(),
            "searchOpenMs": self.search_open_ms.summary(),
            "searchTimeouts": self.search_timeouts,
        }))
    }
}

/// Write a finished run to ~/.local/share/veynor-hand/runs/ (owner-only). Returns the path.
pub fn save(report: &serde_json::Value) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share"))
        .join("veynor-hand/runs");
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let gate = report["gate"].as_str().unwrap_or("run");
    let path = dir.join(format!("{stamp}-{gate}.json"));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    file.write_all(serde_json::to_string_pretty(report)?.as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_actions_duplicates_and_marks_only_while_running() {
        let mut m = Metrics::default();
        m.frame(0.0, 1.0, None, &[Action::Click(1.0, 1.0)]);
        assert!(m.report(0.0).is_none(), "no run yet");
        assert!(!m.start("nope", 0.0));
        assert!(m.start("click", 0.0));
        m.frame(1.0, 2.0, Some(20.0), &[Action::Click(1.0, 1.0), Action::Move(2.0, 2.0)]);
        m.frame(1.3, 3.0, Some(22.0), &[Action::Click(1.0, 1.0)]);
        m.frame(3.0, 1.0, Some(21.0), &[]);
        m.cancel("moved-back");
        assert!(m.mark("hit") && !m.mark("maybe"));
        let r = m.report(4.0).unwrap();
        assert_eq!(r["actions"]["click"], 2);
        assert_eq!(r["duplicates"], 1, "two clicks 0.3 s apart");
        assert_eq!(r["cancels"]["moved-back"], 1);
        assert_eq!(r["marks"]["hit"], 1);
        assert_eq!(r["frameMs"]["n"], 3);
        assert_eq!(r["dispatchMs"]["n"], 2);
        m.stop(5.0);
        assert!(!m.mark("hit"), "stopped runs take no marks");
        m.frame(6.0, 1.0, None, &[Action::Click(1.0, 1.0)]);
        assert_eq!(m.report(9.0).unwrap()["seconds"], 5.0);
    }

    #[test]
    fn times_smart_search_coming_to_the_front() {
        let mut m = Metrics::default();
        m.start("search", 0.0);
        m.frame(1.0, 1.0, None, &[Action::Run(vec![], "Smart Search")]);
        m.focused(1.1, Some("thunar"));
        m.focused(1.25, Some(SEARCH_CLASS));
        let r = m.report(2.0).unwrap();
        assert_eq!(r["searchOpenMs"]["n"], 1);
        assert_eq!(r["searchOpenMs"]["p50"], 250.0);
        m.frame(3.0, 1.0, None, &[Action::Run(vec![], "Smart Search")]);
        m.focused(9.0, None);
        assert_eq!(m.report(9.0).unwrap()["searchTimeouts"], 1);
    }

    #[test]
    fn lessons_count_pointing_scrolling_and_clicks() {
        let mut seen = Seen::default();
        seen.add(&[Action::Move(1.0, 1.0), Action::Move(2.0, 2.0), Action::Scroll(0, 3), Action::Click(1.0, 1.0)]);
        let j = seen.json();
        assert_eq!(j["point"], 2);
        assert_eq!(j["scroll"], 1);
        assert_eq!(j["click"], 1);
        assert!(j.get("window").is_none());
    }

    #[test]
    fn percentiles_use_nearest_rank() {
        let mut s = Series::default();
        for v in 1..=100 {
            s.push(v as f32);
        }
        assert_eq!(s.percentile(50.0), Some(50.0));
        assert_eq!(s.percentile(95.0), Some(95.0));
    }
}
