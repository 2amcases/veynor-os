//! One learned custom pose, mapped to an allow-listed action. Off until you record one.
//!
//! Recording: hold the shape still for RECORD_S while the camera sees it. The pose is stored as a
//! template that ignores where the hand is and how big it looks. It is refused if the hand moved
//! too much, or if it looks like a system pose (open palm, fist, pinch, two-finger pinch,
//! thumb-out), because then it would fight the built-in gestures.
//! Recognition: the same shape held still for HOLD_S runs the action once. Drop the shape to re-arm.
//! Everything stays on this computer, in settings.json.
use crate::config::Settings;
use crate::gestures::{bound_action, Action, Ctx, Gesture, Shared};
use crate::hands::{Hand, WRIST};
use serde::{Deserialize, Serialize};

pub const RECORD_S: f64 = 2.0;
const MIN_FRAMES: usize = 15;
const HOLD_S: f64 = 0.5;
const STEADY_LIMIT: f32 = 0.18;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomPose {
    pub template: Vec<f32>,
    pub threshold: f32,
    pub action: String,
}

/// Wrist at the origin, measured in hand sizes: the same shape anywhere, near or far, gives the
/// same numbers. The picture is already mirrored, so a left hand is flipped to match a right one.
pub fn normalize(h: &Hand) -> Vec<f32> {
    let w = h.xy(WRIST);
    let size = h.size();
    let flip = if h.side == vhand_proto::Side::Left { -1.0 } else { 1.0 };
    h.pts.iter().flat_map(|p| [flip * (p[0] - w[0]) / size, (p[1] - w[1]) / size]).collect()
}

pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::INFINITY;
    }
    (a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / (a.len() / 2) as f32).sqrt()
}

pub enum LearnProgress {
    Wait(&'static str),
    Done(CustomPose),
    Refused(&'static str),
}

/// Collects frames while the user holds the new shape.
pub struct Learn {
    pub action: String,
    started: f64,
    frames: Vec<Vec<f32>>,
    system_like: usize,
}

impl Learn {
    pub fn new(action: &str, t: f64) -> Self {
        Self { action: action.to_string(), started: t, frames: vec![], system_like: 0 }
    }

    pub fn feed(&mut self, hand: Option<&Hand>, t: f64, s: &Settings) -> LearnProgress {
        if let Some(h) = hand {
            let system = h.is_open_palm() || h.is_fist() || h.is_thumb_only()
                || h.pinch_gap() < s.pinch_limits(h.side).1 || h.search_click(s.pinch_on);
            if system {
                self.system_like += 1;
            }
            self.frames.push(normalize(h));
        }
        if t - self.started < RECORD_S {
            return LearnProgress::Wait("Hold your new hand shape still…");
        }
        if self.frames.len() < MIN_FRAMES {
            return LearnProgress::Refused("Couldn't see your hand well enough. Try again in better light.");
        }
        if self.system_like * 3 > self.frames.len() {
            return LearnProgress::Refused("That shape is too close to a built-in gesture. Try a different one.");
        }
        let n = self.frames.len() as f32;
        let template: Vec<f32> = (0..self.frames[0].len()).map(|i| self.frames.iter().map(|f| f[i]).sum::<f32>() / n).collect();
        let spread = self.frames.iter().map(|f| distance(f, &template)).fold(0.0, f32::max);
        if spread > STEADY_LIMIT {
            return LearnProgress::Refused("Your hand moved too much. Hold the shape still and try again.");
        }
        LearnProgress::Done(CustomPose { template, threshold: (spread * 2.5).clamp(0.08, 0.22), action: self.action.clone() })
    }
}

/// Recognizes the learned pose and runs its action once per hold.
#[derive(Default)]
pub struct CustomGesture {
    since: Option<f64>,
    armed: bool,
}

impl Gesture for CustomGesture {
    fn name(&self) -> &'static str {
        "custom"
    }
    fn reset(&mut self) {
        self.since = None;
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(pose) = c.s.custom_pose.as_ref() else { return vec![] };
        let matched = c.primary.is_some_and(|h| distance(&normalize(h), &pose.template) <= pose.threshold);
        if !matched {
            self.since = None;
            self.armed = true;
            return vec![];
        }
        if !self.armed || e.busy.is_some() {
            return vec![];
        }
        let since = *self.since.get_or_insert(c.t);
        if c.t - since < HOLD_S {
            return vec![];
        }
        self.armed = false;
        self.since = None;
        bound_action(&pose.action, c.s).into_iter().collect()
    }
}
