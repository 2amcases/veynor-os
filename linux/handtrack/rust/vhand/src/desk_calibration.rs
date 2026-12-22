//! Learn each hand's comfortable open and pinched poses with the wrist supported.
use crate::config::DeskProfile;
use crate::hands::{DeskHand, Hand};
use vhand_proto::Side;

const SAMPLE_SECONDS: f64 = 0.4;
const MIN_FRAMES: usize = 6;
const MAX_SAMPLE_GAP_S: f64 = 0.16;
const MIN_POSE_SEPARATION: f32 = 0.08;
const SESSION_SECONDS: f64 = 24.0;

pub enum Progress {
    Wait(&'static str),
    Saved(DeskProfile),
    Expired,
}

pub struct Calibration {
    pub side: Side,
    start: f64,
    neutral: Option<DeskHand>,
    samples: Vec<DeskHand>,
    steady_since: f64,
    last_sample: f64,
}

impl Calibration {
    pub fn new(side: Side, t: f64) -> Self {
        Self {
            side,
            start: t,
            neutral: None,
            samples: vec![],
            steady_since: t,
            last_sample: t,
        }
    }

    pub fn update(&mut self, t: f64, hands: &[Hand]) -> Progress {
        if t - self.start >= SESSION_SECONDS {
            return Progress::Expired;
        }
        let mut matching = hands.iter().filter(|hand| hand.side == self.side);
        let Some(hand) = matching.next().filter(|_| matching.next().is_none()) else {
            self.samples.clear();
            return Progress::Wait("Keep the selected hand in view, with your wrist supported.");
        };
        let instruction = if self.neutral.is_some() {
            "Make a small thumb-and-index pinch and hold it still."
        } else {
            "Rest your wrist and hold your thumb and index finger comfortably apart."
        };
        let sample = hand.desk_sample().filter(|pose| !hand.is_fist() && self.neutral.map_or(
            pose.gap >= 0.27,
            |open| pose.gap <= (open.gap - MIN_POSE_SEPARATION).min(0.56)
                && open.travel(*pose) <= 0.48 && open.scale_matches(*pose),
        ));
        let Some(pose) = sample else {
            self.samples.clear();
            return Progress::Wait(instruction);
        };
        if t - self.last_sample > MAX_SAMPLE_GAP_S || self.samples.first().is_some_and(|first| {
            (first.gap - pose.gap).abs() > 0.07 || first.travel(pose) > 0.18 || !first.scale_matches(pose)
        }) {
            self.samples.clear();
        }
        self.last_sample = t;
        if self.samples.is_empty() {
            self.steady_since = t;
        }
        self.samples.push(pose);
        if self.samples.len() < MIN_FRAMES || t - self.steady_since < SAMPLE_SECONDS {
            return Progress::Wait(instruction);
        }

        // Use the inner edges of the measured ranges, leaving room for landmark jitter.
        self.samples.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        let count = self.samples.len();
        if let Some(open) = self.neutral {
            let closed = self.samples[count * 3 / 4].gap;
            let separation = open.gap - closed;
            if separation < MIN_POSE_SEPARATION {
                self.samples.clear();
                return Progress::Wait("Keep your wrist still and bring your thumb and index a little closer.");
            }
            let on = (closed + separation * 0.28).clamp(0.06, 0.62);
            let off = (closed + separation * 0.68).clamp(on + 0.025, (on + 0.23).min(0.85));
            return Progress::Saved(DeskProfile { pinch_on: on, pinch_off: off, wrist_y: open.wrist[1] });
        }
        let mut open = self.samples[count / 4];
        self.samples.sort_by(|a, b| a.wrist[1].total_cmp(&b.wrist[1]));
        open.wrist[1] = self.samples[count / 2].wrist[1];
        self.neutral = Some(open);
        self.samples.clear();
        Progress::Wait("Make a small thumb-and-index pinch and hold it still.")
    }
}
