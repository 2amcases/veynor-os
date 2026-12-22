//! Target snapping: a restrained pull toward a nearby button or link.
//!
//! Pure logic, so it is testable. The control positions come from atspi_targets.rs (Linux).
//! The pointer is never moved more than `ENTER_PX` onto a target, and only to the nearest
//! point inside it (not its center), so the pull feels small. Once snapped, it holds until the
//! hand moves `EXIT_PX` away, then lets go. A pinch clicks where the cursor was, so a snapped
//! cursor means the click lands on the target.

/// A control's bounds in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Distance from a point to the rectangle (0 inside).
    pub fn distance(&self, p: (f32, f32)) -> f32 {
        let dx = (self.x - p.0).max(p.0 - (self.x + self.w)).max(0.0);
        let dy = (self.y - p.1).max(p.1 - (self.y + self.h)).max(0.0);
        dx.hypot(dy)
    }

    /// The nearest point inside the rectangle, kept `INSET_PX` from its edge (or its center if
    /// it is too small for that).
    pub fn nearest_inside(&self, p: (f32, f32)) -> (f32, f32) {
        let clamp = |v: f32, lo: f32, len: f32| {
            let inset = INSET_PX.min(len / 2.0);
            v.clamp(lo + inset, lo + len - inset)
        };
        (clamp(p.0, self.x, self.w), clamp(p.1, self.y, self.h))
    }

    fn same_place(&self, other: &Rect) -> bool {
        (self.x - other.x).abs() < 2.0 && (self.y - other.y).abs() < 2.0
            && (self.w - other.w).abs() < 2.0 && (self.h - other.h).abs() < 2.0
    }

    /// Small enough to be one control, big enough to aim at.
    pub fn eligible(&self) -> bool {
        self.w >= MIN_SIDE_PX && self.h >= MIN_SIDE_PX && self.w <= MAX_W_PX && self.h <= MAX_H_PX
    }
}

/// The pointer is pulled onto a target this close to it.
pub const ENTER_PX: f32 = 28.0;
/// A snapped target lets go once the hand is this far outside it.
pub const EXIT_PX: f32 = 44.0;
/// Another target takes over only if it is this much nearer (no flicker between neighbours).
pub const SWITCH_MARGIN_PX: f32 = 10.0;
const INSET_PX: f32 = 4.0;
const MIN_SIDE_PX: f32 = 6.0;
const MAX_W_PX: f32 = 800.0;
const MAX_H_PX: f32 = 240.0;
/// At most this many targets are kept per window.
pub const MAX_TARGETS: usize = 400;

#[derive(Default, Debug)]
pub struct Snapper {
    targets: Vec<Rect>,
    snapped: Option<Rect>,
}

impl Snapper {
    /// Replace the target list (a fresh read of the focused window). A snapped target that is
    /// no longer there lets go.
    pub fn set_targets(&mut self, mut targets: Vec<Rect>) {
        targets.retain(Rect::eligible);
        targets.truncate(MAX_TARGETS);
        if let Some(current) = self.snapped {
            if !targets.iter().any(|t| t.same_place(&current)) {
                self.snapped = None;
            }
        }
        self.targets = targets;
    }

    /// Forget every target, for a window, focus or content change.
    pub fn clear(&mut self) {
        self.targets.clear();
        self.snapped = None;
    }

    /// Let go of the snapped target, keeping the list.
    pub fn release(&mut self) {
        self.snapped = None;
    }

    pub fn snapped(&self) -> Option<Rect> {
        self.snapped
    }

    pub fn has_targets(&self) -> bool {
        !self.targets.is_empty()
    }

    /// Where the cursor goes for a hand position `p`.
    pub fn apply(&mut self, p: (f32, f32)) -> (f32, f32) {
        let nearest = self.targets.iter()
            .map(|t| (t.distance(p), *t))
            .filter(|(d, _)| *d <= ENTER_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.snapped = match (self.snapped, nearest) {
            (Some(current), next) => {
                let held = current.distance(p);
                match next {
                    Some((d, t)) if !t.same_place(&current) && d + SWITCH_MARGIN_PX < held => Some(t),
                    _ if held <= EXIT_PX => Some(current),
                    Some((_, t)) => Some(t),
                    None => None,
                }
            }
            (None, next) => next.map(|(_, t)| t),
        };
        match self.snapped {
            Some(t) => t.nearest_inside(p),
            None => p,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(x: f32, y: f32) -> Rect {
        Rect { x, y, w: 80.0, h: 30.0 }
    }

    #[test]
    fn pulls_in_only_when_close() {
        let mut s = Snapper::default();
        s.set_targets(vec![button(100.0, 100.0)]);
        assert_eq!(s.apply((500.0, 500.0)), (500.0, 500.0), "far away: untouched");
        assert!(s.snapped().is_none());
        let p = s.apply((90.0, 110.0)); // 10 px left of the button
        assert!(s.snapped().is_some());
        assert_eq!(p, (104.0, 110.0), "nearest point inside, not the center");
        assert_eq!(s.apply((150.0, 115.0)), (150.0, 115.0), "inside: the hand moves freely");
    }

    #[test]
    fn holds_then_lets_go() {
        let mut s = Snapper::default();
        s.set_targets(vec![button(100.0, 100.0)]);
        s.apply((95.0, 110.0));
        s.apply((65.0, 110.0)); // 35 px out: past enter, inside exit
        assert!(s.snapped().is_some(), "sticky inside the exit radius");
        assert_eq!(s.apply((40.0, 110.0)), (40.0, 110.0), "60 px out: lets go");
        assert!(s.snapped().is_none());
    }

    #[test]
    fn neighbours_stay_reachable_without_flicker() {
        let mut s = Snapper::default();
        let (a, b) = (button(100.0, 100.0), button(190.0, 100.0)); // 10 px gap
        s.set_targets(vec![a, b]);
        s.apply((150.0, 115.0));
        assert_eq!(s.snapped(), Some(a));
        s.apply((187.0, 115.0)); // in the gap: 3 px from b, 7 px from a
        assert_eq!(s.snapped(), Some(a), "a small edge does not switch");
        s.apply((200.0, 115.0)); // inside b
        assert_eq!(s.snapped(), Some(b), "moving onto the other one switches");
    }

    #[test]
    fn huge_or_tiny_areas_are_not_targets_and_refresh_drops_gone_ones() {
        let mut s = Snapper::default();
        s.set_targets(vec![Rect { x: 0.0, y: 0.0, w: 1900.0, h: 900.0 }, Rect { x: 10.0, y: 10.0, w: 2.0, h: 2.0 }]);
        assert!(!s.has_targets());
        s.set_targets(vec![button(100.0, 100.0)]);
        s.apply((95.0, 110.0));
        s.set_targets(vec![button(300.0, 300.0)]);
        assert!(s.snapped().is_none(), "the target went away");
    }
}
