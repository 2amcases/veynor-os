//! Gestures, ported from veynor_hand/gestures.py (same rules, same thresholds). Each gesture is one
//! struct implementing `Gesture`; add your own and list it in `default_gestures()`.
//! Gestures never touch the desktop: they return Actions and input.rs carries them out.
use crate::config::Settings;
use crate::filter::OneEuro;
use crate::hands::{dist, DeskHand, Hand, INDEX_MCP, INDEX_TIP, THUMB_TIP, WRIST};
#[cfg(test)]
use crate::hands::MIDDLE_TIP;
use vhand_proto::Side;

pub const TRACKING_GAP_S: f64 = 0.3;
const INPUT_QUIET_S: f64 = 0.35;

#[derive(Clone, Copy)]
pub enum InputOwner {
    Keyboard,
    Pointer,
}

impl InputOwner {
    pub fn status(self) -> &'static str {
        match self {
            Self::Keyboard => "keyboard",
            Self::Pointer => "pointer",
        }
    }
}
const AXIS_SLOPE: f32 = 0.364; // tan(20 degrees)

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Move(f32, f32),
    Click(f32, f32),
    Down(f32, f32),
    Up(f32, f32),
    Scroll(i32, i32), // dx, dy; dy > 0 = scroll down
    MomentumStart,
    MomentumScroll(i32, i32),
    MomentumEnd,
    Keys(String, &'static str),
    Run(Vec<String>, &'static str),
    Pause,
    Resume,
    Calibrated([f32; 4]),
    Info(String),
    Window(WindowAction),
    Holo(crate::holo::HoloView),
    /// A free pose for app gestures, held and recognized (see poses.rs).
    Pose(PoseFired),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseFired(pub &'static str);

/// Every reason a gesture can end without its action. Gesture Control (handLink.vey) uses the
/// same ids and the same words.
#[cfg_attr(not(test), allow(dead_code))]
pub const CANCEL_REASONS: &[&str] = &[
    "moved-back", "mouse", "keyboard", "app-changed", "hand-changed", "tracking-lost", "fist",
    "paused", "front-changed", "window-gone",
];

/// The words the gesture bar shows for a cancel reason.
pub fn cancel_words(reason: &str) -> &'static str {
    match reason {
        "moved-back" => "Canceled: you moved back",
        "mouse" => "Canceled: mouse took over",
        "keyboard" => "Canceled: keyboard took over",
        "app-changed" => "Canceled: app changed",
        "hand-changed" => "Canceled: hand changed",
        "tracking-lost" => "Canceled: tracking lost",
        "fist" => "Canceled: fist",
        "paused" => "Canceled: paused",
        "front-changed" => "Canceled: the front window changed",
        "window-gone" => "Canceled: that window is gone",
        _ => "Canceled",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowGesture {
    Switch,
    Minimize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WorkspaceDirection {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAction {
    Preview(WindowGesture, f32),
    Finish(Option<f32>),
    Cancel,
    CancelSnap,
    Hint(&'static str),
    Volume(i32),
    VolumeEnd,
    MediaHold(u8),
    MediaHoldEnd,
    Media(MediaCommand),
    Workspace(WorkspaceDirection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldFeedback {
    Pause(u8),
    Resume(u8),
    Scroll(u8),
}

fn progress_percent(elapsed_ms: f64, required_ms: f64) -> u8 {
    ((elapsed_ms / required_ms * 50.0).clamp(0.0, 49.0) as u8) * 2
}

/// State every gesture can read and change.
#[derive(Default, Debug)]
pub struct Shared {
    pub paused: bool,
    pub calibrating: bool,
    pub busy: Option<&'static str>,
    pub cursor_lock: Option<(f32, f32)>,
    pub scroll_coasting: bool,
    pub single_pinch: bool,
    pub workspace_swiping: bool,
    pub hold_feedback: Option<HoldFeedback>,
    pub cursor: Option<(f32, f32)>,
    pub pointer: Option<(f32, f32)>,
    /// Target snapping: nearby control bounds and the one the cursor is held on.
    pub snap: crate::target_snap::Snapper,
}

pub struct Ctx<'a> {
    pub t: f64,
    pub s: &'a Settings,
    pub screen: (f32, f32),
    pub primary: Option<&'a Hand>,
    pub secondary: Option<&'a Hand>,
    hand_interrupted: bool,
}

impl Ctx<'_> {
    fn search_limits(&self, side: Side) -> (f32, f32) {
        let (on, off) = self.s.pinch_limits(side);
        // A compact neutral pose can be closer than the stock Search release threshold.
        (self.s.pinch_on.min(on), self.s.pinch_off.min(off))
    }

    /// `was` = already pinching (looser threshold). A new pinch must not be a curled fist.
    pub fn pinching(&self, hand: Option<&Hand>, was: bool) -> bool {
        match hand {
            None => false,
            Some(h) => {
                let (on, off) = self.s.pinch_limits(h.side);
                if was { h.pinch_gap() < off }
                else {
                    h.pinch_gap() < on && !h.is_fist()
                        && (self.s.desk_profile(h.side).is_some() || h.fingers_out().iter().any(|f| *f))
                }
            }
        }
    }
}

pub trait Gesture {
    fn name(&self) -> &'static str;
    fn works_when_paused(&self) -> bool {
        false
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action>;
    fn reset(&mut self) {}
    /// Let go of anything held (a drag's mouse button).
    fn release(&mut self, _e: &mut Shared) -> Vec<Action> {
        Vec::new()
    }
}

fn pt(p: (f32, f32)) -> [f32; 2] {
    [p.0, p.1]
}

// Integrate filtered hand deltas from the current desktop position.
const RELATIVE_UNITS: f32 = 1024.0;

#[derive(Default)]
struct RelativePointer {
    sample: Option<((f32, f32), f64)>,
    position: (f32, f32),
    locked: bool,
}

impl RelativePointer {
    fn update(&mut self, input: (f32, f32), c: &Ctx, e: &Shared) -> (f32, f32) {
        let locked = e.cursor_lock.is_some() || e.scroll_coasting;
        let last = self.sample.replace((input, c.t));
        let starting_drag = self.locked && !locked && e.single_pinch && e.busy == Some("pinch");
        let Some((previous, at)) = last.filter(|_| self.locked == locked || starting_drag) else {
            self.position = e.cursor.unwrap_or((c.screen.0 / 2.0, c.screen.1 / 2.0));
            self.locked = locked;
            return self.position;
        };
        self.locked = locked;
        let dx = input.0 - previous.0;
        let dy = input.1 - previous.1;
        let speed = dx.hypot(dy) / (c.t - at).max(0.001) as f32;
        let t = ((speed - 60.0) / 820.0).clamp(0.0, 1.0);
        let curve = t * t * (3.0 - 2.0 * t);
        // While pinched, keep the virtual point useful for drag recognition and scroll,
        // independent of acceleration and the physical pointer clamp.
        let gain = if locked { 1.0 } else { 0.55 + 9.45 * curve };
        let scale = (c.s.pointer_gain() / 0.55) * gain / RELATIVE_UNITS;
        self.position.0 += dx * scale * c.screen.0;
        self.position.1 += dy * scale * c.screen.1;
        if !locked {
            self.position.0 = self.position.0.clamp(0.0, (c.screen.0 - 1.0).max(0.0));
            self.position.1 = self.position.1.clamp(0.0, (c.screen.1 - 1.0).max(0.0));
        }
        self.position
    }
}

// ── Cursor ─────────────────────────────────────────────────────────────
pub struct Cursor {
    fx: OneEuro,
    fy: OneEuro,
    emitted: Option<(f32, f32)>,
    relative: RelativePointer,
    lost: bool,
    reacquired_at: Option<f64>,
    /// Last fingertip and knuckle we trusted. A click drops the tip while the knuckle stays.
    trusted_tip: Option<(f32, f32)>,
    trusted_mcp: Option<(f32, f32)>,
    pinch_offset: Option<(f32, f32)>,
}

impl Cursor {
    const REACQUIRE_S: f64 = 0.15;
    pub fn new(s: &Settings) -> Self {
        Self { fx: OneEuro::new(s.smooth_min_cutoff, s.smooth_beta), fy: OneEuro::new(s.smooth_min_cutoff, s.smooth_beta), emitted: None, relative: RelativePointer::default(), lost: true, reacquired_at: None, trusted_tip: None, trusted_mcp: None, pinch_offset: None }
    }
    fn map_pt(c: &Ctx, nx: f32, ny: f32) -> (f32, f32) {
        let [x0, y0, x1, y1] = c.s.calibration;
        let m = |v: f32, a: f32, b: f32| (0.5 + ((v - a) / (b - a).max(1e-3) - 0.5) * c.s.pointer_gain()).clamp(0.0, 1.0);
        (m(nx, x0, x1) * (c.screen.0 - 1.0), m(ny, y0, y1) * (c.screen.1 - 1.0))
    }
    fn target(c: &Ctx, h: &Hand) -> (f32, f32) {
        let p = h.xy(INDEX_TIP);
        Self::map_pt(c, p[0], p[1])
    }
    /// 1 when the knuckle traveled with the fingertip (a real point). Near 0 when only the
    /// fingertip drops, which is a click. The cursor moves only at 75% or better.
    fn move_confidence(&self, tip: (f32, f32), mcp: (f32, f32)) -> f32 {
        let (Some(t), Some(m)) = (self.trusted_tip, self.trusted_mcp) else { return 1.0 };
        let tip_travel = dist(pt(t), pt(tip));
        if tip_travel < 4.0 {
            return 1.0;
        }
        (dist(pt(m), pt(mcp)) / tip_travel).min(1.0)
    }
}

impl Gesture for Cursor {
    fn name(&self) -> &'static str {
        "cursor"
    }
    fn reset(&mut self) {
        self.lost = true;
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(h) = c.primary else {
            self.lost = true;
            e.pointer = None;
            return vec![]; // hand gone: freeze, never jump
        };
        if e.workspace_swiping {
            self.lost = true;
            e.pointer = e.cursor;
            return vec![];
        }
        let relative = c.s.relative_pointer && !e.calibrating;
        if relative && !c.pinching(Some(h), true) && (!h.fingers_out()[0] || h.is_open_palm()) {
            self.lost = true;
            e.pointer = e.cursor;
            return vec![];
        }
        for f in [&mut self.fx, &mut self.fy] {
            f.min_cutoff = c.s.smooth_min_cutoff;
            f.beta = c.s.smooth_beta;
        }
        if self.lost || c.hand_interrupted || (!e.single_pinch && self.pinch_offset.is_some()) {
            self.emitted = e.cursor.or(self.emitted);
            self.relative = RelativePointer::default();
            self.fx.reset();
            self.fy.reset();
            self.trusted_tip = None;
            self.trusted_mcp = None;
            self.pinch_offset = None;
            self.reacquired_at = Some(c.t);
            self.lost = false;
        }
        let knuckle = h.xy(INDEX_MCP);
        let (target, mcp) = if relative {
            let [x, y] = h.xy(INDEX_TIP);
            ((x * RELATIVE_UNITS, y * RELATIVE_UNITS),
             (knuckle[0] * RELATIVE_UNITS, knuckle[1] * RELATIVE_UNITS))
        } else {
            (Self::target(c, h), Self::map_pt(c, knuckle[0], knuckle[1]))
        };
        let (tx, ty) = if e.single_pinch {
            // Move from the same aim point but follow the knuckle while fingers are touching.
            // Anchor to the last trusted aim before the pinch: the fingertip dips as it closes,
            // and with light smoothing that dip would otherwise move the click.
            let base = self.trusted_tip.unwrap_or(target);
            let (dx, dy) = *self.pinch_offset.get_or_insert((base.0 - mcp.0, base.1 - mcp.1));
            (mcp.0 + dx, mcp.1 + dy)
        } else {
            target
        };
        // Outside a held pinch, ignore fingertip-only jumps from finger flexion.
        if !e.single_pinch && self.move_confidence((tx, ty), mcp) < 0.75 {
            e.pointer = if relative { e.pointer.or(e.cursor) } else { self.emitted };
            if relative {
                self.fx.reset();
                self.fy.reset();
                let rebased = (self.fx.step(tx, c.t), self.fy.step(ty, c.t));
                if self.relative.sample.is_some() {
                    self.relative.sample = Some((rebased, c.t));
                }
                self.trusted_tip = Some((tx, ty));
                self.trusted_mcp = Some(mcp);
            }
            return vec![];
        }
        self.trusted_tip = Some((tx, ty));
        self.trusted_mcp = Some(mcp);
        let filtered = (self.fx.step(tx, c.t), self.fy.step(ty, c.t));
        if relative {
            let position = self.relative.update(filtered, c, e);
            e.pointer = Some(position);
            if e.cursor_lock.is_some() || e.scroll_coasting {
                return vec![];
            }
            let rounded = Self::snap(c, e, (position.0.round(), position.1.round()));
            let rounded = (rounded.0.round(), rounded.1.round());
            if e.cursor.is_none() {
                self.emitted = Some(rounded);
                e.cursor = Some(rounded);
                return vec![];
            }
            let at_edge = rounded.0 <= 0.0 || rounded.1 <= 0.0
                || rounded.0 >= c.screen.0 - 1.0 || rounded.1 >= c.screen.1 - 1.0;
            if e.cursor.is_some_and(|last| {
                last == rounded || (!at_edge && !e.single_pinch && dist(pt(last), pt(rounded)) < 2.0)
            }) {
                return vec![];
            }
            self.emitted = Some(rounded);
            e.cursor = Some(rounded);
            return vec![Action::Move(rounded.0, rounded.1)];
        }
        let (mut x, mut y) = filtered;
        e.pointer = Some((x, y));
        if e.cursor_lock.is_some() || e.scroll_coasting {
            return vec![];
        }
        if let (Some(em), Some(at)) = (self.emitted, self.reacquired_at) {
            let k = ((c.t - at) / Self::REACQUIRE_S).min(1.0) as f32;
            if k < 1.0 {
                x = em.0 + (x - em.0) * k;
                y = em.1 + (y - em.1) * k;
            } else {
                self.reacquired_at = None;
            }
        }
        let unsnapped = e.snap.snapped().is_none();
        let (x, y) = Self::snap(c, e, (x, y));
        // Snapping on or off is a deliberate jump, so it skips the dead zone.
        let snap_changed = unsnapped != e.snap.snapped().is_none();
        if let Some(em) = self.emitted {
            if !snap_changed && dist(pt(em), [x, y]) < c.s.deadzone_px {
                return vec![];
            }
        }
        self.emitted = Some((x, y));
        e.cursor = self.emitted;
        vec![Action::Move(x.round(), y.round())]
    }
}

impl Cursor {
    /// Target snapping, when switched on, only while pointing: never during a pinch, drag,
    /// scroll, window gesture or calibration. A pinch keeps the snapped spot, so it clicks there.
    fn snap(c: &Ctx, e: &mut Shared, p: (f32, f32)) -> (f32, f32) {
        if e.single_pinch {
            return p;
        }
        if !c.s.target_snapping || e.calibrating || e.busy.is_some() || e.workspace_swiping {
            e.snap.release();
            return p;
        }
        e.snap.apply(p)
    }
}

// ── Pinch: click, drag, scroll ─────────────────────────────────────────
#[derive(PartialEq, Clone, Copy, Debug)]
enum PinchState {
    Idle,
    Pressed,
    Dragging,
    Scrolling,
}

#[derive(Clone, Copy, Debug)]
enum ScrollAxis {
    Horizontal,
    Vertical,
}

// Calibrated desk pinches use brief frame-confirmed contact and release. The delay is
// confined to the pinch recognizer; pointing and physical input are processed every frame.
const DESK_NEUTRAL_S: f64 = 0.075;
const DESK_EDGE_CONFIRM_S: f64 = 0.024;
const DESK_SAMPLE_GAP_S: f64 = 0.16;
const DESK_ABOVE_REST_Y: f32 = 0.075;

#[derive(Clone, Copy)]
struct DeskContact {
    at: f64,
    hand: DeskHand,
    pointer: (f32, f32),
    anchor: (f32, f32),
}

#[derive(Default)]
struct DeskPinch {
    last: Option<(f64, DeskHand)>,
    neutral: Option<(f64, DeskHand)>,
    armed: bool,
    contact: Option<DeskContact>,
    opening_at: Option<f64>,
    origin: Option<DeskHand>,
}

impl DeskPinch {
    fn accept_sample(&mut self, at: f64, hand: DeskHand) -> bool {
        self.last.replace((at, hand)).is_none_or(|(previous_at, previous)| {
            let dt = at - previous_at;
            dt <= DESK_SAMPLE_GAP_S && previous.scale_matches(hand)
                && previous.travel(hand) <= 0.30 + 16.0 * dt as f32
        })
    }

    fn start(
        &mut self,
        at: f64,
        hand: DeskHand,
        (close, open): (f32, f32),
        pointer: (f32, f32),
        anchor: (f32, f32),
    ) -> Option<DeskContact> {
        if hand.gap >= open {
            self.observe_neutral(at, hand);
            return None;
        }
        let (_, neutral) = self.neutral?;
        if !self.armed || neutral.travel(hand) > 0.18 {
            self.disarm();
            return None;
        }
        if hand.gap >= close {
            self.contact = None;
            return None;
        }
        let contact = *self.contact.get_or_insert(DeskContact { at, hand, pointer, anchor });
        if at - contact.at < DESK_EDGE_CONFIRM_S {
            return None;
        }
        self.disarm();
        self.origin = Some(contact.hand);
        Some(contact)
    }

    fn observe_neutral(&mut self, at: f64, hand: DeskHand) {
        self.contact = None;
        if self.neutral.is_none_or(|(_, neutral)| neutral.travel(hand) > 0.11) {
            self.neutral = Some((at, hand));
            self.armed = false;
        }
        if self.neutral.is_some_and(|(since, _)| at - since >= DESK_NEUTRAL_S) {
            self.armed = true;
        }
    }

    fn disarm(&mut self) {
        self.neutral = None;
        self.contact = None;
        self.armed = false;
    }

    fn release_at(&mut self, t: f64) -> Option<f64> {
        let since = *self.opening_at.get_or_insert(t);
        (t - since >= DESK_EDGE_CONFIRM_S).then_some(since)
    }
}

pub struct PinchClick {
    state: PinchState,
    t0: f64,
    start: (f32, f32),
    anchor: (f32, f32),
    scroll_ref: (f32, f32),
    scroll_axis: Option<ScrollAxis>,
    wait_for_open: bool,
    desk: DeskPinch,
    trail: Vec<(f64, (f32, f32))>,
    momentum: Option<Momentum>,
}

/// Coasting after a flick: velocity in scroll pixels per second on the locked axis.
#[derive(Clone, Copy, Debug)]
struct Momentum {
    axis: ScrollAxis,
    v: f32,
    accum: f32,
    left: i32,
    last: f64,
    ends: f64,
    wrist: [f32; 2],
    index_base: [f32; 2],
    palm: f32,
}

const MOMENTUM_DURATION_S: f64 = 0.55;
pub const MOMENTUM_FRAME_GAP_S: f64 = 0.10;
const MOMENTUM_HAND_SLOP: f32 = 0.18;
const FLICK_PX_S: f32 = 900.0;
const MOMENTUM_MAX_TICKS: i32 = 40;
const MAX_SCROLL_TICKS_PER_FRAME: i32 = 8;

impl Default for PinchClick {
    fn default() -> Self {
        Self {
            state: PinchState::Idle,
            t0: 0.0,
            start: (0.0, 0.0),
            anchor: (0.0, 0.0),
            scroll_ref: (0.0, 0.0),
            scroll_axis: None,
            wait_for_open: false,
            desk: DeskPinch::default(),
            trail: Vec::new(),
            momentum: None,
        }
    }
}

impl PinchClick {
    fn moved(&self, e: &Shared) -> f32 {
        e.pointer.map(|p| dist(pt(p), pt(self.start))).unwrap_or(0.0)
    }
    fn desk_travel(&self, c: &Ctx, sample: Option<DeskHand>) -> Option<f32> {
        let (origin, current) = self.desk.origin.zip(sample)?;
        let palm_point = |hand: DeskHand| [
            (hand.wrist[0] + hand.knuckle[0]) * 0.5,
            (hand.wrist[1] + hand.knuckle[1]) * 0.5,
        ];
        let [x0, y0] = palm_point(origin);
        let [x1, y1] = palm_point(current);
        Some(if c.s.relative_pointer {
            (x1 - x0).hypot(y1 - y0) * RELATIVE_UNITS
        } else {
            dist(pt(Cursor::map_pt(c, x0, y0)), pt(Cursor::map_pt(c, x1, y1)))
        })
    }

    fn scroll(&mut self, point: (f32, f32), step: f32) -> Vec<Action> {
        if !step.is_finite() || step < 1.0 {
            return vec![];
        }
        let dx = self.scroll_ref.0 - point.0;
        let dy = self.scroll_ref.1 - point.1;
        if self.scroll_axis.is_none() {
            self.scroll_axis = if dx.abs() >= step && dy.abs() <= dx.abs() * AXIS_SLOPE {
                Some(ScrollAxis::Horizontal)
            } else if dy.abs() >= step && dx.abs() <= dy.abs() * AXIS_SLOPE {
                Some(ScrollAxis::Vertical)
            } else {
                None
            };
        }
        let (x, y) = match self.scroll_axis {
            Some(ScrollAxis::Horizontal) => ((dx / step) as i32, 0),
            Some(ScrollAxis::Vertical) => (0, (dy / step) as i32),
            None => return vec![],
        };
        if x == 0 && y == 0 {
            return vec![];
        }
        self.scroll_ref.0 -= x as f32 * step;
        self.scroll_ref.1 -= y as f32 * step;
        let limit = MAX_SCROLL_TICKS_PER_FRAME;
        vec![Action::Scroll(x.clamp(-limit, limit), y.clamp(-limit, limit))]
    }

    /// Start coasting if the last 150 ms of a pinch-scroll were a deliberate flick.
    fn flick(&self, t: f64, s: &Settings, hand: &Hand) -> Option<Momentum> {
        let axis = self.scroll_axis?;
        let mut recent = self.trail.iter().filter(|(at, _)| t - at <= 0.15);
        let &(t0, p0) = recent.next()?;
        let &(t1, p1) = recent.next_back()?;
        let dt = (t1 - t0) as f32;
        if dt < 0.04 || t - t1 > MOMENTUM_FRAME_GAP_S {
            return None;
        }
        // Scroll moves opposite to the hand (grab the page).
        let v = match axis {
            ScrollAxis::Vertical => (p0.1 - p1.1) / dt,
            ScrollAxis::Horizontal => (p0.0 - p1.0) / dt,
        };
        let step = s.scroll_step();
        if !v.is_finite() || v.abs() < FLICK_PX_S * s.reach_scale() || !step.is_finite() || step < 1.0 {
            return None;
        }
        Some(Momentum {
            axis,
            v: v.clamp(-step * 100.0, step * 100.0),
            accum: 0.0,
            left: MOMENTUM_MAX_TICKS,
            last: t,
            ends: t + MOMENTUM_DURATION_S,
            wrist: hand.xy(WRIST),
            index_base: hand.xy(INDEX_MCP),
            palm: hand.size(),
        })
    }

    fn stop_momentum(&mut self, e: &mut Shared) -> Vec<Action> {
        if self.momentum.take().is_some() {
            e.scroll_coasting = false;
            vec![Action::MomentumEnd]
        } else {
            vec![]
        }
    }

    fn coast(&mut self, t: f64, step: f32, e: &mut Shared) -> Vec<Action> {
        let Some(m) = self.momentum.as_mut() else { return vec![] };
        if t >= m.ends || t - m.last > MOMENTUM_FRAME_GAP_S {
            return self.stop_momentum(e);
        }
        let dt = (t - m.last).max(0.0) as f32;
        m.last = t;
        // Integrate exponential decay so the distance does not depend on the frame rate.
        let decay = (-4.0 * dt).exp();
        m.accum += m.v * (1.0 - decay) / 4.0;
        m.v *= decay;
        let ticks = ((m.accum / step) as i32).clamp(-m.left, m.left);
        m.accum -= ticks as f32 * step;
        m.left -= ticks.abs();
        let done = m.v.abs() < 150.0 || m.left == 0;
        let mut out = match (ticks, m.axis) {
            (0, _) => vec![],
            (n, ScrollAxis::Vertical) => vec![Action::MomentumScroll(0, n)],
            (n, ScrollAxis::Horizontal) => vec![Action::MomentumScroll(n, 0)],
        };
        if done {
            out.extend(self.stop_momentum(e));
        }
        out
    }

    fn end(&mut self, e: &mut Shared, out: Vec<Action>) -> Vec<Action> {
        if self.state != PinchState::Idle && e.busy != Some("search") {
            e.cursor_lock = None;
        }
        if e.busy == Some("pinch") {
            e.busy = None;
        }
        e.single_pinch = false;
        *self = Self::default();
        out
    }
}

impl Gesture for PinchClick {
    fn name(&self) -> &'static str {
        "pinch"
    }
    fn reset(&mut self) {
        *self = Self { wait_for_open: true, ..Self::default() };
    }
    fn release(&mut self, e: &mut Shared) -> Vec<Action> {
        let mut out = self.stop_momentum(e);
        if self.state == PinchState::Dragging {
            let p = e.cursor.unwrap_or(self.anchor);
            out.push(Action::Window(WindowAction::CancelSnap));
            out.push(Action::Up(p.0.round(), p.1.round()));
        }
        let out = self.end(e, out);
        self.wait_for_open = true;
        out
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let s = c.s;
        let Some(hand) = c.primary else {
            return self.release(e);
        };
        if c.hand_interrupted {
            return self.release(e);
        }
        let desk_zone = s.desk_profile(hand.side).is_some_and(|profile| {
            hand.xy(WRIST)[1] >= profile.wrist_y - DESK_ABOVE_REST_Y
        });
        let use_desk = self.desk.origin.is_some() || (self.state == PinchState::Idle && desk_zone);
        let sample = if use_desk {
            let Some(sample) = hand.desk_sample().filter(|_| !hand.is_fist()) else {
                return self.release(e);
            };
            if !self.desk.accept_sample(c.t, sample) {
                return self.release(e);
            }
            Some(sample)
        } else {
            if self.desk.contact.is_some() {
                self.wait_for_open = true;
            }
            self.desk = DeskPinch::default();
            None
        };
        if self.wait_for_open {
            if !hand.is_fist() && hand.pinch_gap() >= s.pinch_limits(hand.side).1 {
                self.wait_for_open = false;
            }
            return vec![];
        }
        let two_hand = c.pinching(c.secondary, false);
        if self.state == PinchState::Idle {
            let mut out = vec![];
            if let Some(m) = self.momentum {
                let hand_moved = dist(hand.xy(WRIST), m.wrist)
                    .max(dist(hand.xy(INDEX_MCP), m.index_base))
                    > m.palm * MOMENTUM_HAND_SLOP;
                if !s.momentum_scroll || hand_moved || hand.is_fist() || two_hand
                    || c.pinching(c.primary, false) || e.busy.is_some() || e.workspace_swiping
                {
                    out = self.stop_momentum(e);
                } else {
                    if let Some(sample) = sample.filter(|sample| sample.gap >= s.pinch_limits(hand.side).1) {
                        self.desk.observe_neutral(c.t, sample);
                    } else {
                        self.desk.disarm();
                    }
                    return self.coast(c.t, s.scroll_step(), e);
                }
            }
            let searching = hand.search_click(c.search_limits(hand.side).0);
            if two_hand || searching || e.busy.is_some() {
                self.desk.disarm();
            } else if let Some(p) = e.pointer {
                let anchor = e.cursor.unwrap_or(p);
                let contact = if let Some(sample) = sample {
                    self.desk.start(c.t, sample, s.pinch_limits(hand.side), p, anchor)
                        .map(|contact| (contact.at, contact.pointer, contact.anchor))
                } else if c.pinching(c.primary, false) {
                    Some((c.t, p, anchor))
                } else {
                    None
                };
                if let Some((at, pointer, anchor)) = contact {
                    self.state = PinchState::Pressed;
                    self.t0 = at;
                    self.start = pointer;
                    self.anchor = anchor;
                    e.cursor_lock = Some(self.anchor);
                    e.single_pinch = true;
                }
            }
            return out;
        }
        if hand.is_fist() {
            return self.release(e);
        }
        let pinched = c.pinching(c.primary, true);
        let release_at = if self.desk.origin.is_some() && !pinched {
            let Some(at) = self.desk.release_at(c.t) else { return vec![] };
            at
        } else {
            self.desk.opening_at = None;
            c.t
        };
        let held = (release_at - self.t0) * 1000.0;
        match self.state {
            PinchState::Pressed => {
                if two_hand || hand.search_click(c.search_limits(hand.side).0) {
                    return self.end(e, vec![]);
                }
                let drag_threshold = s.drag_start_px * s.reach_scale();
                let travel = self.desk_travel(c, sample).unwrap_or_else(|| self.moved(e));
                if !pinched {
                    let a = self.anchor;
                    let click = held <= s.click_max_ms && travel < drag_threshold;
                    return self.end(e, if click { vec![Action::Click(a.0.round(), a.1.round())] } else { vec![] });
                }
                if travel >= drag_threshold && held < s.scroll_hold_ms {
                    self.state = PinchState::Dragging;
                    e.busy = Some("pinch");
                    e.cursor_lock = None;
                    return vec![Action::Down(self.anchor.0.round(), self.anchor.1.round())];
                }
                if held >= s.scroll_hold_ms && travel < drag_threshold {
                    self.state = PinchState::Scrolling;
                    e.busy = Some("pinch");
                    self.scroll_ref = e.pointer.unwrap_or(self.start);
                } else if held >= 130.0 && travel < drag_threshold {
                    e.hold_feedback = Some(HoldFeedback::Scroll(progress_percent(held, s.scroll_hold_ms)));
                }
                vec![]
            }
            PinchState::Dragging => {
                if !pinched {
                    let p = e.cursor.or(e.pointer).unwrap_or(self.anchor);
                    return self.end(e, vec![Action::Up(p.0.round(), p.1.round())]);
                }
                vec![]
            }
            PinchState::Scrolling => {
                if !pinched {
                    let momentum = if s.momentum_scroll && !two_hand {
                        self.flick(release_at, s, hand).map(|m| Momentum {
                            last: c.t,
                            ends: c.t + MOMENTUM_DURATION_S,
                            ..m
                        })
                    } else {
                        None
                    };
                    self.end(e, vec![]);
                    self.momentum = momentum;
                    e.scroll_coasting = momentum.is_some();
                    return if e.scroll_coasting { vec![Action::MomentumStart] } else { vec![] };
                }
                let Some(p) = e.pointer else { return vec![] };
                self.trail.retain(|(at, _)| c.t - at <= 0.3);
                self.trail.push((c.t, p));
                self.scroll(p, s.scroll_step())
            }
            PinchState::Idle => vec![],
        }
    }
}

// ── Zone scroll (opt-in): an open palm above or below a middle band scrolls ──
#[derive(Default)]
pub struct ZoneScroll {
    accum: f32,
    last: Option<f64>,
}

/// The dead band in the middle of the picture (wrist height, 0 = top).
const ZONE_TOP: f32 = 0.38;
const ZONE_BOTTOM: f32 = 0.62;

impl Gesture for ZoneScroll {
    fn name(&self) -> &'static str {
        "zonescroll"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn release(&mut self, e: &mut Shared) -> Vec<Action> {
        if e.busy == Some("zonescroll") {
            e.busy = None;
            e.cursor_lock = None;
        }
        self.reset();
        vec![]
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let active = c.s.zone_scroll
            && c.primary.is_some_and(|h| h.is_open_palm() && h.palm_facing_camera())
            && (e.busy.is_none() || e.busy == Some("zonescroll"));
        let Some(h) = c.primary.filter(|_| active) else {
            return self.release(e);
        };
        let y = h.pts[WRIST][1];
        // 0 inside the band; up to 1 at the picture's edge. Up = scroll up (negative).
        let depth = if y < ZONE_TOP { -(ZONE_TOP - y) / ZONE_TOP } else if y > ZONE_BOTTOM { (y - ZONE_BOTTOM) / (1.0 - ZONE_BOTTOM) } else { 0.0 };
        if depth == 0.0 {
            return self.release(e);
        }
        if e.busy.is_none() {
            e.busy = Some("zonescroll");
            e.cursor_lock = e.cursor; // hold the pointer still while scrolling
        }
        let dt = self.last.map_or(0.0, |l| (c.t - l) as f32);
        self.last = Some(c.t);
        // 2 to 20 notches a second, by how far out the hand is.
        let rate = (2.0 + 18.0 * depth.abs().min(1.0)) * depth.signum();
        self.accum += rate * dt;
        let ticks = self.accum as i32;
        self.accum -= ticks as f32;
        if ticks == 0 { vec![] } else { vec![Action::Scroll(0, ticks)] }
    }
}

// ── Hold gestures: a pose held still, with a cooldown, re-armed by dropping the pose ──
pub struct Hold {
    since: Option<f64>,
    wrist: [f32; 2],
    cool_until: f64,
    armed: bool,
}

impl Hold {
    pub fn fist() -> Self {
        Self { since: None, wrist: [0.0; 2], cool_until: 0.0, armed: true }
    }
}

impl Gesture for Hold {
    fn name(&self) -> &'static str {
        "fist"
    }
    fn works_when_paused(&self) -> bool {
        true
    }
    fn reset(&mut self) {
        self.since = None;
        self.armed = false;
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        if c.hand_interrupted {
            self.since = None;
        }
        let Some(h) = c.primary.or(c.secondary).filter(|h| h.is_fist()) else {
            self.since = None;
            self.armed = true;
            return vec![];
        };
        // Pause beats everything: a fist still pauses while the Holo desk owns the hand.
        let blocked = e.busy.is_some() && e.busy != Some("holo");
        if blocked || c.t < self.cool_until || !self.armed {
            self.since = None;
            return vec![];
        }
        let w = h.xy(WRIST);
        if self.since.is_some() && dist(w, self.wrist) / h.size() > 0.25 {
            self.since = None;
        }
        let Some(since) = self.since else {
            self.since = Some(c.t);
            self.wrist = w;
            return vec![];
        };
        let held = (c.t - since) * 1000.0;
        if held >= c.s.fist_hold_ms {
            self.since = None;
            self.armed = false;
            self.cool_until = c.t + c.s.cooldown_ms / 1000.0;
            return vec![if e.paused { Action::Resume } else { Action::Pause }];
        }
        let progress = progress_percent(held, c.s.fist_hold_ms);
        e.hold_feedback = Some(if e.paused { HoldFeedback::Resume(progress) } else { HoldFeedback::Pause(progress) });
        vec![]
    }
}

// ── Two-hand zoom ──────────────────────────────────────────────────────
#[derive(Default)]
pub struct TwoHandZoom {
    reference: Option<f32>,
}

fn pinch_point(h: &Hand) -> [f32; 2] {
    let (a, b) = (h.xy(THUMB_TIP), h.xy(INDEX_TIP));
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

impl Gesture for TwoHandZoom {
    fn name(&self) -> &'static str {
        "zoom"
    }
    fn reset(&mut self) {
        self.reference = None;
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let was = self.reference.is_some();
        let (Some(a), Some(b)) = (c.primary, c.secondary) else {
            if e.busy == Some("zoom") {
                e.busy = None;
            }
            self.reset();
            return vec![];
        };
        if !(c.pinching(Some(a), was) && c.pinching(Some(b), was)) {
            if e.busy == Some("zoom") {
                e.busy = None;
            }
            self.reset();
            return vec![];
        }
        if !(e.busy.is_none() || e.busy == Some("zoom")) {
            return vec![];
        }
        e.busy = Some("zoom");
        let d = dist(pinch_point(a), pinch_point(b));
        let Some(r) = self.reference else {
            self.reference = Some(d);
            return vec![];
        };
        let step = c.s.zoom_step;
        if d > r * (1.0 + step) {
            self.reference = Some(d);
            return vec![Action::Keys(c.s.zoom_in_keys.clone(), "zoom in")];
        }
        if d < r * (1.0 - step) {
            self.reference = Some(d);
            return vec![Action::Keys(c.s.zoom_out_keys.clone(), "zoom out")];
        }
        vec![]
    }
}

// ── Thumb swipe ────────────────────────────────────────────────────────
#[derive(Default)]
pub struct ThumbSwipe {
    trail: Vec<(f64, f32)>,
    cool_until: f64,
}

impl Gesture for ThumbSwipe {
    fn name(&self) -> &'static str {
        "swipe"
    }
    fn reset(&mut self) {
        self.trail.clear();
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(h) = c.primary.filter(|h| h.is_thumb_only()) else {
            self.trail.clear();
            return vec![];
        };
        if !(e.busy.is_none() || e.busy == Some("swipe")) {
            self.trail.clear();
            return vec![];
        }
        let x = h.pts[THUMB_TIP][0];
        self.trail.retain(|(t, _)| c.t - *t <= 0.35);
        self.trail.push((c.t, x));
        if c.t < self.cool_until || self.trail.len() < 3 {
            return vec![];
        }
        let (t0, x0) = self.trail[0];
        let dx = (x - x0) / h.size();
        let dt = (c.t - t0).max(1e-3) as f32;
        if dx.abs() >= c.s.swipe_min_dist && dx.abs() / dt >= c.s.swipe_min_speed {
            self.trail.clear();
            self.cool_until = c.t + c.s.cooldown_ms / 1000.0;
            return vec![if dx > 0.0 {
                Action::Keys(c.s.workspace_next_keys.clone(), "next workspace")
            } else {
                Action::Keys(c.s.workspace_prev_keys.clone(), "previous workspace")
            }];
        }
        vec![]
    }
}

// ── Direct Touch: air tap ──────────────────────────────────────────────
#[derive(Default)]
pub struct AirTap {
    base: Option<f32>,
    pressed_at: Option<f64>,
}

impl Gesture for AirTap {
    fn name(&self) -> &'static str {
        "airtap"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(h) = c.primary.filter(|h| c.s.direct_touch && e.busy.is_none() && h.fingers_out()[0]) else {
            self.reset();
            return vec![];
        };
        let d = h.index_depth();
        let Some(base) = self.base else {
            self.base = Some(d);
            return vec![];
        };
        match self.pressed_at {
            None => {
                if d - base >= c.s.air_tap_depth {
                    self.pressed_at = Some(c.t);
                    e.cursor_lock = e.cursor;
                } else {
                    self.base = Some(base * 0.8 + d * 0.2);
                }
                vec![]
            }
            Some(at) => {
                if d - base < c.s.air_tap_depth * 0.5 {
                    let quick = (c.t - at) * 1000.0 <= c.s.air_tap_max_ms;
                    let spot = e.cursor_lock.or(e.cursor);
                    e.cursor_lock = None;
                    self.pressed_at = None;
                    return match (quick, spot) {
                        (true, Some(p)) => vec![Action::Click(p.0.round(), p.1.round())],
                        _ => vec![],
                    };
                }
                if (c.t - at) * 1000.0 > c.s.air_tap_max_ms {
                    e.cursor_lock = None;
                    self.pressed_at = None;
                    self.base = Some(d);
                }
                vec![]
            }
        }
    }
}

// ── Calibration ────────────────────────────────────────────────────────
#[derive(Default)]
pub struct Calibrate {
    corners: Vec<[f32; 2]>,
    was_pinching: bool,
}

impl Gesture for Calibrate {
    fn name(&self) -> &'static str {
        "calibrate"
    }
    fn works_when_paused(&self) -> bool {
        true
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(h) = c.primary.filter(|_| e.calibrating) else { return vec![] };
        let pinching = c.pinching(Some(h), self.was_pinching);
        let mut out = vec![];
        if pinching && !self.was_pinching {
            self.corners.push(h.xy(INDEX_TIP));
            if self.corners.len() == 1 {
                out.push(Action::Info("Now point at the BOTTOM-RIGHT corner and pinch".into()));
            } else {
                let ([x0, y0], [x1, y1]) = (self.corners[0], self.corners[1]);
                if x1 - x0 > 0.1 && y1 - y0 > 0.1 {
                    out.push(Action::Calibrated([x0, y0, x1, y1]));
                } else {
                    out.push(Action::Info("Corners too close; calibration not changed".into()));
                }
                e.calibrating = false;
                self.corners.clear();
            }
        }
        self.was_pinching = pinching;
        out
    }
}

// ── Two-finger pinch: tap for Smart Search, slide to manage windows ──
const WINDOW_START_PX: f32 = 28.0;
const WINDOW_START_PX_PER_S: f32 = 180.0;
pub const MINIMIZE_COMMIT_PX: f32 = 64.0;
const LOW_HAND_Y: f32 = 0.625;

fn desk_boundary(settings: &Settings, hand: &Hand) -> f32 {
    settings.desk_profile(hand.side)
        .map_or(LOW_HAND_Y, |profile| (profile.wrist_y - 0.08).clamp(0.48, 0.76))
}

fn media_boundary(desk: f32) -> f32 {
    (desk - 0.05).min(0.60)
}

enum PinchIntent {
    Tap,
    Moved,
    Window(WindowGesture),
    Volume { origin_y: f32, step: f32, level: i32 },
    Rejected,
}

struct TwoFingerPinch {
    since: f64,
    origin: [f32; 2],
    wrist_start: f32,
    last: ([f32; 2], f64),
    intent: PinchIntent,
}

impl TwoFingerPinch {
    fn update(&mut self, c: &Ctx, wrist: [f32; 2], wrist_y: f32, palm_size: f32, desk_boundary: f32) -> Vec<Action> {
        let [dx, dy] = self.delta(wrist);
        let (last, last_at) = self.last;
        let speed = dist(last, wrist) / (c.t - last_at).max(0.001) as f32;
        self.last = (wrist, c.t);

        if matches!(self.intent, PinchIntent::Tap | PinchIntent::Moved) && dx.hypot(dy) >= WINDOW_START_PX {
            self.intent = PinchIntent::Moved;
            if speed >= WINDOW_START_PX_PER_S {
                let vertical = dx.abs() <= dy.abs() * AXIS_SLOPE;
                let high_boundary = media_boundary(desk_boundary);
                let high = self.wrist_start <= high_boundary && wrist_y <= high_boundary;
                let low = self.wrist_start >= desk_boundary && wrist_y >= desk_boundary;
                self.intent = if high && vertical && c.s.volume_gesture {
                    PinchIntent::Volume { origin_y: wrist_y, step: (palm_size * 0.18).clamp(0.012, 0.05), level: 0 }
                } else if low && dy.abs() <= dx.abs() * AXIS_SLOPE {
                    PinchIntent::Window(WindowGesture::Switch)
                } else if low && vertical && dy > 0.0 {
                    PinchIntent::Window(WindowGesture::Minimize)
                } else if vertical && !high && !low {
                    return self.reject("Start with your wrist clearly high or low");
                } else {
                    PinchIntent::Rejected
                };
            }
        }

        match self.intent {
            PinchIntent::Window(WindowGesture::Switch) => vec![Action::Window(WindowAction::Preview(WindowGesture::Switch, dx))],
            PinchIntent::Window(WindowGesture::Minimize) => vec![Action::Window(WindowAction::Preview(WindowGesture::Minimize, dy.max(0.0)))],
            PinchIntent::Volume { origin_y, step, ref mut level } => {
                let position = ((origin_y - wrist_y) / step).clamp(-40.0, 40.0);
                // Require a full step in the opposite direction before reversing.
                *level += (position - *level as f32) as i32;
                vec![Action::Window(WindowAction::Volume(*level))]
            }
            _ => vec![],
        }
    }

    fn reject(&mut self, reason: &'static str) -> Vec<Action> {
        self.intent = PinchIntent::Rejected;
        vec![Action::Window(WindowAction::Hint(reason))]
    }

    fn delta(&self, wrist: [f32; 2]) -> [f32; 2] {
        [wrist[0] - self.origin[0], wrist[1] - self.origin[1]]
    }
}

#[derive(Default)]
pub struct SearchClick {
    pinch: Option<TwoFingerPinch>,
    wait_for_open: bool,
    cool_until: f64,
}

impl SearchClick {
    fn wrist(c: &Ctx, h: &Hand) -> [f32; 2] {
        let [x, y] = h.xy(WRIST);
        let [x0, y0, x1, y1] = c.s.calibration;
        // Use cursor gain without its screen-edge clamp. A wrist near the edge can still move.
        [
            x * c.screen.0 * c.s.sensitivity / (x1 - x0).max(0.001),
            y * c.screen.1 * c.s.sensitivity / (y1 - y0).max(0.001),
        ]
    }

    fn end(e: &mut Shared) {
        if e.busy == Some("search") {
            e.busy = None;
            e.cursor_lock = None;
        }
    }
}

impl Gesture for SearchClick {
    fn name(&self) -> &'static str {
        "search"
    }
    fn reset(&mut self) {
        self.pinch = None;
        self.wait_for_open = true;
    }
    fn release(&mut self, e: &mut Shared) -> Vec<Action> {
        let preview = self.pinch.take().is_some_and(|p| matches!(p.intent, PinchIntent::Window(_) | PinchIntent::Volume { .. } | PinchIntent::Rejected));
        self.wait_for_open = true;
        Self::end(e);
        if preview {
            vec![Action::Window(WindowAction::Cancel)]
        } else {
            vec![]
        }
    }
    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(h) = c.primary else {
            return self.release(e);
        };
        let wrist = Self::wrist(c, h);
        if c.hand_interrupted || !wrist.iter().all(|v| v.is_finite()) {
            return self.release(e);
        }

        let (search_on, search_off) = c.search_limits(h.side);
        if self.wait_for_open {
            // Ignore a half-released two-finger pose so it cannot begin a mouse pinch.
            if !h.search_click(search_off) && h.pinch_gap() >= c.s.pinch_limits(h.side).1 {
                self.wait_for_open = false;
                Self::end(e);
            } else if e.busy.is_none() {
                e.busy = Some("search");
            }
            return vec![];
        }

        let Some(pinch) = self.pinch.as_mut() else {
            if e.busy.is_none() && h.search_click(search_on) {
                self.pinch = Some(TwoFingerPinch {
                    since: c.t,
                    origin: wrist,
                    wrist_start: h.xy(WRIST)[1],
                    last: (wrist, c.t),
                    intent: PinchIntent::Tap,
                });
                e.busy = Some("search");
                e.cursor_lock = e.cursor.or(e.pointer);
            }
            return vec![];
        };
        if h.search_click(search_off) {
            let boundary = desk_boundary(c.s, h);
            return pinch.update(c, wrist, h.xy(WRIST)[1], h.size(), boundary);
        }

        // Commit the position previewed while the fingers still touched.
        let [dx, dy] = pinch.delta(pinch.last.0);
        let release_travel = dist(wrist, pinch.origin);
        let held = (c.t - pinch.since) * 1000.0;
        let out = match pinch.intent {
            PinchIntent::Volume { .. } => vec![Action::Window(WindowAction::VolumeEnd)],
            // A fist is not an opening of the pinch and must never commit a window gesture.
            PinchIntent::Window(_) if h.is_fist() => vec![Action::Window(WindowAction::Cancel)],
            PinchIntent::Window(WindowGesture::Switch) => vec![Action::Window(WindowAction::Finish(Some(dx)))],
            PinchIntent::Window(WindowGesture::Minimize) => {
                vec![Action::Window(WindowAction::Finish((dy.round() >= MINIMIZE_COMMIT_PX).then_some(dy)))]
            }
            PinchIntent::Tap if release_travel < WINDOW_START_PX
                && (80.0..=c.s.click_max_ms).contains(&held) && c.t >= self.cool_until && !h.is_fist() =>
            {
                self.cool_until = c.t + c.s.cooldown_ms / 1000.0;
                vec![Action::Run(c.s.launcher_command.clone(), "Smart Search")]
            }
            _ => vec![],
        };
        self.pinch = None;
        self.wait_for_open = !h.is_fist() && h.pinch_gap() < c.s.pinch_limits(h.side).1;
        if !self.wait_for_open {
            Self::end(e);
        }
        out
    }
}

