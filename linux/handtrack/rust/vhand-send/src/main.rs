//! vhand-send: the Mac side of Veynor Hand. Runs the MediaPipe tracker (mac/tracker.py) as a child
//! process, reads its hand joints and sends each frame to the Linux VM as one signed UDP packet.
//!
//!   vhand-send --to 192.168.64.2:5005 --key ~/.config/veynor-hand/link.key -- <tracker command…>
//!
//! The Linux daemon answers with signed control messages (see vhand-proto): its run's nonce,
//! which every packet echoes, and camera off/on. Off stops the tracker process, which releases
//! the camera; on starts it again. Each run of this program has its own random session, and
//! control counts only if it echoes that session, so recorded control can never be replayed.
//!
//! Tracker output, one line per frame:  F <seq> <capture_to_now_us> <hands> [<side> <score> <63 numbers>]…
use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use vhand_proto::{decode_control, encode, encode_camera_state, parse_key, random_u64, Control, HandPts, LinkGuard, Packet, Side, Signal, JOINTS};

fn parse_line(line: &str, read_at: Instant, line_at: Instant) -> Option<Packet> {
    let mut it = line.split_ascii_whitespace();
    if it.next()? != "F" {
        return None;
    }
    let seq: u32 = it.next()?.parse().ok()?;
    let tracker_us: u64 = it.next()?.parse().ok()?;
    let n: usize = it.next()?.parse().ok()?;
    let mut hands = Vec::with_capacity(n.min(2));
    for _ in 0..n.min(2) {
        let side = if it.next()? == "R" { Side::Right } else { Side::Left };
        let score: f32 = it.next()?.parse().ok()?;
        let mut pts = [[0f32; 3]; JOINTS];
        for p in pts.iter_mut() {
            for v in p.iter_mut() {
                *v = it.next()?.parse().ok()?;
            }
        }
        hands.push(HandPts { side, score, pts });
    }
    // Mac-side latency: capture -> tracker printed it, plus our own read and parse time.
    let mac_us = tracker_us + line_at.duration_since(read_at).as_micros() as u64;
    Some(Packet { seq, mac_us: mac_us.min(u32::MAX as u64) as u32, mac_session: 0, vm_nonce: 0, hands })
}

/// The tracker child and whether the Linux side wants the camera on. The camera runs only
/// while the tracker process runs, so stopping the child turns the camera light off.
struct Camera {
    want_on: bool,
    child: Option<Child>,
    /// The Linux run's nonce to echo (0 until the first control message arrives).
    vm_nonce: u64,
}

