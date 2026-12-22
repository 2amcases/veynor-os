//! Hand geometry on the 21 landmarks, in "hand sizes" (wrist to middle-finger base).
//! Same rules as veynor_hand/hands.py.
use vhand_proto::Side;

pub const WRIST: usize = 0;
pub const THUMB_TIP: usize = 4;
pub const INDEX_MCP: usize = 5;
pub const INDEX_PIP: usize = 6;
pub const INDEX_TIP: usize = 8;
pub const MIDDLE_MCP: usize = 9;
pub const MIDDLE_PIP: usize = 10;
pub const MIDDLE_TIP: usize = 12;
pub const RING_MCP: usize = 13;
pub const RING_PIP: usize = 14;
pub const RING_TIP: usize = 16;
pub const PINKY_MCP: usize = 17;
pub const PINKY_PIP: usize = 18;
pub const PINKY_TIP: usize = 20;

#[derive(Clone, Debug)]
pub struct Hand {
    pub pts: [[f32; 3]; 21],
    pub side: Side,
}

pub fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Desk poses use the wrist and index knuckle as a stable base when fingertips curl.
#[derive(Clone, Copy, Debug)]
pub struct DeskHand {
    pub wrist: [f32; 2],
    pub knuckle: [f32; 2],
    pub size: f32,
    pub gap: f32,
}

impl DeskHand {
    pub fn travel(self, other: Self) -> f32 {
        dist(self.wrist, other.wrist).max(dist(self.knuckle, other.knuckle)) / self.size
    }

    pub fn scale_matches(self, next: Self) -> bool {
        (0.72..=1.38).contains(&(next.size / self.size))
    }
}

impl Hand {
    pub fn xy(&self, i: usize) -> [f32; 2] {
        [self.pts[i][0], self.pts[i][1]]
    }
    pub fn size(&self) -> f32 {
        dist(self.xy(WRIST), self.xy(MIDDLE_MCP)).max(1e-6)
    }
    pub fn pinch_gap(&self) -> f32 {
        dist(self.xy(THUMB_TIP), self.xy(INDEX_TIP)) / self.size()
    }
    pub fn desk_sample(&self) -> Option<DeskHand> {
        let sample = DeskHand {
            wrist: self.xy(WRIST),
            knuckle: self.xy(INDEX_MCP),
            size: self.size(),
            gap: self.pinch_gap(),
        };
        ((0.015..=0.45).contains(&sample.size) && sample.gap.is_finite()
            && sample.wrist.into_iter().chain(sample.knuckle)
                .all(|value| (0.0..=1.0).contains(&value)))
            .then_some(sample)
    }
    /// Index and middle fingertips both on the thumb. A one-finger pinch is a click; this is Smart Search.
    pub fn search_click(&self, limit: f32) -> bool {
        if self.is_fist() {
            return false;
        }
        let s = self.size();
        let thumb = self.xy(THUMB_TIP);
        dist(self.xy(INDEX_TIP), thumb) / s < limit && dist(self.xy(MIDDLE_TIP), thumb) / s < limit
    }
    fn finger_out(&self, tip: usize, pip: usize) -> bool {
        let w = self.xy(WRIST);
        dist(self.xy(tip), w) > dist(self.xy(pip), w) * 1.15
    }
    pub fn fingers_out(&self) -> [bool; 4] {
        [
            self.finger_out(INDEX_TIP, INDEX_PIP),
            self.finger_out(MIDDLE_TIP, MIDDLE_PIP),
            self.finger_out(RING_TIP, RING_PIP),
            self.finger_out(PINKY_TIP, PINKY_PIP),
        ]
    }
    pub fn thumb_out(&self) -> bool {
        dist(self.xy(THUMB_TIP), self.xy(INDEX_MCP)) / self.size() > 0.75
    }
    /// A deliberate fist: all four fingertips pulled in close to the wrist (past their middle
    /// joints). The thumb is ignored: the tracker often places a tucked thumb slightly out.
    /// A relaxed, half-curled hand does not count.
    pub fn is_fist(&self) -> bool {
        let w = self.xy(WRIST);
        [(INDEX_TIP, INDEX_MCP), (MIDDLE_TIP, MIDDLE_MCP), (RING_TIP, RING_MCP), (PINKY_TIP, PINKY_MCP)]
            .iter()
            .all(|(tip, mcp)| dist(self.xy(*tip), w) < dist(self.xy(*mcp), w) * 1.1)
    }
    pub fn is_open_palm(&self) -> bool {
        self.fingers_out().iter().all(|f| *f) && self.pinch_gap() > 0.6
    }
    /// In the mirrored picture a right palm facing the camera has the index base left of the pinky base.
    pub fn palm_facing_camera(&self) -> bool {
        let (w, i, p) = (self.xy(WRIST), self.xy(INDEX_MCP), self.xy(PINKY_MCP));
        let cross = (i[0] - w[0]) * (p[1] - w[1]) - (i[1] - w[1]) * (p[0] - w[0]);
        if self.side == Side::Right { cross > 0.0 } else { cross < 0.0 }
    }
    pub fn is_thumb_only(&self) -> bool {
        self.thumb_out() && !self.fingers_out().iter().any(|f| *f)
    }
    pub fn index_depth(&self) -> f32 {
        (self.pts[INDEX_MCP][2] - self.pts[INDEX_TIP][2]) / self.size()
    }
}