// Media poses share one cooldown and consume neither the window nor the mouse pose.
#[derive(Clone, Copy, PartialEq)]
enum MediaPose {
    Palm,
    Index,
}

struct MediaCandidate {
    pose: MediaPose,
    since: f64,
    origin: [f32; 2],
}

#[derive(Default)]
struct MediaGestures {
    candidate: Option<MediaCandidate>,
    wait_for_neutral: bool,
    next_allowed: f64,
    progress: Option<u8>,
}

impl MediaGestures {
    const COOLDOWN_S: f64 = 0.9;
    const PALM_HOLD_S: f64 = 1.0;
    const SWIPE_WINDOW_S: f64 = 0.34;

    fn clear_progress(&mut self) -> Vec<Action> {
        if self.progress.take().is_some() {
            vec![Action::Window(WindowAction::MediaHoldEnd)]
        } else {
            vec![]
        }
    }

    fn trigger(&mut self, t: f64, command: MediaCommand) -> Vec<Action> {
        self.candidate = None;
        self.wait_for_neutral = true;
        self.next_allowed = t + Self::COOLDOWN_S;
        let mut actions = self.clear_progress();
        actions.push(Action::Window(WindowAction::Media(command)));
        actions
    }
}

impl Gesture for MediaGestures {
    fn name(&self) -> &'static str {
        "media"
    }

    fn reset(&mut self) {
        self.candidate = None;
        self.progress = None;
        self.wait_for_neutral = true;
    }

    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        let Some(hand) = c.primary.filter(|_| c.s.media_gestures && !c.hand_interrupted && e.busy.is_none()) else {
            self.candidate = None;
            self.wait_for_neutral = true;
            return self.clear_progress();
        };
        if hand.xy(WRIST)[1] > media_boundary(desk_boundary(c.s, hand)) {
            self.candidate = None;
            self.wait_for_neutral = false;
            return self.clear_progress();
        }

        let pose = if hand.is_open_palm() && hand.palm_facing_camera() {
            MediaPose::Palm
        } else if hand.fingers_out() == [true, false, false, false]
            && hand.pinch_gap() >= c.s.pinch_limits(hand.side).1
        {
            MediaPose::Index
        } else {
            self.candidate = None;
            self.wait_for_neutral = false;
            return self.clear_progress();
        };
        if self.wait_for_neutral || c.t < self.next_allowed {
            return vec![];
        }

        let point = hand.xy(if pose == MediaPose::Palm { WRIST } else { INDEX_TIP });
        if self.candidate.as_ref().is_some_and(|old| old.pose != pose) {
            self.candidate = None;
            self.wait_for_neutral = true;
            return self.clear_progress();
        }
        let candidate = self.candidate.get_or_insert(MediaCandidate { pose, since: c.t, origin: point });
        let dx = (point[0] - candidate.origin[0]) / hand.size();
        let dy = (point[1] - candidate.origin[1]) / hand.size();
        let elapsed = c.t - candidate.since;

        match pose {
            MediaPose::Palm => {
                if dx.hypot(dy) > 0.22 {
                    candidate.since = c.t;
                    candidate.origin = point;
                    return self.clear_progress();
                }
                if elapsed >= Self::PALM_HOLD_S {
                    return self.trigger(c.t, MediaCommand::PlayPause);
                }
                let progress = (elapsed / Self::PALM_HOLD_S * 100.0) as u8;
                if self.progress.replace(progress) == Some(progress) {
                    vec![]
                } else {
                    vec![Action::Window(WindowAction::MediaHold(progress))]
                }
            }
            MediaPose::Index => {
                if dx.abs() >= 0.55 && dy.abs() <= dx.abs() * AXIS_SLOPE
                    && elapsed <= Self::SWIPE_WINDOW_S && dx.abs() >= 2.2 * elapsed as f32
                {
                    let command = if dx > 0.0 { MediaCommand::Next } else { MediaCommand::Previous };
                    return self.trigger(c.t, command);
                }
                if elapsed > Self::SWIPE_WINDOW_S || dy.abs() > 0.30 {
                    candidate.since = c.t;
                    candidate.origin = point;
                }
                vec![]
            }
        }
    }
}

