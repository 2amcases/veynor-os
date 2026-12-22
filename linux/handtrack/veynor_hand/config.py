"""Settings for Veynor Hand. Saved as JSON in ~/.config/veynor-hand/settings.json.

Every threshold lives here, so tuning never means editing gesture code.
"""
import json
import os
from dataclasses import asdict, dataclass, field, fields
from pathlib import Path

CONFIG_DIR = Path(os.environ.get('XDG_CONFIG_HOME', Path.home() / '.config')) / 'veynor-hand'
CONFIG_PATH = CONFIG_DIR / 'settings.json'


@dataclass
class Settings:
    # Camera: a device index ("0" = /dev/video0) or a stream URL, for example the Mac webcam
    # streamed into the VM: "http://192.168.64.1:8090/cam.mjpg"
    camera: str = '0'
    width: int = 640
    height: int = 480
    fps: int = 30
    mirror: bool = True                  # flip the picture so moving right moves the cursor right
    rotation: str = 'none'               # camera mounted sideways or upside down: 'none', 'cw', 'ccw', '180'
    detect_confidence: float = 0.6       # hand detection (higher = fewer false hands, may miss some)
    track_confidence: float = 0.5        # tracking between frames
    hand: str = 'right'                  # hand that drives the cursor: 'right', 'left' or 'any'

    # Cursor
    sensitivity: float = 1.0             # extra gain on top of calibration (1 = calibrated box fills the screen)
    deadzone_px: float = 2.5             # ignore movements smaller than this (stops jitter at rest)
    smooth_min_cutoff: float = 1.4       # One Euro filter: lower = smoother at rest, more lag
    smooth_beta: float = 0.03            # One Euro filter: higher = less lag when moving fast
    # Camera-space box (0..1) that maps to the whole screen: x0, y0, x1, y1. Set by calibration.
    calibration: list = field(default_factory=lambda: [0.2, 0.15, 0.8, 0.75])

    # Pinch (thumb tip to index tip, in hand sizes). Two thresholds = hysteresis, so it doesn't flicker.
    pinch_on: float = 0.30
    pinch_off: float = 0.45
    click_max_ms: int = 350              # a pinch released sooner than this, without moving, is a click
    drag_start_px: float = 28            # move this far while pinched to start a drag
    scroll_hold_ms: int = 450            # pinch and hold still this long, then move = scroll
    scroll_px_per_tick: float = 24       # cursor-pixels of hand movement per scroll wheel tick

    palm_hold_ms: int = 1000             # open palm facing the camera, held still = launcher
    fist_hold_ms: int = 1200             # fist held = pause / resume tracking
    swipe_min_speed: float = 2.2         # thumb swipe: hand sizes per second
    swipe_min_dist: float = 0.9          # thumb swipe: hand sizes
    zoom_step: float = 0.12              # two-hand pinch: 12% distance change = one zoom step
    cooldown_ms: int = 800               # after a launcher / swipe / pause, before the next one

    direct_touch: bool = False           # air-tap mode: push your index finger toward the screen to click
    air_tap_depth: float = 0.35          # how far forward (hand sizes) counts as a tap
    air_tap_max_ms: int = 350

    lighting_compensation: bool = True   # brighten dim pictures before tracking
    dark_threshold: float = 60.0         # mean brightness (0-255) below this shows the "too dark" warning

    # What gestures do. Defaults fit XFCE + Veynor.
    launcher_command: list = field(default_factory=lambda: [str(Path.home() / '.local/bin/veynor-workspace'), 'search'])
    workspace_next_keys: str = 'ctrl+alt+Right'
    workspace_prev_keys: str = 'ctrl+alt+Left'
    zoom_in_keys: str = 'ctrl+plus'
    zoom_out_keys: str = 'ctrl+minus'

    backend: str = 'auto'                # input: 'auto', 'xlib', 'xdotool', 'ydotool', 'dry-run'
    start_active: bool = False           # when started at login, begin paused until you resume
    overlay: bool = False                # debug window with the hand skeleton


def load(path: Path = CONFIG_PATH) -> Settings:
    settings = Settings()
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError):
        return settings
    known = {f.name: f for f in fields(Settings)}
    for key, value in data.items():
        if key in known and isinstance(value, type(getattr(settings, key))):
            setattr(settings, key, value)
    return settings


def save(settings: Settings, path: Path = CONFIG_PATH) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix('.tmp')
    tmp.write_text(json.dumps(asdict(settings), indent=2))
    tmp.replace(path)
