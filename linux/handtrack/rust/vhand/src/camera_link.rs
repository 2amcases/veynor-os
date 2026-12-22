//! The link back to the Mac (GESTURE_FINISH_PLAN.md step 9, and the replay fix from step 14).
//!
//! Nonce: every vhand run picks a random nonce. A signed packet from the Mac that does not
//! echo it is never acted on; vhand answers it with a "hello" carrying the nonce (at most five
//! times a second), and the Mac echoes the nonce from then on. Recordings from earlier runs carry
//! an old nonce, so they cannot be replayed, not even after a restart.
//!
//! Camera: off after the idle auto-pause, on screen lock and when vhand quits. Back on only
//! through ordinary input: Resume in Gesture Control. Never from a hand gesture (with the
//! camera off there is no hand to see), and never from Super+G, which only ever pauses.
//!
//! Every message goes only to the address signed packets came from, and echoes the Mac run's
//! session, which the Mac requires. Camera messages are resent once a second until the Mac's
//! reports agree, so a lost datagram cannot leave the camera in the wrong state.
use std::net::SocketAddr;
use vhand_proto::{Control, Signal};

/// How long a report from the Mac counts as its current camera state.
const FRESH_S: f64 = 3.0;
/// Resend interval while the Mac's state does not match what we asked for.
const RESEND_S: f64 = 1.0;
/// Least time between hellos.
const HELLO_S: f64 = 0.2;

pub struct CameraLink {
    nonce: u64,
    /// True when we want the Mac camera off.
    want_off: bool,
    /// Where accepted packets came from, and the Mac run's session.
    mac: Option<(SocketAddr, u64)>,
    /// The Mac camera's last known state (true = on) and when we learned it.
    seen: Option<(bool, f64)>,
    seq: u32,
    last_sent: f64,
    last_hello: f64,
    sent_any: bool,
}

impl CameraLink {
    pub fn new(nonce: u64) -> Self {
        Self {
            nonce,
            want_off: false,
            mac: None,
            seen: None,
            seq: 0,
            last_sent: f64::NEG_INFINITY,
            last_hello: f64::NEG_INFINITY,
            sent_any: false,
        }
    }

    pub fn nonce(&self) -> u64 {
        self.nonce
    }

    fn signal(&mut self, session: u64, command: Control) -> Signal {
        self.seq = self.seq.wrapping_add(1);
        Signal { seq: self.seq, mac_session: session, vm_nonce: self.nonce, command }
    }

    /// A signed packet that does not echo our nonce: hand the nonce to that Mac run.
    pub fn hello(&mut self, from: SocketAddr, session: u64, t: f64) -> Option<(SocketAddr, Signal)> {
        if t - self.last_hello < HELLO_S {
            return None;
        }
        self.last_hello = t;
        Some((from, self.signal(session, Control::Nothing)))
    }

    /// An accepted joint packet (it echoed our nonce): the camera is on.
    pub fn heard_joints(&mut self, from: SocketAddr, session: u64, t: f64) {
        self.mac = Some((from, session));
        self.seen = Some((true, t));
    }

    /// An accepted "camera off" beacon. Returns true if vhand should pause to match: this run
    /// has not asked for anything yet, so the camera was turned off before vhand started (vhand
    /// restarted, or quit and came back). Resuming then stays a deliberate choice.
    pub fn heard_off(&mut self, from: SocketAddr, session: u64, t: f64) -> bool {
        self.mac = Some((from, session));
        self.seen = Some((false, t));
        if !self.want_off && !self.sent_any {
            self.want_off = true;
            return true;
        }
        false
    }

    pub fn turn_off(&mut self) {
        if !self.want_off {
            self.want_off = true;
            self.last_sent = f64::NEG_INFINITY;
        }
    }

    pub fn turn_on(&mut self) {
        if self.want_off {
            self.want_off = false;
            self.last_sent = f64::NEG_INFINITY;
        }
    }