// Match a low, three-finger pose and then a short horizontal wrist movement.
#[derive(Default)]
struct WorkspaceSwipe {
    candidate: Option<(f64, DeskHand)>,
    last_sample: Option<(f64, DeskHand)>,
    wait_for_neutral: bool,
    cooldown_until: f64,
}

impl Gesture for WorkspaceSwipe {
    fn name(&self) -> &'static str {
        "workspace-swipe"
    }

    fn reset(&mut self) {
        self.candidate = None;
        self.last_sample = None;
        self.wait_for_neutral = true;
    }

    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        e.workspace_swiping = false;
        let Some(hand) = c.primary.filter(|_| {
            c.s.three_finger_workspace && !c.hand_interrupted && e.busy.is_none() && !e.single_pinch
        }) else {
            self.reset();
            return vec![];
        };
        let three_fingers = hand.fingers_out() == [true, true, true, false];
        let open = hand.pinch_gap() >= c.s.pinch_limits(hand.side).1;
        if !three_fingers || !open {
            self.candidate = None;
            self.last_sample = None;
            self.wait_for_neutral = !(open && !three_fingers && !hand.is_fist());
            return vec![];
        }
        let Some(pose) = hand.desk_sample().filter(|pose| pose.wrist[1] >= desk_boundary(c.s, hand)) else {
            self.reset();
            return vec![];
        };
        if self.wait_for_neutral || c.t < self.cooldown_until {
            return vec![];
        }
        if self.last_sample.replace((c.t, pose)).is_some_and(|(at, previous)| {
            let dt = c.t - at;
            dt > DESK_SAMPLE_GAP_S || !previous.scale_matches(pose)
                || previous.travel(pose) > 0.30 + 16.0 * dt as f32
        }) {
            self.reset();
            return vec![];
        }

        let (began, origin) = *self.candidate.get_or_insert((c.t, pose));
        let elapsed = c.t - began;
        let dx = (pose.wrist[0] - origin.wrist[0]) / origin.size;
        let dy = (pose.wrist[1] - origin.wrist[1]) / origin.size;
        if dy.abs() > 0.25 && dy.abs() > dx.abs() * AXIS_SLOPE {
            self.reset();
            return vec![];
        }
        if elapsed > 0.36 {
            if dx.hypot(dy) <= 0.12 {
                self.candidate = Some((c.t, pose));
            } else {
                self.reset();
                return vec![];
            }
        }
        e.workspace_swiping = true;
        let reach = c.s.reach_scale();
        if elapsed >= 0.055 && dx.abs() >= 0.46 * reach && dx.abs() >= 1.8 * reach * elapsed as f32
            && dy.abs() <= dx.abs() * AXIS_SLOPE
        {
            self.reset();
            self.cooldown_until = c.t + 0.7;
            let direction = if dx < 0.0 { WorkspaceDirection::Previous } else { WorkspaceDirection::Next };
            return vec![Action::Window(WindowAction::Workspace(direction))];
        }
        vec![]
    }
}

