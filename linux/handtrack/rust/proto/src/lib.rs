//! Veynor Hand link protocol, version 2: hand joints from the Mac tracker to the Linux daemon over
//! UDP, and camera control back. Every message is signed with the shared link key
//! (HMAC-SHA256, truncated to 16 bytes) and carries its own magic inside the signed bytes, so no
//! message kind can stand in for another.
//!
//! Replay protection is a two-way challenge, so a recording can never be played back later, not
//! even after either side restarts:
//!   * every `vhand` run (Linux) picks a random `vm_nonce` and sends it to the Mac in a control
//!     message. Joint packets and camera beacons count only if they echo the current vm_nonce;
//!   * every `vhand-send` run (Mac) picks a random `mac_session`, sent in every packet. Control
//!     messages count only if they echo the Mac's current session.
//!
//! Within a session the sequence must rise, and a session seen before is never accepted again
//! ([`LinkGuard`]).
//!
//! Joints (Mac -> Linux), one per camera frame, about 320 bytes for two hands:
//!   "VH02" | seq u32 | mac_us u32 | mac_session u64 | vm_nonce u64 | hand count u8 |
//!   per hand: side u8 (0 left, 1 right) | score u8 | 21 x (x, y, z) i16 | tag [16]
//!   Coordinates are the mirrored picture's 0..1 values times 10000 (z: same scale, signed).
//! Camera beacon (Mac -> Linux, every 2 s while the camera is off):
//!   "VS02" | seq u32 | mac_session u64 | vm_nonce u64 | state u8 (0 off, 1 on) | tag [16]
//! Control (Linux -> Mac):
//!   "VC02" | seq u32 | mac_session u64 | vm_nonce u64 | command u8 (0 off, 1 on, 2 none) | tag [16]
//!   `mac_session` is 0 while the Linux side has not heard from this Mac run yet; then only the
//!   nonce is taken from it, never a camera command.
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub const MAGIC: &[u8; 4] = b"VH02";
pub const CONTROL_MAGIC: &[u8; 4] = b"VC02";
pub const CAMERA_STATE_MAGIC: &[u8; 4] = b"VS02";
pub const TAG_LEN: usize = 16;
pub const JOINTS: usize = 21;
pub const MAX_HANDS: usize = 2;
const SCALE: f32 = 10000.0;
const JOINT_HEAD: usize = 4 + 4 + 4 + 8 + 8 + 1;
const SIGNAL_LEN: usize = 4 + 4 + 8 + 8 + 1 + TAG_LEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandPts {
    pub side: Side,
    pub score: f32,
    pub pts: [[f32; 3]; JOINTS],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    pub seq: u32,
    pub mac_us: u32,
    pub mac_session: u64,
    /// The Linux run's nonce this packet answers (0 before the Mac has one).
    pub vm_nonce: u64,
    pub hands: Vec<HandPts>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Short,
    Magic,
    Tag,
    Hands,
}

/// What the Linux daemon may ask of the Mac sender. Nothing else can be expressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    CameraOff,
    CameraOn,
    /// Only delivers the nonce.
    Nothing,
}

/// A camera beacon or control message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    pub seq: u32,
    pub mac_session: u64,
    pub vm_nonce: u64,
    pub command: Control,
}

type HmacSha256 = Hmac<Sha256>;

fn q(v: f32) -> i16 {
    (v * SCALE).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

fn sign(mut out: Vec<u8>, key: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("any key length works");
    mac.update(&out);
    out.extend_from_slice(&mac.finalize().into_bytes()[..TAG_LEN]);
    out
}

/// Checks magic, length floor and tag (constant time); returns the signed body.
fn verify<'a>(buf: &'a [u8], magic: &[u8; 4], min: usize, key: &[u8]) -> Result<&'a [u8], Error> {
    if buf.len() < min {
        return Err(Error::Short);
    }
    if &buf[..4] != magic {
        return Err(Error::Magic);
    }
    let (body, tag) = buf.split_at(buf.len() - TAG_LEN);
    let mut mac = HmacSha256::new_from_slice(key).expect("any key length works");
    mac.update(body);
    mac.verify_truncated_left(tag).map_err(|_| Error::Tag)?;
    Ok(body)
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

