//! Phase 3 "Holo desk": floating Veynor panels you move with your hand. Off unless turned on in
//! Gesture Control.
//!
//! - Open or close: raise your hand (wrist in the upper part of the picture) and hold an open palm
//!   toward the camera, still, for 0.6 s. Lower or move the hand and it does nothing.
//! - While open, the pointer still follows your index finger. Pinch on a panel and move to drag it
//!   1:1; let go to drop it. A quick pinch without moving opens that panel's app.
//! - Panels are read-only or launch-only: anything that changes data opens the real app window.
//! - No hand for 30 s closes the layer. Fist pause and turning the mode off close it too.
//! - While open the layer owns the hand (busy = "holo"), so a pinch never also clicks the desktop.
use crate::gestures::{Action, Ctx, Gesture, Shared, RAISED_WRIST_Y};
use crate::hands::{dist, WRIST};

pub const PANEL_W: f32 = 230.0;
pub const PANEL_H: f32 = 86.0;
const OPEN_HOLD_S: f64 = 0.6;
const STILL_HAND_SIZES: f32 = 0.25;
const IDLE_CLOSE_S: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PanelKind {
    Clock,
    NowPlaying,
    QuickNote,
    Tracking,
}

impl PanelKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::NowPlaying => "Now playing",
            Self::QuickNote => "Quick note",
            Self::Tracking => "Hand tracking",
        }
    }
    /// The Veynor tool a quick pinch opens. Launch only: the panel itself changes nothing.
    pub fn opens(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::NowPlaying => "music",
            Self::QuickNote => "notes",
            Self::Tracking => "gesture-lab",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub kind: PanelKind,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HoloView {
    pub open: bool,
    pub panels: Vec<Panel>,
    pub grabbed: Option<usize>,
}

pub struct Holo {
    view: HoloView,
    palm_since: Option<(f64, [f32; 2])>,
    palm_armed: bool,
    last_seen: f64,
    press: Option<Press>,
    was_pinching: bool,
}

struct Press {
    panel: Option<usize>,
    at: f64,
    start: (f32, f32),
    offset: (f32, f32),
    dragging: bool,
}

impl Default for Holo {
    fn default() -> Self {
        Self { view: HoloView { open: false, panels: vec![], grabbed: None }, palm_since: None, palm_armed: true, last_seen: 0.0, press: None, was_pinching: false }
    }
}

impl Holo {
    /// A loose column at the right of the screen, clear of the dock. Set once, on first use.
    fn layout(&mut self, screen: (f32, f32)) {
        if !self.view.panels.is_empty() {
            return;
        }
        let x = (screen.0 - PANEL_W - 40.0).max(0.0);
        self.view.panels = [PanelKind::Clock, PanelKind::NowPlaying, PanelKind::QuickNote, PanelKind::Tracking]
            .iter()
            .enumerate()
            .map(|(i, k)| Panel { kind: *k, x, y: 60.0 + i as f32 * (PANEL_H + 18.0) })
            .collect();
    }

    fn panel_at(&self, p: (f32, f32)) -> Option<usize> {
        // Topmost (last drawn) first; a little slack makes panels easy to hit.
        self.view.panels.iter().rposition(|pan| {
            p.0 >= pan.x - 8.0 && p.0 <= pan.x + PANEL_W + 8.0 && p.1 >= pan.y - 8.0 && p.1 <= pan.y + PANEL_H + 8.0
        })
    }

    fn set_open(&mut self, open: bool, e: &mut Shared) -> Vec<Action> {
        self.view.open = open;
        self.view.grabbed = None;
        self.press = None;
        if open {
            e.busy = Some("holo");
        } else if e.busy == Some("holo") {
            e.busy = None;
        }
        vec![Action::Holo(self.view.clone())]
    }
}

impl Gesture for Holo {
    fn name(&self) -> &'static str {
        "holo"
    }

    fn reset(&mut self) {
        self.palm_since = None;
        self.press = None;
        self.was_pinching = false;
        self.view.grabbed = None;
    }

    fn release(&mut self, e: &mut Shared) -> Vec<Action> {
        if self.view.open { self.set_open(false, e) } else { vec![] }
    }

    fn update(&mut self, c: &Ctx, e: &mut Shared) -> Vec<Action> {
        if !c.s.holo_mode {
            return if self.view.open { self.set_open(false, e) } else { vec![] };
        }
        self.layout(c.screen);
        let Some(hand) = c.primary else {
            self.palm_since = None;
            self.was_pinching = false;
            if self.press.take().is_some() {
                self.view.grabbed = None;
                return vec![Action::Holo(self.view.clone())];
            }
            if self.view.open && c.t - self.last_seen >= IDLE_CLOSE_S {
                return self.set_open(false, e);
            }
            return vec![];
        };
        self.last_seen = c.t;

        // Open / close: raised, still, open palm facing the camera, held. Must be dropped to re-arm.
        let raised = hand.pts[WRIST][1] < RAISED_WRIST_Y;
        let palm = raised && hand.is_open_palm() && hand.palm_facing_camera();
        if !palm {
            self.palm_since = None;
            self.palm_armed = true;
        } else if self.palm_armed && self.press.is_none() && (self.view.open || e.busy.is_none()) {
            let w = hand.xy(WRIST);
            match self.palm_since {
                Some((_, start)) if dist(w, start) / hand.size() > STILL_HAND_SIZES => self.palm_since = Some((c.t, w)),
                Some((since, _)) if c.t - since >= OPEN_HOLD_S => {
                    self.palm_since = None;
                    self.palm_armed = false;
                    return self.set_open(!self.view.open, e);
                }
                None => self.palm_since = Some((c.t, w)),
                _ => {}
            }
        }
        if !self.view.open {
            return vec![];
        }
        e.busy = Some("holo");

        let pinching = c.pinching(Some(hand), self.was_pinching);
        let started = pinching && !self.was_pinching;
        self.was_pinching = pinching;
        let Some(p) = e.pointer else { return vec![] };
        if started {
            let panel = self.panel_at(p);
            let offset = panel.map(|i| (p.0 - self.view.panels[i].x, p.1 - self.view.panels[i].y)).unwrap_or((0.0, 0.0));
            self.press = Some(Press { panel, at: c.t, start: p, offset, dragging: false });
            return vec![];
        }
        let Some(press) = self.press.as_mut() else { return vec![] };
        if pinching {
            let Some(i) = press.panel else { return vec![] };
            if !press.dragging && dist([p.0, p.1], [press.start.0, press.start.1]) >= c.s.drag_start_px {
                press.dragging = true;
            }
            if press.dragging {
                let (mx, my) = (c.screen.0 - PANEL_W, c.screen.1 - PANEL_H);
                let pan = &mut self.view.panels[i];
                pan.x = (p.0 - press.offset.0).clamp(0.0, mx.max(0.0));
                pan.y = (p.1 - press.offset.1).clamp(0.0, my.max(0.0));
                self.view.grabbed = Some(i);
                return vec![Action::Holo(self.view.clone())];
            }
            return vec![];
        }
        // Released.
        let press = self.press.take().unwrap();
        self.view.grabbed = None;
        if press.dragging {
            return vec![Action::Holo(self.view.clone())];
        }
        if let Some(i) = press.panel {
            if (c.t - press.at) * 1000.0 <= c.s.click_max_ms {
                let tool = self.view.panels[i].kind.opens();
                let mut cmd = c.s.launcher_command.clone();
                if let Some(last) = cmd.last_mut() {
                    *last = tool.to_string();
                }
                return vec![Action::Run(cmd, "holo panel")];
            }
        }
        vec![]
    }
}