pub fn default_gestures(s: &Settings) -> Vec<Box<dyn Gesture>> {
    vec![
        Box::new(Calibrate::default()),
        Box::new(WorkspaceSwipe { wait_for_neutral: true, ..Default::default() }),
        Box::new(Cursor::new(s)),
        Box::new(Hold::fist()),
        Box::new(TwoHandZoom::default()),
        Box::new(crate::holo::Holo::default()),
        Box::new(ZoneScroll::default()),
        Box::new(crate::custom::CustomGesture::default()),
        Box::new(crate::poses::FreePoses::default()),
        Box::new(SearchClick::default()),
        Box::new(PinchClick::default()),
        Box::new(AirTap::default()),
        Box::new(MediaGestures { wait_for_neutral: true, ..Default::default() }),
        Box::new(ThumbSwipe::default()),
    ]
}

/// Which rebindable key a gesture's action stands for, if any. Matching the gesture's name too
/// means only the built-in gesture is remapped: a learned gesture or a remapped action that runs
/// the same command is left alone, and nothing is remapped twice.
fn bind_key(gesture: &str, a: &Action) -> Option<&'static str> {
    use MediaCommand as M;
    use WorkspaceDirection as W;
    Some(match (gesture, a) {
        ("search", Action::Run(_, "Smart Search")) => "search",
        ("swipe", Action::Keys(_, "next workspace")) => "swipe-right",
        ("swipe", Action::Keys(_, "previous workspace")) => "swipe-left",
        ("workspace-swipe", Action::Window(WindowAction::Workspace(W::Next))) => "workspace-swipe-right",
        ("workspace-swipe", Action::Window(WindowAction::Workspace(W::Previous))) => "workspace-swipe-left",
        ("media", Action::Window(WindowAction::Media(M::PlayPause))) => "media-play-pause",
        ("media", Action::Window(WindowAction::Media(M::Next))) => "media-next",
        ("media", Action::Window(WindowAction::Media(M::Previous))) => "media-previous",
        ("zoom", Action::Keys(_, "zoom in")) => "zoom-in",
        ("zoom", Action::Keys(_, "zoom out")) => "zoom-out",
        _ => return None,
    })
}