pub fn encode(p: &Packet, key: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(JOINT_HEAD + p.hands.len() * (2 + JOINTS * 6) + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&p.seq.to_le_bytes());
    out.extend_from_slice(&p.mac_us.to_le_bytes());
    out.extend_from_slice(&p.mac_session.to_le_bytes());
    out.extend_from_slice(&p.vm_nonce.to_le_bytes());
    let hands = &p.hands[..p.hands.len().min(MAX_HANDS)];
    out.push(hands.len() as u8);
    for h in hands {
        out.push(if h.side == Side::Right { 1 } else { 0 });
        out.push((h.score.clamp(0.0, 1.0) * 255.0).round() as u8);
        for pt in &h.pts {
            for v in pt {
                out.extend_from_slice(&q(*v).to_le_bytes());
            }
        }
    }
    sign(out, key)
}

pub fn decode(buf: &[u8], key: &[u8]) -> Result<Packet, Error> {
    let body = verify(buf, MAGIC, JOINT_HEAD + TAG_LEN, key)?;
    let n = body[JOINT_HEAD - 1] as usize;
    let per = 2 + JOINTS * 6;
    if n > MAX_HANDS || body.len() != JOINT_HEAD + n * per {
        return Err(Error::Hands);
    }
    let mut hands = Vec::with_capacity(n);
    for i in 0..n {
        let b = &body[JOINT_HEAD + i * per..JOINT_HEAD + (i + 1) * per];
        let mut pts = [[0f32; 3]; JOINTS];
        for (j, pt) in pts.iter_mut().enumerate() {
            for (k, v) in pt.iter_mut().enumerate() {
                let o = 2 + (j * 3 + k) * 2;
                *v = i16::from_le_bytes([b[o], b[o + 1]]) as f32 / SCALE;
            }
        }
        hands.push(HandPts { side: if b[0] == 1 { Side::Right } else { Side::Left }, score: b[1] as f32 / 255.0, pts });
    }
    Ok(Packet { seq: u32_at(body, 4), mac_us: u32_at(body, 8), mac_session: u64_at(body, 12), vm_nonce: u64_at(body, 20), hands })
}

fn encode_signal(magic: &[u8; 4], s: &Signal, key: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIGNAL_LEN);
    out.extend_from_slice(magic);
    out.extend_from_slice(&s.seq.to_le_bytes());
    out.extend_from_slice(&s.mac_session.to_le_bytes());
    out.extend_from_slice(&s.vm_nonce.to_le_bytes());
    out.push(match s.command {
        Control::CameraOff => 0,
        Control::CameraOn => 1,
        Control::Nothing => 2,
    });
    sign(out, key)
}

fn decode_signal(magic: &[u8; 4], buf: &[u8], key: &[u8]) -> Result<Signal, Error> {
    if buf.len() != SIGNAL_LEN {
        return Err(Error::Short);
    }
    let body = verify(buf, magic, SIGNAL_LEN, key)?;
    let command = match body[24] {
        0 => Control::CameraOff,
        1 => Control::CameraOn,
        2 => Control::Nothing,
        _ => return Err(Error::Hands),
    };
    Ok(Signal { seq: u32_at(body, 4), mac_session: u64_at(body, 8), vm_nonce: u64_at(body, 16), command })
}

/// Linux -> Mac.
pub fn encode_control(s: &Signal, key: &[u8]) -> Vec<u8> {
    encode_signal(CONTROL_MAGIC, s, key)
}

pub fn decode_control(buf: &[u8], key: &[u8]) -> Result<Signal, Error> {
    decode_signal(CONTROL_MAGIC, buf, key)
}

/// Mac -> Linux: the Mac camera's state (`CameraOff` = "my camera is off").
pub fn encode_camera_state(s: &Signal, key: &[u8]) -> Vec<u8> {
    encode_signal(CAMERA_STATE_MAGIC, s, key)
}

pub fn decode_camera_state(buf: &[u8], key: &[u8]) -> Result<Signal, Error> {
    decode_signal(CAMERA_STATE_MAGIC, buf, key)
}

/// Parse a key file: 64 hex characters (32 bytes).
pub fn parse_key(text: &str) -> Option<Vec<u8>> {
    let t = text.trim();
    if t.len() != 64 {
        return None;
    }
    (0..32).map(|i| u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()).collect()
}

