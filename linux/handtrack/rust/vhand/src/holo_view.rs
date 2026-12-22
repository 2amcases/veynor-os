//! Draws the Holo desk panels: one click-through, always-on-top card per panel (X11, core font).
//! Clock time and "now playing" are read on a background thread every 2 s, so the input loop
//! never waits on them. Commands run with fixed arguments, never through a shell.
use crate::holo::{HoloView, PanelKind, PANEL_H, PANEL_W};
use std::error::Error;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux, Gcontext, Rectangle, Screen,
    StackMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Default, Clone)]
struct Live {
    clock: String,
    playing: String,
}

pub struct HoloLayer {
    windows: Vec<Window>,
    bg: Gcontext,
    accent: Gcontext,
    muted: Gcontext,
    text: Gcontext,
    dim_text: Gcontext,
    live: Arc<Mutex<Live>>,
    view: Option<HoloView>,
    drawn_live: (String, String),
    last_tick: Instant,
}

fn run(prog: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(prog).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn fit(text: &str, max: usize) -> String {
    // The core "fixed" font is Latin-1 at 6 px per glyph; keep it short and ASCII-safe.
    let clean: String = text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' }).collect();
    if clean.chars().count() <= max { clean } else { format!("{}...", clean.chars().take(max - 3).collect::<String>()) }
}

impl HoloLayer {
    pub fn new(conn: &RustConnection, screen: &Screen) -> Result<Self> {
        let pixel = |r, g, b| -> Result<u32> { Ok(conn.alloc_color(screen.default_colormap, r, g, b)?.reply()?.pixel) };
        let (bg_px, blue, grey) = (pixel(0x1414, 0x1a1a, 0x2626)?, pixel(0x5454, 0xa3a3, 0xffff)?, pixel(0x8595, 0x9393, 0xb3b3)?);
        let font = conn.generate_id()?;
        conn.open_font(font, b"fixed")?;
        let mut windows = vec![];
        for _ in 0..4 {
            let w = conn.generate_id()?;
            conn.create_window(
                screen.root_depth, w, screen.root, 0, 0, PANEL_W as u16, PANEL_H as u16, 0,
                WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().override_redirect(1).background_pixel(bg_px),
            )?
            .check()?;
            // Click-through: an empty input shape, so panels never take the mouse.
            conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[])?.check()?;
            windows.push(w);
        }
        let gc = |fg: u32, back: u32| -> Result<Gcontext> {
            let id = conn.generate_id()?;
            conn.create_gc(id, windows[0], &CreateGCAux::new().foreground(fg).background(back).font(font).graphics_exposures(0))?;
            Ok(id)
        };
        let layer = Self {
            bg: gc(bg_px, bg_px)?,
            accent: gc(blue, bg_px)?,
            muted: gc(grey, bg_px)?,
            text: gc(screen.white_pixel, bg_px)?,
            dim_text: gc(grey, bg_px)?,
            windows,
            live: Arc::new(Mutex::new(Live::default())),
            view: None,
            drawn_live: (String::new(), String::new()),
            last_tick: Instant::now() - Duration::from_secs(10),
        };
        conn.close_font(font)?;
        let live = layer.live.clone();
        std::thread::spawn(move || loop {
            let clock = run("date", &["+%H:%M  %a %d %b"]).unwrap_or_default();
            let playing = run("playerctl", &["metadata", "--format", "{{artist}} - {{title}}"]).unwrap_or_else(|| "Nothing playing".into());
            if let Ok(mut l) = live.lock() {
                *l = Live { clock, playing };
            }
            std::thread::sleep(Duration::from_secs(2));
        });
        Ok(layer)
    }

    pub fn update(&mut self, conn: &RustConnection, view: &HoloView) -> Result<()> {
        if !view.open {
            for w in &self.windows {
                conn.unmap_window(*w)?;
            }
            conn.flush()?;
            self.view = None;
            return Ok(());
        }
        self.view = Some(view.clone());
        self.draw(conn)
    }

    /// Redraw now and then while open, so the clock and "now playing" stay current.
    pub fn tick(&mut self, conn: &RustConnection) -> Result<()> {
        if self.view.is_none() || self.last_tick.elapsed() < Duration::from_secs(2) {
            return Ok(());
        }
        self.last_tick = Instant::now();
        let live = self.live.lock().map(|l| l.clone()).unwrap_or_default();
        if (live.clock.clone(), live.playing.clone()) != self.drawn_live {
            self.draw(conn)?;
        }
        Ok(())
    }

    fn draw(&mut self, conn: &RustConnection) -> Result<()> {
        let Some(view) = self.view.clone() else { return Ok(()) };
        let live = self.live.lock().map(|l| l.clone()).unwrap_or_default();
        self.drawn_live = (live.clock.clone(), live.playing.clone());
        for (i, panel) in view.panels.iter().enumerate().take(self.windows.len()) {
            let w = self.windows[i];
            conn.configure_window(w, &ConfigureWindowAux::new().x(panel.x as i32).y(panel.y as i32).stack_mode(StackMode::ABOVE))?;
            conn.map_window(w)?;
            let full = Rectangle { x: 0, y: 0, width: PANEL_W as u16, height: PANEL_H as u16 };
            conn.poly_fill_rectangle(w, self.bg, &[full])?;
            let edge = if view.grabbed == Some(i) { self.accent } else { self.muted };
            conn.poly_fill_rectangle(w, edge, &[Rectangle { x: 0, y: 0, width: 4, height: PANEL_H as u16 }])?;
            let body = match panel.kind {
                PanelKind::Clock => if live.clock.is_empty() { "--:--".to_string() } else { live.clock.clone() },
                PanelKind::NowPlaying => live.playing.clone(),
                PanelKind::QuickNote => "Pinch to start a note".into(),
                PanelKind::Tracking => "Pinch to open Gesture Control".into(),
            };
            conn.image_text8(w, self.text, 14, 22, fit(panel.kind.title(), 34).as_bytes())?;
            conn.image_text8(w, self.text, 14, 48, fit(&body, 34).as_bytes())?;
            let hint = if view.grabbed == Some(i) { "Release to drop" } else { "Pinch and move to drag" };
            conn.image_text8(w, self.dim_text, 14, 72, hint.as_bytes())?;
        }
        conn.flush()?;
        Ok(())
    }
}
