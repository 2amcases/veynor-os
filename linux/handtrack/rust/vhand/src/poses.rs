//! Free poses for app gestures (Gesture SDK, src/kernel/gestureSdk.vey). The system never uses these.
//! A pose counts when it is held still for HOLD_S, fires once, and re-arms only after the pose is
//! dropped. Nothing fires while paused or while a system gesture owns the hand.
use crate::gestures::{Ctx, Gesture, PoseFired, Shared};
use crate::hands::{dist, Hand, PINKY_TIP, THUMB_TIP, WRIST};

const HOLD_S: f64 = 0.4;
const STILL_HAND_SIZES: f32 = 0.2;

/// The free pose this hand is making, if any. Order matters: more specific shapes first.
pub fn classify(h: &Hand) -> Option<&'static str> {
    let [index, middle, ring, pinky] = h.fingers_out();
    let size = h.size();
    if dist(h.xy(THUMB_TIP), h.xy(PINKY_TIP)) / size < 0.35 && index && middle && ring {
        return Some("pinky-pinch");
    }
    match (index, middle, ring, pinky, h.thumb_out()) {
        (false, false, false, false, true) => Some("thumbs-up"),
        (true, true, false, false, _) => Some("peace"),
        (true, false, false, true, _) => Some("rock"),
        (true, false, false, false, true) => Some("l-shape"),
        _ => None,
    }
}

#[derive(Default)]
pub struct FreePoses {
    current: Option<(&'static str, f64, [f32; 2])>,
    fired: Option<&'static str>,
}

impl Gesture for FreePoses {
    fn name(&self) -> &'static str {
        "poses"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<crate::gestures::Action> {
        let pose = c.primary.and_then(classify);
        let Some((h, pose)) = c.primary.zip(pose) else {
            self.current = None;
            self.fired = None;
            return vec![];
        };
        if self.fired == Some(pose) || e.busy.is_some() {
            return vec![];
        }
        self.fired = None;
        let w = h.xy(WRIST);
        match self.current {
            Some((p, since, start)) if p == pose && dist(w, start) / h.size() <= STILL_HAND_SIZES => {
                if c.t - since >= HOLD_S {
                    self.current = None;
                    self.fired = Some(pose);
                    return vec![crate::gestures::Action::Pose(PoseFired(pose))];
                }
            }
            _ => self.current = Some((pose, c.t, w)),
        }
        vec![]
    }
}