/// The action an allow-listed id stands for. None = do nothing.
pub fn bound_action(id: &str, s: &Settings) -> Option<Action> {
    Some(match id {
        "search" => Action::Run(s.launcher_command.clone(), "Smart Search"),
        "workspace-next" => Action::Keys(s.workspace_next_keys.clone(), "next workspace"),
        "workspace-prev" => Action::Keys(s.workspace_prev_keys.clone(), "previous workspace"),
        "show-desktop" => Action::Keys("ctrl+alt+d".into(), "show desktop"),
        "play-pause" => Action::Window(WindowAction::Media(MediaCommand::PlayPause)),
        "next-track" => Action::Window(WindowAction::Media(MediaCommand::Next)),
        "previous-track" => Action::Window(WindowAction::Media(MediaCommand::Previous)),
        "zoom-in" => Action::Keys(s.zoom_in_keys.clone(), "zoom in"),
        "zoom-out" => Action::Keys(s.zoom_out_keys.clone(), "zoom out"),
        _ => return None,
    })
}

/// What `key` does right now: the focused app's override if it has one, else the global binding.
/// None or "default" = the built-in gesture. Ids that are not allowed for the key are ignored.
pub fn effective_binding<'a>(s: &'a Settings, app: Option<&str>, key: &str) -> Option<&'a str> {
    let allowed = |id: &&String| crate::config::action_allowed(key, id);
    app.and_then(|class| s.app_profiles.get(class))
        .and_then(|profile| profile.get(key).filter(allowed))
        .or_else(|| s.bindings.get(key).filter(allowed))
        .map(String::as_str)
}

/// Apply the user's remapping to one action. Unmapped and non-rebindable actions pass through.
fn rebind(gesture: &str, a: Action, s: &Settings, app: Option<&str>) -> Option<Action> {
    let Some(key) = bind_key(gesture, &a) else { return Some(a) };
    match effective_binding(s, app, key) {
        None | Some("default") => Some(a),
        Some(id) => bound_action(id, s),
    }
}

pub struct Engine {
    pub settings: Settings,
    pub screen: (f32, f32),
    pub gestures: Vec<Box<dyn Gesture>>,
    pub sh: Shared,
    last_hand: Option<(Side, f64)>,
    handoff: Option<(InputOwner, f64)>,
    no_hand_since: Option<f64>,
    /// Set when the idle auto-pause fired; vhand then turns the Mac camera off.
    idle_paused: bool,
    raised_since: Option<f64>,
    fatigue_warned: bool,
    /// The focused app's WM_CLASS (see config::app_class), if it is known.
    focused_app: Option<String>,
    /// After a profile change, nothing runs until the hand is open again or out of view.
    profile_settle: bool,
    /// Why the last unfinished gesture was canceled, until main reads it.
    cancel: Option<&'static str>,
}

/// Wrist above this (0 = top of the picture) counts as a raised arm for the fatigue guard.
pub const RAISED_WRIST_Y: f32 = 0.45;

impl Engine {
    pub fn new(settings: Settings, screen: (f32, f32)) -> Self {
        let gestures = default_gestures(&settings);
        let paused = !settings.start_active;
        Self {
            settings,
            screen,
            gestures,
            sh: Shared { paused, ..Default::default() },
            last_hand: None,
            handoff: None,
            no_hand_since: None,
            idle_paused: false,
            raised_since: None,
            fatigue_warned: false,
            focused_app: None,
            profile_settle: false,
            cancel: None,
        }
    }