/// Listen for signed control messages from the Linux daemon. The socket is connected, so only
/// datagrams from the VM's address and port reach it. A message counts only with a good tag,
/// our own session, and a rising sequence for its nonce; a nonce replaced once is never taken
/// back ([`LinkGuard`]). So an old "camera on" can never be replayed to turn the camera on.
fn listen(socket: UdpSocket, key: Vec<u8>, session: u64, camera: Arc<(Mutex<Camera>, Condvar)>) {
    let mut guard = LinkGuard::default();
    let mut buf = [0u8; 64];
    loop {
        let Ok(n) = socket.recv(&mut buf) else {
            // ICMP "port unreachable" while the VM daemon is down shows up here: keep listening.
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let Ok(signal) = decode_control(&buf[..n], &key) else { continue };
        if signal.mac_session != session || !guard.accept(signal.vm_nonce, signal.seq) {
            continue;
        }
        let (lock, wake) = &*camera;
        let mut cam = lock.lock().unwrap();
        cam.vm_nonce = signal.vm_nonce;
        match signal.command {
            Control::CameraOff if cam.want_on => {
                cam.want_on = false;
                if let Some(child) = cam.child.as_mut() {
                    let _ = child.kill();
                }
                eprintln!("vhand-send: camera off (Linux paused hand tracking). Resume in Gesture Control to turn it back on.");
            }
            Control::CameraOn if !cam.want_on => {
                cam.want_on = true;
                eprintln!("vhand-send: camera on (resumed in Gesture Control)");
                wake.notify_all();
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let to = get("--to").unwrap_or_else(|| "192.168.64.2:5005".into());
    let home = std::env::var("HOME").unwrap_or_default();
    let key_path = get("--key").unwrap_or_else(|| format!("{home}/.config/veynor-hand/link.key"));
    let Some(key) = std::fs::read_to_string(&key_path).ok().and_then(|t| parse_key(&t)) else {
        eprintln!("vhand-send: no valid key at {key_path} (run mac/setup-mac.sh)");
        std::process::exit(2);
    };
    let Some(split) = args.iter().position(|a| a == "--") else {
        eprintln!("usage: vhand-send [--to HOST:PORT] [--key FILE] -- <tracker command…>");
        std::process::exit(2);
    };
    let tracker = args[split + 1..].to_vec();
    if tracker.is_empty() {
        eprintln!("usage: vhand-send [--to HOST:PORT] [--key FILE] -- <tracker command…>");
        std::process::exit(2);
    }
    let socket = UdpSocket::bind("0.0.0.0:0").expect("udp socket");
    socket.connect(&to).unwrap_or_else(|e| {
        eprintln!("vhand-send: cannot reach {to}: {e}");
        std::process::exit(2);
    });
    let session = random_u64();
    let camera = Arc::new((Mutex::new(Camera { want_on: true, child: None, vm_nonce: 0 }), Condvar::new()));
    {
        let (socket, key, camera) = (socket.try_clone().expect("udp socket"), key.clone(), camera.clone());
        std::thread::Builder::new().name("control".into()).spawn(move || listen(socket, key, session, camera)).expect("control thread");
    }
    eprintln!("vhand-send: sending to {to}");
    // Our own sequence, so it keeps rising across tracker restarts (the VM drops old numbers).
    let mut seq: u32 = 0;
    loop {
        // Wait until the camera is wanted, then start the tracker. While it is off, tell the VM
        // every 2 s, so a restarted daemon knows the camera is off and where to send "on".
        let stdout = {
            let (lock, wake) = &*camera;
            let mut cam = lock.lock().unwrap();
            while !cam.want_on {
                seq = seq.wrapping_add(1);
                let signal = Signal { seq, mac_session: session, vm_nonce: cam.vm_nonce, command: Control::CameraOff };
                let _ = socket.send(&encode_camera_state(&signal, &key));
                cam = wake.wait_timeout(cam, Duration::from_secs(2)).unwrap().0;
            }
            let mut child = Command::new(&tracker[0]).args(&tracker[1..]).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap_or_else(|e| {
                eprintln!("vhand-send: cannot start tracker {:?}: {e}", tracker[0]);
                std::process::exit(2);
            });
            let stdout = child.stdout.take().unwrap();
            cam.child = Some(child);
            stdout
        };
        let reader = BufReader::new(stdout);
        let (mut sent, mut last, mut mac_sum, mut hands_seen) = (0u32, Instant::now(), 0u64, 0u32);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let now = Instant::now();
            let Some(mut p) = parse_line(&line, now, Instant::now()) else { continue };
            seq = seq.wrapping_add(1);
            p.seq = seq;
            p.mac_session = session;
            p.vm_nonce = camera.0.lock().unwrap().vm_nonce;
            mac_sum += p.mac_us as u64;
            hands_seen += (!p.hands.is_empty()) as u32;
            let _ = socket.send(&encode(&p, &key));
            sent += 1;
            if last.elapsed().as_secs_f32() >= 5.0 {
                eprintln!("vhand-send: {:.0} fps, Mac capture->send {:.0} ms, hand in {}% of frames",
                          sent as f32 / last.elapsed().as_secs_f32(), mac_sum as f32 / sent.max(1) as f32 / 1000.0, hands_seen * 100 / sent.max(1));
                (sent, mac_sum, hands_seen, last) = (0, 0, 0, Instant::now());
            }
        }
        let (lock, _) = &*camera;
        let mut cam = lock.lock().unwrap();
        if let Some(mut child) = cam.child.take() {
            let _ = child.wait();
        }
        if cam.want_on {
            break; // the tracker stopped by itself (Ctrl+C, camera error, preview closed)
        }
        eprintln!("vhand-send: camera is off; waiting for Resume");
    }
    eprintln!("vhand-send: tracker stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tracker_lines() {
        let nums = vec!["0.5"; 63].join(" ");
        let line = format!("F 7 12000 1 R 0.93 {nums}");
        let t = Instant::now();
        let p = parse_line(&line, t, t).unwrap();
        assert_eq!(p.seq, 7);
        assert_eq!(p.hands.len(), 1);
        assert_eq!(p.hands[0].side, Side::Right);
        assert!(p.mac_us >= 12000);
        assert!(parse_line("F 8 100 0", t, t).unwrap().hands.is_empty());
        assert!(parse_line("garbage", t, t).is_none());
        assert!(parse_line("F 9 100 1 R 0.9 0.1", t, t).is_none());
    }
}