    pub fn wants_off(&self) -> bool {
        self.want_off
    }

    fn fresh(&self, t: f64) -> Option<bool> {
        self.seen.filter(|(_, at)| t - at <= FRESH_S).map(|(on, _)| on)
    }

    /// The camera message to send now, if any.
    pub fn due(&mut self, t: f64) -> Option<(SocketAddr, Signal)> {
        let (to, session) = self.mac?;
        let command = match (self.want_off, self.fresh(t)) {
            (true, Some(true)) => Control::CameraOff,
            (false, Some(false)) => Control::CameraOn,
            _ => return None,
        };
        if t - self.last_sent < RESEND_S {
            return None;
        }
        self.last_sent = t;
        self.sent_any = true;
        Some((to, self.signal(session, command)))
    }

    /// One "camera off" for shutdown, whatever the Mac last reported.
    pub fn farewell(&mut self) -> Option<(SocketAddr, Signal)> {
        let (to, session) = self.mac?;
        Some((to, self.signal(session, Control::CameraOff)))
    }

    /// For the status line: "on", "off", "turning-off", "turning-on" or "unknown".
    pub fn state(&self, t: f64) -> &'static str {
        match (self.fresh(t), self.want_off) {
            (Some(true), false) => "on",
            (Some(false), true) => "off",
            (Some(true), true) => "turning-off",
            (Some(false), false) => "turning-on",
            (None, true) => "off",
            (None, false) => "unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac() -> SocketAddr {
        "192.168.64.1:50000".parse().unwrap()
    }

    #[test]
    fn asks_until_the_mac_agrees_and_never_without_a_sender() {
        let mut c = CameraLink::new(77);
        c.turn_off();
        assert!(c.due(0.0).is_none(), "no Mac heard yet");
        c.heard_joints(mac(), 5, 1.0);
        let (_, s) = c.due(1.0).unwrap();
        assert_eq!((s.seq, s.mac_session, s.vm_nonce, s.command), (1, 5, 77, Control::CameraOff));
        c.heard_joints(mac(), 5, 1.5);
        assert!(c.due(1.5).is_none(), "waits a second before resending");
        assert_eq!(c.state(1.5), "turning-off");
        assert_eq!(c.due(2.1).map(|d| d.1.command), Some(Control::CameraOff), "still on: resend");
        assert!(!c.heard_off(mac(), 5, 2.5), "we asked for this");
        assert!(c.due(4.0).is_none());
        assert_eq!(c.state(4.0), "off");
        c.turn_on();
        assert_eq!(c.due(4.1).map(|d| (d.1.seq, d.1.command)), Some((3, Control::CameraOn)));
        c.heard_joints(mac(), 5, 4.6);
        assert!(c.due(6.0).is_none());
        assert_eq!(c.state(6.0), "on");
    }

    #[test]
    fn adopts_an_off_camera_only_at_startup() {
        let mut c = CameraLink::new(1);
        assert!(c.hello(mac(), 9, 0.0).is_some(), "hellos do not count as asking");
        assert!(c.heard_off(mac(), 9, 0.1), "fresh start: match the Mac, stay paused");
        assert_eq!(c.state(0.1), "off");
        c.turn_on();
        c.due(0.2);
        assert!(!c.heard_off(mac(), 9, 0.3), "a late beacon must not undo Resume");
        assert_eq!(c.state(0.3), "turning-on");
        assert_eq!(c.farewell().map(|d| d.1.command), Some(Control::CameraOff));
    }

    #[test]
    fn hellos_carry_the_nonce_and_are_rate_limited() {
        let mut c = CameraLink::new(42);
        let (_, s) = c.hello(mac(), 3, 0.0).unwrap();
        assert_eq!((s.mac_session, s.vm_nonce, s.command), (3, 42, Control::Nothing));
        assert!(c.hello(mac(), 3, 0.1).is_none());
        assert!(c.hello(mac(), 3, 0.25).is_some());
    }
}