    fn pick<'a>(&self, hands: &'a [Hand]) -> (Option<&'a Hand>, Option<&'a Hand>) {
        let want = match self.settings.preferred_hand() {
            "right" => Some(Side::Right),
            "left" => Some(Side::Left),
            _ => None,
        };
        if self.settings.one_hand {
            let primary = match want {
                Some(side) => hands.iter().find(|hand| hand.side == side),
                None => self.last_hand.and_then(|(side, _)| hands.iter().find(|hand| hand.side == side))
                    .or_else(|| hands.first()),
            };
            return (primary, None);
        }
        let mut primary = want.and_then(|w| hands.iter().find(|h| h.side == w));
        if primary.is_none() && (want.is_none() || hands.len() == 1) {
            primary = hands.first();
        }
        let secondary = hands.iter().find(|h| primary.map_or(true, |p| !std::ptr::eq(*h, p)));
        (primary, secondary)
    }

    /// Reset the recognizers without moving the cursor or dispatching gesture actions.
    pub fn physical_input(&mut self, owner: InputOwner, t: f64) -> bool {
        if self.sh.paused || self.sh.calibrating {
            return false;
        }
        let began = self.handoff.is_none();
        self.handoff = Some((owner, t + INPUT_QUIET_S));
        if began && self.in_progress() {
            self.cancel = Some(match owner { InputOwner::Keyboard => "keyboard", InputOwner::Pointer => "mouse" });
        }
        if began {
            for gesture in &mut self.gestures {
                gesture.reset();
            }
            self.sh.snap.clear();
            self.last_hand = None;
            self.sh.pointer = None;
            self.sh.scroll_coasting = false;
            self.sh.single_pinch = false;
            self.sh.workspace_swiping = false;
            self.sh.busy = None;
            self.sh.cursor_lock = None;
        }
        began
    }

    pub fn input_owner(&self) -> Option<InputOwner> {
        if self.sh.paused || self.sh.calibrating {
            return None;
        }
        self.handoff.map(|(owner, _)| owner)
    }

    pub fn resume_after_input(
        &mut self,
        t: f64,
        hands: &[Hand],
        pointer_down: bool,
        pointer_position: impl FnOnce() -> Option<(f32, f32)>,
    ) {
        let Some((_, until)) = self.handoff else { return };
        if self.sh.paused || self.sh.calibrating || pointer_down || t < until {
            return;
        }
        let (primary, _) = self.pick(hands);
        let neutral = primary.is_some_and(|h| !h.is_fist() && h.pinch_gap() >= self.settings.pinch_limits(h.side).1);
        if neutral {
            self.handoff = None;
            self.sh.cursor = pointer_position().or(self.sh.cursor);
        }
    }

    pub fn cancel_scroll_momentum(&mut self) {
        if self.sh.scroll_coasting {
            self.sh.scroll_coasting = false;
            if let Some(pinch) = self.gestures.iter_mut().find(|g| g.name() == "pinch") {
                pinch.reset();
            }
        }
    }

    pub fn step(&mut self, t: f64, hands: &[Hand]) -> Vec<Action> {
        self.sh.hold_feedback = None;
        if self.input_owner().is_some() {
            return vec![];
        }
        let (primary, secondary) = self.pick(hands);
        if self.profile_settle {
            // A gesture begun in the last app must not finish in this one: wait for an open hand.
            let neutral = primary.map_or(true, |h| !h.is_fist() && h.pinch_gap() >= self.settings.pinch_limits(h.side).1);
            if !neutral {
                return vec![];
            }
            self.profile_settle = false;
        }
        let hand_interrupted = primary.zip(self.last_hand).is_some_and(|(hand, (side, at))| {
            hand.side != side || t - at > TRACKING_GAP_S
        });
        if self.in_progress() {
            match (primary, self.last_hand) {
                (None, _) => self.cancel = Some("tracking-lost"),
                (Some(hand), Some((side, _))) if hand.side != side => self.cancel = Some("hand-changed"),
                (Some(_), Some(_)) if hand_interrupted => self.cancel = Some("tracking-lost"),
                _ => {}
            }
        }
        let reason_before = self.cancel;
        self.last_hand = primary.map(|hand| (hand.side, t));
        let rest = self.rest_checks(t, primary);
        let ctx = Ctx {
            t, s: &self.settings, screen: self.screen, primary, secondary, hand_interrupted,
        };
        let was_coasting = self.sh.scroll_coasting;
        let app = self.profile_app().map(str::to_owned);
        let mut actions = rest;
        for g in self.gestures.iter_mut() {
            if self.sh.calibrating && !matches!(g.name(), "calibrate" | "cursor") {
                continue;
            }
            if crate::config::SWITCHABLE.contains(&g.name()) && self.settings.disabled_gestures.iter().any(|d| d == g.name()) {
                continue;
            }
            if self.sh.paused && !g.works_when_paused() {
                continue;
            }
            let produced = g.update(&ctx, &mut self.sh);
            let name = g.name();
            actions.extend(produced.into_iter().filter_map(|a| rebind(name, a, &self.settings, app.as_deref())));
        }
        // A window preview canceled for no reason above was canceled by a fist.
        if reason_before.is_none() && actions.iter().any(|a| matches!(a, Action::Window(WindowAction::Cancel))) {
            self.cancel = Some("fist");
        }
        // A new gesture takes priority over wheel ticks produced in the same frame.
        if (was_coasting || self.sh.scroll_coasting) && actions.iter().any(|a| {
            !matches!(a, Action::Info(_) | Action::MomentumStart | Action::MomentumScroll(..) | Action::MomentumEnd)
        }) {
            self.cancel_scroll_momentum();
            actions.retain(|a| !matches!(a, Action::MomentumStart | Action::MomentumScroll(..) | Action::MomentumEnd));
            actions.insert(0, Action::MomentumEnd);
        }
        let mut out = vec![];
        for a in actions {
            match &a {
                Action::Pause => {
                    out.extend(self.release_all());
                    self.set_paused(true);
                }
                Action::Resume => self.set_paused(false),
                Action::Calibrated(cal) => self.settings.calibration = *cal,
                _ => {}
            }
            out.push(a);
        }
        out
    }

    /// Rest rules: pause after a long time with no hand (the camera is still on, so say so), and
    /// suggest lowering the arm once after it has been raised for a long time.
    fn rest_checks(&mut self, t: f64, primary: Option<&Hand>) -> Vec<Action> {
        let mut out = vec![];
        match primary {
            None => {
                let since = *self.no_hand_since.get_or_insert(t);
                if !self.sh.paused && !self.sh.calibrating && t - since >= self.settings.idle_pause_s {
                    out.push(Action::Pause);
                    out.push(Action::Info("Paused: no hand for a while, so the Mac camera is off. Press Resume in Gesture Control to continue.".into()));
                    self.idle_paused = true;
                }
                self.raised_since = None;
            }
            Some(h) => {
                self.no_hand_since = None;
                if h.pts[WRIST][1] < RAISED_WRIST_Y && !self.sh.paused {
                    let since = *self.raised_since.get_or_insert(t);
                    if !self.fatigue_warned && t - since >= self.settings.fatigue_s {
                        self.fatigue_warned = true;
                        out.push(Action::Info("Rest your arm: lower your hand to the desk, or pause.".into()));
                    }
                } else {
                    self.raised_since = None;
                    self.fatigue_warned = false;
                }
            }
        }
        out
    }

    /// Switch one gesture on or off. Returns the actions that let go of anything it was holding
    /// (a drag's mouse button), or None if that gesture may not be switched off.
    pub fn set_gesture_enabled(&mut self, name: &str, enabled: bool) -> Option<Vec<Action>> {
        if !crate::config::SWITCHABLE.contains(&name) {
            return None;
        }
        self.settings.disabled_gestures.retain(|d| d != name);
        let mut out = vec![];
        if !enabled {
            self.settings.disabled_gestures.push(name.to_string());
            for g in self.gestures.iter_mut().filter(|g| g.name() == name) {
                out.extend(g.release(&mut self.sh));
                g.reset();
            }
            self.sh.busy = None;
            self.sh.cursor_lock = None;
        }
        Some(out)
    }

    /// The hand that drives the pointer, by the user's hand setting.
    pub fn primary<'a>(&self, hands: &'a [Hand]) -> Option<&'a Hand> {
        self.pick(hands).0
    }

    /// Point a rebindable gesture at an allow-listed action. False if either name is not allowed.
    pub fn set_binding(&mut self, key: &str, action: &str) -> bool {
        if !crate::config::action_allowed(key, action) {
            return false;
        }
        if action == "default" {
            self.settings.bindings.remove(key);
        } else {
            self.settings.bindings.insert(key.to_string(), action.to_string());
        }
        true
    }

    /// The app whose profile is in use: the focused app, if it has a profile.
    pub fn profile_app(&self) -> Option<&str> {
        self.focused_app.as_deref().filter(|class| self.settings.app_profiles.get(*class).is_some_and(|p| !p.is_empty()))
    }

    /// A gesture is underway: a pinch, a hold, a drag, a preview, a swipe or coasting scroll.
    pub fn in_progress(&self) -> bool {
        self.sh.busy.is_some() || self.sh.single_pinch || self.sh.cursor_lock.is_some()
            || self.sh.workspace_swiping || self.sh.scroll_coasting
    }

    /// Waiting for an open hand after an app change.
    pub fn waiting_for_open_hand(&self) -> bool {
        self.profile_settle
    }

    /// The reason for the last cancel, once.
    /// True once after the idle auto-pause.
    pub fn take_idle_pause(&mut self) -> bool {
        std::mem::take(&mut self.idle_paused)
    }

    pub fn take_cancel(&mut self) -> Option<&'static str> {
        self.cancel.take()
    }

    pub fn focused_app(&self) -> Option<&str> {
        self.focused_app.as_deref()
    }

    /// Override one gesture for one app. `global` removes the override (the global binding
    /// applies); `default` keeps the built-in gesture in that app. None if a name is not allowed
    /// or the list is full; otherwise Some(the result of the profile check, see set_focused_app).
    pub fn set_app_binding(&mut self, class: &str, key: &str, action: &str) -> Option<Option<Vec<Action>>> {
        let class = crate::config::app_class(class)?;
        let before = self.profile_app().map(str::to_owned);
        if action == "global" {
            if !crate::config::BIND_KEYS.contains(&key) {
                return None;
            }
            if let Some(profile) = self.settings.app_profiles.get_mut(&class) {
                profile.remove(key);
                if profile.is_empty() {
                    self.settings.app_profiles.remove(&class);
                }
            }
        } else {
            if !crate::config::action_allowed(key, action) {
                return None;
            }
            if !self.settings.app_profiles.contains_key(&class)
                && self.settings.app_profiles.len() >= crate::config::MAX_APP_PROFILES
            {
                return None;
            }
            self.settings.app_profiles.entry(class).or_default().insert(key.to_string(), action.to_string());
        }
        Some(self.profile_changed(before))
    }

    /// Remove one app's profile. None if the name is not a valid class.
    pub fn clear_app_profile(&mut self, class: &str) -> Option<Option<Vec<Action>>> {
        let class = crate::config::app_class(class)?;
        let before = self.profile_app().map(str::to_owned);
        self.settings.app_profiles.remove(&class);
        Some(self.profile_changed(before))
    }

    /// Record the focused app (its raw WM_CLASS, or None). If that changes the profile in use,
    /// cancel every unfinished gesture and return Some(the actions that let go of held
    /// buttons), so a drag or swipe begun in one app never lands in the next. None = nothing to
    /// cancel (same profile, or paused, calibrating or handed off to the mouse or keyboard).
    pub fn set_focused_app(&mut self, raw_class: Option<&str>) -> Option<Vec<Action>> {
        let class = raw_class.and_then(crate::config::app_class);
        if class == self.focused_app {
            return None;
        }
        let before = self.profile_app().map(str::to_owned);
        self.focused_app = class;
        self.profile_changed(before)
    }

    fn profile_changed(&mut self, before: Option<String>) -> Option<Vec<Action>> {
        if before.as_deref() == self.profile_app() {
            return None;
        }
        // Paused, calibrating or handed off to the mouse or keyboard: gestures are already reset
        // and those states keep their own rules for coming back.
        if self.sh.paused || self.sh.calibrating || self.handoff.is_some() {
            return None;
        }
        if self.in_progress() {
            self.cancel = Some("app-changed");
        }
        let out = self.release_all();
        for gesture in &mut self.gestures {
            gesture.reset();
        }
        self.sh.pointer = None;
        self.profile_settle = true;
        Some(out)
    }

    /// Screen point under the index fingertip, using the same box as the cursor.
    pub fn set_sensitivity(&mut self, value: f32) {
        self.settings.set_pointer_sensitivity(value);
    }

    pub fn aim_xy(&self, hands: &[Hand]) -> Option<(f32, f32)> {
        let (primary, _) = self.pick(hands);
        let h = primary?;
        let [x0, y0, x1, y1] = self.settings.calibration;
        let m = |v: f32, a: f32, b: f32| {
            (0.5 + ((v - a) / (b - a).max(1e-3) - 0.5) * self.settings.pointer_gain()).clamp(0.0, 1.0)
        };
        Some((
            m(h.pts[INDEX_TIP][0], x0, x1) * (self.screen.0 - 1.0),
            m(h.pts[INDEX_TIP][1], y0, y1) * (self.screen.1 - 1.0),
        ))
    }

    /// Cancel before dispatching another frame. The desktop releases its synthetic buttons
    /// in place and drops its previews and pending work separately.
    pub fn cancel_and_pause(&mut self) {
        for gesture in &mut self.gestures {
            gesture.reset();
        }
        self.sh = Shared { paused: true, cursor: self.sh.cursor, ..Shared::default() };
        self.last_hand = None;
        self.handoff = None;
        self.profile_settle = false;
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.sh.paused = paused;
        self.sh.hold_feedback = None;
        if paused {
            self.profile_settle = false;
            self.sh.scroll_coasting = false;
            self.sh.single_pinch = false;
            self.sh.workspace_swiping = false;
            self.sh.busy = None;
            self.sh.cursor_lock = None;
            for g in self.gestures.iter_mut().filter(|g| !g.works_when_paused()) {
                g.reset();
            }
        }
    }

    pub fn release_all(&mut self) -> Vec<Action> {
        let mut out = vec![];
        for g in self.gestures.iter_mut() {
            out.extend(g.release(&mut self.sh));
        }
        self.sh.scroll_coasting = false;
        self.sh.single_pinch = false;
        self.sh.workspace_swiping = false;
        self.sh.hold_feedback = None;
        self.sh.busy = None;
        self.sh.cursor_lock = None;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Invented hands, same layout as tests/test_gestures.py.
    #[derive(Clone, Copy)]
    struct Spec {
        side: Side,
        fingers: [bool; 4],
        thumb_gap: f32,
        x: f32,
        y: f32,
        thumb_out: bool,
        tip_z: f32,
        palm_cam: bool,
    }
    impl Default for Spec {
        fn default() -> Self {
            Self { side: Side::Right, fingers: [true; 4], thumb_gap: 1.2, x: 0.5, y: 0.5, thumb_out: false, tip_z: 0.0, palm_cam: true }
        }
    }
    fn hand(s: Spec) -> Hand {
        let scale = 0.2;
        let (wx, wy) = (s.x, s.y + scale);
        let mut p = [[s.x, s.y, 0.0]; 21];
        p[0] = [wx, wy, 0.0];
        let flip = if s.palm_cam == (s.side == Side::Right) { 1.0 } else { -1.0 };
        let bases = [-0.3, -0.1, 0.1, 0.3];
        for (i, (mcp, pip, tip)) in [(5, 6, 8), (9, 10, 12), (13, 14, 16), (17, 18, 20)].iter().enumerate() {
            let bx = wx + bases[i] * scale * flip;
            p[*mcp] = [bx, wy - scale * if i == 1 { 1.0 } else { 0.95 }, 0.0];
            p[*pip] = [bx, wy - scale * 1.4, 0.0];
            p[*tip] = [bx, wy - scale * if s.fingers[i] { 2.0 } else { 1.0 }, if i == 0 { s.tip_z } else { 0.0 }];
        }
        p[7] = p[6];
        p[9] = [wx, wy - scale, 0.0];
        p[4] = if s.thumb_out { [p[5][0] - scale * flip, p[5][1], 0.0] } else { [p[8][0] + s.thumb_gap * scale, p[8][1], 0.0] };
        Hand { pts: p, side: s.side }
    }
    fn open(x: f32) -> Hand {
        hand(Spec { x, ..Default::default() })
    }
    fn pinch(x: f32, y: f32) -> Hand {
        let mut h = hand(Spec { x, y, thumb_gap: 0.05, ..Default::default() });
        // The toy hand packs the fingers together, so a one-finger pinch would look like
        // the index-and-middle search. Keep the middle finger off the thumb.
        h.pts[MIDDLE_TIP][0] -= 0.22;
        h
    }
    fn fist() -> Hand {
        hand(Spec { fingers: [false; 4], thumb_gap: 0.2, ..Default::default() })
    }

    struct Run {
        e: Engine,
        t: f64,
        acts: Vec<Action>,
    }
    impl Run {
        fn new() -> Self {
            Self { e: Engine::new(Settings { start_active: true, ..Default::default() }, (1000.0, 1000.0)), t: 0.0, acts: vec![] }
        }
        fn feed(&mut self, hands: &[Hand], n: usize) -> &mut Self {
            for _ in 0..n {
                let a = self.e.step(self.t, hands);
                self.acts.extend(a);
                self.t += 1.0 / 30.0;
            }
            self
        }
        fn count(&self, f: fn(&Action) -> bool) -> usize {
            self.acts.iter().filter(|a| f(a)).count()
        }
    }

    #[test]
    fn lower_sensitivity_moves_the_pointer_less() {
        let mut calm = Run::new();
        calm.e.set_sensitivity(0.40);
        let mut quick = Run::new();
        quick.e.set_sensitivity(1.20);
        let last_x = |r: &Run| r.acts.iter().rev().find_map(|a| match a { Action::Move(x, _) => Some(*x), _ => None });
        calm.feed(&[open(0.5)], 8).feed(&[open(0.72)], 20);
        quick.feed(&[open(0.5)], 8).feed(&[open(0.72)], 20);
        let (c, q) = (last_x(&calm).unwrap(), last_x(&quick).unwrap());
        assert!(q > c + 40.0, "quick {q} should travel farther than calm {c}");
        assert!((0.35..=1.25).contains(&calm.e.settings.sensitivity));
    }

    #[test]
    fn the_pointer_catches_up_quickly_at_the_default_setting() {
        // A slow, steady sweep (about a hand-width per two seconds): the cursor should stay close.
        let mut settled = Run::new();
        settled.feed(&[open(0.5)], 15);
        let a = settled.e.sh.cursor.expect("cursor settled").0;
        settled.feed(&[open(0.56)], 60);
        let b = settled.e.sh.cursor.expect("cursor settled").0;
        let mut r = Run::new();
        r.feed(&[open(0.5)], 15);
        for k in 1..=30 {
            r.feed(&[open(0.5 + 0.002 * k as f32)], 1);
        }
        let now = r.e.sh.cursor.expect("cursor moving").0;
        let behind = (b - now) / (b - a);
        assert!(behind < 0.25, "the cursor trails the hand by {:.0}% of a slow sweep", behind * 100.0);
    }

    #[test]
    fn a_click_does_not_pull_the_cursor_down() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 15);
        let aimed = r.e.sh.cursor.expect("cursor settled");
        let mut dipped = pinch(0.5, 0.5);
        dipped.pts[INDEX_TIP][1] += 0.1;
        dipped.pts[THUMB_TIP][1] += 0.1;
        r.feed(&[dipped], 6).feed(&[open(0.5)], 4);
        let after = r.e.sh.cursor.expect("cursor held");
        assert!((after.1 - aimed.1).abs() < 8.0, "click pulled the cursor from {} to {}", aimed.1, after.1);
        let clicks: Vec<_> = r.acts.iter().filter_map(|a| match a { Action::Click(_, y) => Some(*y), _ => None }).collect();
        assert_eq!(clicks.len(), 1);
        assert!((clicks[0] - aimed.1).abs() < 8.0, "click landed at {} instead of {}", clicks[0], aimed.1);
    }

    #[test]
    fn switched_off_gesture_never_fires_and_releases_a_drag() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 2);
        for i in 0..10 {
            r.feed(&[pinch(0.5 + i as f32 * 0.02, 0.5)], 1);
        }
        assert_eq!(r.count(|a| matches!(a, Action::Down(..))), 1);
        let released = r.e.set_gesture_enabled("pinch", false).unwrap();
        assert!(released.iter().any(|a| matches!(a, Action::Up(..))), "drag released when switched off");
        r.acts.clear();
        r.feed(&[open(0.5)], 30).feed(&[pinch(0.5, 0.5)], 4).feed(&[open(0.5)], 4);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..) | Action::Down(..))), 0);
        assert!(r.e.set_gesture_enabled("cursor", false).is_none(), "pointer can't be switched off");
        assert!(r.e.set_gesture_enabled("fist", false).is_none(), "pause can't be switched off");
        r.e.set_gesture_enabled("pinch", true).unwrap();
        r.feed(&[open(0.5)], 30).feed(&[pinch(0.5, 0.5)], 4).feed(&[open(0.5)], 4);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 1);
    }

    #[test]
    fn pauses_after_long_absence_and_warns_raised_arm_once() {
        let mut r = Run::new();
        r.e.settings.idle_pause_s = 2.0;
        r.feed(&[], 75);
        assert!(r.e.sh.paused);
        assert_eq!(r.count(|a| matches!(a, Action::Pause)), 1);
        let mut f = Run::new();
        f.e.settings.fatigue_s = 1.0;
        let high = hand(Spec { y: 0.1, ..Default::default() });
        f.feed(&[high.clone()], 90);
        assert_eq!(f.count(|a| matches!(a, Action::Info(m) if m.starts_with("Rest your arm"))), 1);
        f.feed(&[open(0.5)], 5).feed(&[high], 40);
        assert_eq!(f.count(|a| matches!(a, Action::Info(m) if m.starts_with("Rest your arm"))), 2, "warns again after resting");
    }

    /// A raised hand height (wrist above the fatigue line) whose fingertip aims inside panel 0.
    fn holo_aim_y(r: &Run) -> f32 {
        (0..=60).map(|i| i as f32 * 0.005)
            .find(|y| {
                let h = hand(Spec { x: 0.9, y: *y, ..Default::default() });
                h.pts[WRIST][1] < RAISED_WRIST_Y && r.e.aim_xy(&[h]).is_some_and(|(x, py)| (70.0..136.0).contains(&py) && x > 735.0)
            })
            .expect("a hand height that aims at the first panel")
    }

    fn holo_views(r: &Run) -> Vec<crate::holo::HoloView> {
        r.acts.iter().filter_map(|a| if let Action::Holo(v) = a { Some(v.clone()) } else { None }).collect()
    }

    #[test]
    fn holo_is_off_by_default_and_opens_with_a_raised_still_palm() {
        let raised = hand(Spec { x: 0.9, y: 0.1, ..Default::default() });
        let mut off = Run::new();
        off.feed(&[raised.clone()], 40);
        assert!(holo_views(&off).is_empty(), "off by default");
        let mut r = Run::new();
        r.e.settings.holo_mode = true;
        r.feed(&[open(0.5)], 40);
        assert!(holo_views(&r).is_empty(), "a low resting palm never opens it");
        r.feed(&[raised], 30);
        assert!(holo_views(&r).last().is_some_and(|v| v.open && v.panels.len() == 4));
    }

    #[test]
    fn holo_pinch_drags_a_panel_and_never_clicks_the_desktop() {
        let mut r = Run::new();
        r.e.settings.holo_mode = true;
        let y = holo_aim_y(&r);
        let at = |x: f32, gap: f32| hand(Spec { x, y, thumb_gap: gap, ..Default::default() });
        r.feed(&[at(0.9, 1.2)], 30);
        let before = holo_views(&r).last().unwrap().panels.clone();
        // Pinch on the panel under the pointer, then move left: the panel follows.
        r.feed(&[at(0.9, 1.2)], 20).feed(&[at(0.9, 0.05)], 3);
        for i in 0..20 {
            r.feed(&[at(0.9 - i as f32 * 0.02, 0.05)], 1);
        }
        r.feed(&[at(0.5, 1.2)], 3);
        let after = holo_views(&r).last().unwrap().panels.clone();
        assert!(before.iter().zip(&after).any(|(a, b)| b.x < a.x - 30.0), "a panel moved left");
        assert_eq!(r.count(|a| matches!(a, Action::Click(..) | Action::Down(..))), 0, "no desktop click while holo is open");
    }

    #[test]
    fn holo_quick_pinch_opens_the_panels_app() {
        let mut r = Run::new();
        r.e.settings.holo_mode = true;
        let y = holo_aim_y(&r);
        let at = |gap: f32| hand(Spec { x: 0.9, y, thumb_gap: gap, ..Default::default() });
        r.feed(&[at(1.2)], 50).feed(&[at(0.05)], 3).feed(&[at(1.2)], 3);
        assert!(r.acts.iter().any(|a| matches!(a, Action::Run(cmd, "holo panel") if cmd.last().is_some_and(|t| t == "music" || t == "clock" || t == "notes" || t == "gesture-lab"))));
    }

    #[test]
    fn holo_fist_still_pauses_and_no_hand_closes_it() {
        let mut r = Run::new();
        r.e.settings.holo_mode = true;
        r.feed(&[hand(Spec { x: 0.9, y: 0.1, ..Default::default() })], 30);
        assert!(holo_views(&r).last().unwrap().open);
        r.feed(&[hand(Spec { fingers: [false; 4], thumb_gap: 0.2, y: 0.1, ..Default::default() })], 45);
        assert!(r.e.sh.paused, "fist pause wins over the holo layer");
        assert!(!holo_views(&r).last().unwrap().open, "pausing closes it");
        let mut idle = Run::new();
        idle.e.settings.holo_mode = true;
        idle.feed(&[hand(Spec { x: 0.9, y: 0.1, ..Default::default() })], 30);
        idle.feed(&[], 30 * 31);
        assert!(!holo_views(&idle).last().unwrap().open, "30 s without a hand closes it");
    }

    #[test]
    fn remapping_uses_only_allowed_actions() {
        let mut r = Run::new();
        assert!(r.e.set_binding("swipe-right", "play-pause"));
        assert!(!r.e.set_binding("swipe-right", "rm -rf /"), "no shell commands");
        assert!(!r.e.set_binding("pinch", "search"), "clicks can't be remapped");
        for i in 0..8 {
            r.feed(&[hand(Spec { fingers: [false; 4], thumb_out: true, x: 0.3 + i as f32 * 0.04, ..Default::default() })], 1);
        }
        assert!(r.acts.iter().any(|a| matches!(a, Action::Window(WindowAction::Media(MediaCommand::PlayPause)))));
        assert!(!r.acts.iter().any(|a| matches!(a, Action::Keys(_, "next workspace"))));
        let mut n = Run::new();
        assert!(n.e.set_binding("swipe-right", "nothing"));
        for i in 0..8 {
            n.feed(&[hand(Spec { fingers: [false; 4], thumb_out: true, x: 0.3 + i as f32 * 0.04, ..Default::default() })], 1);
        }
        assert_eq!(n.count(|a| matches!(a, Action::Keys(..) | Action::Window(..))), 0, "do nothing means nothing");
        assert!(n.e.set_binding("swipe-right", "default"));
        assert!(n.e.settings.bindings.is_empty());
    }

    fn flick_scroll(r: &mut Run, speed: f32) {
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 16);
        for i in 0..6 {
            r.feed(&[pinch(0.5, 0.5 - i as f32 * speed)], 1);
        }
        r.feed(&[open(0.5)], 1);
    }

    #[test]
    fn momentum_is_opt_in_bounded_and_stops_on_a_new_pinch() {
        let ticks = |r: &Run| r.acts.iter().map(|a| match a {
            Action::Scroll(_, dy) | Action::MomentumScroll(_, dy) => *dy,
            _ => 0,
        }).sum::<i32>();
        let mut off = Run::new();
        flick_scroll(&mut off, 0.05);
        let base = ticks(&off);
        off.feed(&[open(0.5)], 30);
        assert_eq!(ticks(&off), base, "no coasting unless switched on");
        let mut on = Run::new();
        on.e.settings.momentum_scroll = true;
        flick_scroll(&mut on, 0.05);
        let at_release = ticks(&on);
        on.feed(&[open(0.5)], 60);
        let coasted = ticks(&on) - at_release;
        assert!(coasted > 0 && coasted <= MOMENTUM_MAX_TICKS, "coasts a bounded amount: {coasted}");
        let mut stop = Run::new();
        stop.e.settings.momentum_scroll = true;
        flick_scroll(&mut stop, 0.05);
        stop.feed(&[open(0.5)], 2);
        let before = ticks(&stop);
        stop.feed(&[pinch(0.5, 0.5)], 1).feed(&[pinch(0.5, 0.5)], 20);
        assert_eq!(ticks(&stop), before, "a new pinch stops the coast");
        let mut slow = Run::new();
        slow.e.settings.momentum_scroll = true;
        flick_scroll(&mut slow, 0.004);
        let s0 = ticks(&slow);
        slow.feed(&[open(0.5)], 30);
        assert_eq!(ticks(&slow), s0, "a slow scroll doesn't coast");
    }

    #[test]
    fn zone_scroll_is_opt_in_and_scrolls_by_height() {
        let palm_at = |y: f32| hand(Spec { y: y - 0.2, ..Default::default() }); // wrist = y
        let sum = |r: &Run| r.acts.iter().map(|a| if let Action::Scroll(_, dy) = a { *dy } else { 0 }).sum::<i32>();
        let mut off = Run::new();
        off.feed(&[palm_at(0.9)], 60);
        assert_eq!(sum(&off), 0);
        let mut on = Run::new();
        on.e.settings.zone_scroll = true;
        on.feed(&[palm_at(0.5)], 30);
        assert_eq!(sum(&on), 0, "the middle band is still");
        on.feed(&[palm_at(0.9)], 60);
        assert!(sum(&on) > 0, "low hand scrolls down");
        let mut up = Run::new();
        up.e.settings.zone_scroll = true;
        up.feed(&[palm_at(0.15)], 60);
        assert!(sum(&up) < 0, "high hand scrolls up");
    }

    /// A "rock" shape: index and pinky out, middle and ring curled, thumb tucked.
    fn rock(x: f32) -> Hand {
        hand(Spec { x, fingers: [true, false, false, true], thumb_gap: 0.9, ..Default::default() })
    }

    #[test]
    fn custom_gesture_learns_a_free_shape_and_refuses_system_poses() {
        use crate::custom::{Learn, LearnProgress};
        let s = Settings::default();
        let mut learn = Learn::new("play-pause", 0.0);
        let mut done = None;
        for i in 0..70 {
            if let LearnProgress::Done(p) = learn.feed(Some(&rock(0.5 + (i % 3) as f32 * 0.002)), i as f64 / 30.0, &s) {
                done = Some(p);
                break;
            }
        }
        let pose = done.expect("a free, steady shape is learned");
        assert_eq!(pose.action, "play-pause");
        let mut palm = Learn::new("play-pause", 0.0);
        let refused = (0..70).find_map(|i| match palm.feed(Some(&open(0.5)), i as f64 / 30.0, &s) {
            LearnProgress::Refused(why) => Some(why),
            _ => None,
        });
        assert!(refused.is_some_and(|w| w.contains("built-in")), "an open palm is a system pose");

        let mut r = Run::new();
        r.e.settings.custom_pose = Some(pose);
        r.feed(&[open(0.5)], 10).feed(&[rock(0.7)], 30);
        assert_eq!(r.count(|a| matches!(a, Action::Window(WindowAction::Media(MediaCommand::PlayPause)))), 1, "fires once, anywhere in view");
        r.feed(&[rock(0.7)], 30);
        assert_eq!(r.count(|a| matches!(a, Action::Window(WindowAction::Media(MediaCommand::PlayPause)))), 1, "holding doesn't repeat");
        r.feed(&[open(0.5)], 10).feed(&[rock(0.6)], 30);
        assert_eq!(r.count(|a| matches!(a, Action::Window(WindowAction::Media(MediaCommand::PlayPause)))), 2, "re-arms after the shape drops");
        r.e.set_gesture_enabled("custom", false).unwrap();
        r.feed(&[open(0.5)], 10).feed(&[rock(0.6)], 30);
        assert_eq!(r.count(|a| matches!(a, Action::Window(WindowAction::Media(MediaCommand::PlayPause)))), 2, "switchable off");
    }

    #[test]
    fn free_poses_fire_once_and_never_on_system_poses() {
        use crate::poses::classify;
        assert_eq!(classify(&hand(Spec { fingers: [true, true, false, false], thumb_gap: 1.2, ..Default::default() })), Some("peace"));
        assert_eq!(classify(&hand(Spec { fingers: [true, false, false, true], thumb_gap: 0.9, ..Default::default() })), Some("rock"));
        assert_eq!(classify(&hand(Spec { fingers: [false; 4], thumb_out: true, ..Default::default() })), Some("thumbs-up"));
        assert_eq!(classify(&open(0.5)), None, "open palm is not an app pose");
        assert_eq!(classify(&pinch(0.5, 0.5)), None, "pinch is not an app pose");
        let peace = hand(Spec { fingers: [true, true, false, false], thumb_gap: 1.2, ..Default::default() });
        let mut r = Run::new();
        r.feed(&[open(0.5)], 5).feed(&[peace.clone()], 40);
        let fired = |r: &Run| r.count(|a| matches!(a, Action::Pose(PoseFired("peace"))));
        assert_eq!(fired(&r), 1, "held peace fires once");
        r.feed(&[open(0.5)], 5).feed(&[peace.clone()], 40);
        assert_eq!(fired(&r), 2, "re-arms after dropping the pose");
        r.e.set_paused(true);
        r.feed(&[open(0.5)], 5).feed(&[peace], 40);
        assert_eq!(fired(&r), 2, "nothing while paused");
    }

    #[test]
    fn quick_pinch_clicks_once() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 4).feed(&[open(0.5)], 4);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 1);
    }

    #[test]
    fn held_pinch_does_nothing() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 30).feed(&[open(0.5)], 4);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..) | Action::Down(..))), 0);
    }

    #[test]
    fn drag_releases_when_hand_lost() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 2);
        for i in 0..10 {
            r.feed(&[pinch(0.5 + i as f32 * 0.02, 0.5)], 1);
        }
        assert_eq!(r.count(|a| matches!(a, Action::Down(..))), 1);
        r.feed(&[], 15);
        assert_eq!(r.count(|a| matches!(a, Action::Up(..))), 1);
    }

    #[test]
    fn hold_then_move_scrolls_down_when_hand_goes_up() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10).feed(&[pinch(0.5, 0.5)], 16);
        for i in 0..10 {
            r.feed(&[pinch(0.5, 0.5 - i as f32 * 0.02)], 1);
        }
        assert!(r.acts.iter().any(|a| matches!(a, Action::Scroll(_, dy) if *dy > 0)));
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 0);
    }

    #[test]
    fn fist_pauses_and_resumes_and_paused_ignores_pinch() {
        let mut r = Run::new();
        r.feed(&[fist()], 45);
        assert!(r.e.sh.paused);
        r.feed(&[open(0.5)], 5).feed(&[pinch(0.5, 0.5)], 4).feed(&[open(0.5)], 30);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 0);
        r.feed(&[fist()], 45);
        assert!(!r.e.sh.paused);
    }

    fn search_pose(x: f32) -> Hand {
        let mut h = pinch(x, 0.5);
        let thumb = h.pts[THUMB_TIP];
        h.pts[MIDDLE_TIP][0] = thumb[0];
        h.pts[MIDDLE_TIP][1] = thumb[1];
        h
    }

    #[test]
    fn resting_palm_does_not_open_search() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 100);
        assert_eq!(r.count(|a| matches!(a, Action::Run(..))), 0);
    }

    #[test]
    fn index_and_middle_click_opens_search_once_and_a_normal_pinch_does_not() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 8).feed(&[search_pose(0.5)], 4).feed(&[open(0.5)], 6);
        assert_eq!(r.count(|a| matches!(a, Action::Run(..))), 1);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 0);
        let mut held = Run::new();
        held.feed(&[open(0.5)], 8).feed(&[search_pose(0.5)], 20).feed(&[open(0.5)], 4);
        assert_eq!(held.count(|a| matches!(a, Action::Run(..))), 0, "holding is not a second search");
        let mut pinch_only = Run::new();
        pinch_only.feed(&[open(0.5)], 8).feed(&[pinch(0.5, 0.5)], 4).feed(&[open(0.5)], 4);
        assert_eq!(pinch_only.count(|a| matches!(a, Action::Run(..))), 0);
        assert_eq!(pinch_only.count(|a| matches!(a, Action::Click(..))), 1);
    }

    #[test]
    fn two_hand_spread_zooms_without_clicking() {
        let mut r = Run::new();
        let left = |x: f32, gap: f32| hand(Spec { side: Side::Left, x, thumb_gap: gap, ..Default::default() });
        r.feed(&[open(0.3), left(0.7, 1.2)], 5);
        for i in 0..10 {
            let d = i as f32 * 0.02;
            r.feed(&[pinch(0.4 - d, 0.5), left(0.6 + d, 0.05)], 1);
        }
        r.feed(&[open(0.2), left(0.8, 1.2)], 5);
        assert!(r.acts.iter().any(|a| matches!(a, Action::Keys(_, "zoom in"))));
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 0);
    }

    #[test]
    fn thumb_swipe_fast_but_not_slow() {
        let mut r = Run::new();
        for i in 0..8 {
            r.feed(&[hand(Spec { fingers: [false; 4], thumb_out: true, x: 0.3 + i as f32 * 0.04, ..Default::default() })], 1);
        }
        assert!(r.acts.iter().any(|a| matches!(a, Action::Keys(_, "next workspace"))));
        let mut s = Run::new();
        for i in 0..60 {
            s.feed(&[hand(Spec { fingers: [false; 4], thumb_out: true, x: 0.3 + i as f32 * 0.003, ..Default::default() })], 1);
        }
        assert_eq!(s.count(|a| matches!(a, Action::Keys(..))), 0);
    }

    #[test]
    fn air_tap_only_in_direct_touch() {
        let mut r = Run::new();
        r.e.settings.direct_touch = true;
        let tap = hand(Spec { tip_z: -0.12, ..Default::default() });
        r.feed(&[open(0.5)], 10).feed(&[tap.clone()], 3).feed(&[open(0.5)], 3);
        assert_eq!(r.count(|a| matches!(a, Action::Click(..))), 1);
        let mut n = Run::new();
        n.feed(&[open(0.5)], 10).feed(&[tap], 3).feed(&[open(0.5)], 3);
        assert_eq!(n.count(|a| matches!(a, Action::Click(..))), 0);
    }

    #[test]
    fn cursor_freezes_when_hand_lost() {
        let mut r = Run::new();
        r.feed(&[open(0.5)], 10);
        let n = r.acts.len();
        r.feed(&[], 10);
        assert_eq!(r.acts.len(), n);
    }

    #[test]
    fn calibration_sets_box() {
        let mut r = Run::new();
        r.e.sh.calibrating = true;
        r.feed(&[hand(Spec { x: 0.3, y: 0.3, ..Default::default() })], 3).feed(&[pinch(0.3, 0.3)], 3);
        r.feed(&[hand(Spec { x: 0.7, y: 0.6, ..Default::default() })], 3).feed(&[pinch(0.7, 0.6)], 3);
        assert!(r.acts.iter().any(|a| matches!(a, Action::Calibrated(_))));
        assert!(!r.e.sh.calibrating);
    }

    #[test]
    fn app_profile_overrides_global_only_in_that_app() {
        let mut s = Settings::default();
        s.bindings.insert("swipe-right".into(), "play-pause".into());
        let thunar = s.app_profiles.entry("thunar".into()).or_default();
        thunar.insert("swipe-right".into(), "default".into());
        thunar.insert("zoom-in".into(), "search".into()); // not allowed for zoom: ignored
        assert_eq!(effective_binding(&s, None, "swipe-right"), Some("play-pause"));
        assert_eq!(effective_binding(&s, Some("thunar"), "swipe-right"), Some("default"));
        assert_eq!(effective_binding(&s, Some("firefox-esr"), "swipe-right"), Some("play-pause"));
        assert_eq!(effective_binding(&s, Some("thunar"), "zoom-in"), None);
    }

    #[test]
    fn profile_switch_cancels_only_when_the_profile_changes() {
        let mut e = Engine::new(Settings { start_active: true, ..Default::default() }, (1920.0, 1080.0));
        assert!(e.set_focused_app(Some("Thunar")).is_none(), "no profiles: nothing to cancel");
        assert!(e.set_app_binding("thunar", "search", "nothing").unwrap().is_some(), "focused app gains a profile");
        assert_eq!(e.profile_app(), Some("thunar"));
        assert!(e.set_focused_app(Some("Firefox-esr")).is_some(), "leaving a profiled app cancels");
        assert!(e.set_focused_app(Some("xfce4-terminal")).is_none(), "global to global does not");
        assert!(e.set_app_binding("thunar", "pinch", "search").is_none(), "clicks are never remapped");
        assert!(e.set_app_binding("thunar", "search", "ctrl+w").is_none(), "no key sequences");
        assert!(e.set_app_binding("Bad Class", "search", "nothing").is_none());
        e.set_paused(true);
        assert!(e.set_focused_app(Some("thunar")).is_none(), "paused: gestures are already reset");
    }

    #[test]
    fn every_cancel_reason_has_words() {
        for reason in CANCEL_REASONS {
            assert_ne!(cancel_words(reason), "Canceled", "{reason}");
        }
    }

    #[test]
    fn takeover_names_its_reason_only_mid_gesture() {
        let mut e = Engine::new(Settings { start_active: true, ..Default::default() }, (1920.0, 1080.0));
        e.physical_input(InputOwner::Pointer, 0.0);
        assert_eq!(e.take_cancel(), None, "nothing was underway: no cancel to report");
        let mut e = Engine::new(Settings { start_active: true, ..Default::default() }, (1920.0, 1080.0));
        e.sh.busy = Some("pinch");
        e.physical_input(InputOwner::Pointer, 0.0);
        assert_eq!(e.take_cancel(), Some("mouse"));
        assert_eq!(e.take_cancel(), None, "reported once");
    }
}