/// A fresh random, never-zero 64-bit number for a nonce or session, from the system's random
/// source. Falls back to clock and process id only if that cannot be read.
pub fn random_u64() -> u64 {
    use std::io::Read;
    let mut b = [0u8; 8];
    let v = match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)) {
        Ok(()) => u64::from_le_bytes(b),
        Err(_) => {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
            t ^ ((std::process::id() as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15
        }
    };
    v.max(1)
}

/// Accepts a message only if its session is the current one and its sequence rises, or if it
/// starts a session never seen before. A session seen earlier is refused for good, so old
/// recordings cannot come back after a switch.
#[derive(Default)]
pub struct LinkGuard {
    current: Option<(u64, u32)>,
    retired: Vec<u64>,
}

/// Sessions remembered as retired; older ones are forgotten (they would need a fresh nonce anyway).
const MAX_RETIRED: usize = 64;

impl LinkGuard {
    pub fn accept(&mut self, session: u64, seq: u32) -> bool {
        match self.current {
            Some((cur, last)) if cur == session => {
                if seq > last {
                    self.current = Some((cur, seq));
                    true
                } else {
                    false
                }
            }
            _ if session == 0 || self.retired.contains(&session) => false,
            cur => {
                if let Some((old, _)) = cur {
                    if self.retired.len() == MAX_RETIRED {
                        self.retired.remove(0);
                    }
                    self.retired.push(old);
                }
                self.current = Some((session, seq));
                true
            }
        }
    }

    pub fn session(&self) -> Option<u64> {
        self.current.map(|(s, _)| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hand(side: Side) -> HandPts {
        let mut pts = [[0f32; 3]; JOINTS];
        for (i, p) in pts.iter_mut().enumerate() {
            *p = [0.1 + i as f32 * 0.03, 0.9 - i as f32 * 0.02, -0.05 + i as f32 * 0.001];
        }
        HandPts { side, score: 0.9, pts }
    }

    fn packet(hands: Vec<HandPts>) -> Packet {
        Packet { seq: 42, mac_us: 18000, mac_session: 7, vm_nonce: 99, hands }
    }

    #[test]
    fn round_trip_two_hands() {
        let key = [7u8; 32];
        let p = packet(vec![hand(Side::Right), hand(Side::Left)]);
        let bytes = encode(&p, &key);
        assert!(bytes.len() < 340);
        let back = decode(&bytes, &key).unwrap();
        assert_eq!((back.seq, back.mac_session, back.vm_nonce), (42, 7, 99));
        assert_eq!(back.hands.len(), 2);
        assert_eq!(back.hands[1].side, Side::Left);
        for (a, b) in p.hands[0].pts.iter().zip(back.hands[0].pts.iter()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 0.0002);
            }
        }
    }

    #[test]
    fn wrong_key_or_tampering_is_rejected() {
        let mut bytes = encode(&packet(vec![hand(Side::Right)]), &[1u8; 32]);
        assert_eq!(decode(&bytes, &[2u8; 32]), Err(Error::Tag));
        bytes[20] ^= 1; // inside the nonce: signed too
        assert_eq!(decode(&bytes, &[1u8; 32]), Err(Error::Tag));
        assert_eq!(decode(b"nope", &[1u8; 32]), Err(Error::Short));
    }

    #[test]
    fn signals_round_trip_and_never_stand_in_for_each_other() {
        let key = [3u8; 32];
        let s = Signal { seq: 9, mac_session: 5, vm_nonce: 6, command: Control::CameraOff };
        let control = encode_control(&s, &key);
        assert_eq!(decode_control(&control, &key), Ok(s));
        assert_eq!(decode_control(&control, &[4u8; 32]), Err(Error::Tag));
        let mut flipped = control.clone();
        flipped[24] = 1;
        assert_eq!(decode_control(&flipped, &key), Err(Error::Tag), "the command is signed");
        let state = encode_camera_state(&s, &key);
        assert!(decode_control(&state, &key).is_err(), "a beacon is never a command");
        assert!(decode_camera_state(&control, &key).is_err());
        let joints = encode(&packet(vec![]), &key);
        assert!(decode_control(&joints, &key).is_err());
        assert!(decode(&control, &key).is_err());
    }

    #[test]
    fn link_guard_drops_replays_and_old_sessions_for_good() {
        let mut g = LinkGuard::default();
        assert!(g.accept(10, 5));
        assert!(!g.accept(10, 5), "same sequence");
        assert!(!g.accept(10, 3), "older sequence");
        assert!(g.accept(10, 6));
        assert!(g.accept(11, 0), "a new session starts over");
        assert!(!g.accept(10, 100), "the old session never comes back");
        assert!(!g.accept(0, 1), "zero is never a session");
        assert_eq!(g.session(), Some(11));
    }

    #[test]
    fn random_numbers_differ_and_are_never_zero() {
        let (a, b) = (random_u64(), random_u64());
        assert!(a != 0 && b != 0 && a != b);
    }

    #[test]
    fn key_parsing() {
        assert_eq!(parse_key(&"ab".repeat(32)).unwrap().len(), 32);
        assert!(parse_key("short").is_none());
    }
}
