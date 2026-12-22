"""Hand geometry on MediaPipe's 21 landmarks. Pure math, no camera or ML imports, so it is testable.

Coordinates are normalized to the (mirrored) picture: x, y in 0..1, z roughly in the same scale,
negative = toward the camera. Everything is measured in "hand sizes" (wrist to middle-finger base),
so it works the same near or far from the camera.
"""
import math
from dataclasses import dataclass

WRIST = 0
THUMB_CMC, THUMB_MCP, THUMB_IP, THUMB_TIP = 1, 2, 3, 4
INDEX_MCP, INDEX_PIP, INDEX_DIP, INDEX_TIP = 5, 6, 7, 8
MIDDLE_MCP, MIDDLE_PIP, MIDDLE_TIP = 9, 10, 12
RING_MCP, RING_PIP, RING_TIP = 13, 14, 16
PINKY_MCP, PINKY_PIP, PINKY_TIP = 17, 18, 20


@dataclass
class Hand:
    points: list            # 21 (x, y, z) tuples
    side: str               # 'Left' or 'Right' (the user's hand, after mirroring)
    score: float = 1.0


def dist(a, b) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def size(hand: Hand) -> float:
    return dist(hand.points[WRIST], hand.points[MIDDLE_MCP]) or 1e-6


def pinch_gap(hand: Hand) -> float:
    """Thumb tip to index tip, in hand sizes. 0 = touching."""
    return dist(hand.points[THUMB_TIP], hand.points[INDEX_TIP]) / size(hand)


def finger_out(hand: Hand, tip: int, pip: int) -> bool:
    """A finger is out when its tip is clearly further from the wrist than its middle joint."""
    w = hand.points[WRIST]
    return dist(hand.points[tip], w) > dist(hand.points[pip], w) * 1.15


def fingers_out(hand: Hand) -> list:
    return [finger_out(hand, INDEX_TIP, INDEX_PIP), finger_out(hand, MIDDLE_TIP, MIDDLE_PIP),
            finger_out(hand, RING_TIP, RING_PIP), finger_out(hand, PINKY_TIP, PINKY_PIP)]


def thumb_out(hand: Hand) -> bool:
    """Thumb clearly away from the index finger's base (sticking out sideways)."""
    return dist(hand.points[THUMB_TIP], hand.points[INDEX_MCP]) / size(hand) > 0.75


def is_fist(hand: Hand) -> bool:
    """A deliberate fist: all four fingertips pulled in close to the wrist. Thumb ignored (the
    tracker often places a tucked thumb slightly out); a relaxed half-curled hand does not count."""
    w = hand.points[WRIST]
    return all(dist(hand.points[tip], w) < dist(hand.points[mcp], w) * 1.1
               for tip, mcp in ((INDEX_TIP, INDEX_MCP), (MIDDLE_TIP, MIDDLE_MCP), (RING_TIP, RING_MCP), (PINKY_TIP, PINKY_MCP)))


def is_open_palm(hand: Hand) -> bool:
    return all(fingers_out(hand)) and pinch_gap(hand) > 0.6


def palm_facing_camera(hand: Hand) -> bool:
    """True when the palm (not the back of the hand) faces the camera.

    In the mirrored picture (like a mirror), with the hand upright, a right palm facing the camera
    has the index base on the LEFT of the pinky base; a left palm has it on the right. The sign of
    the 2D cross product of wrist->index base and wrist->pinky base gives the same answer at any
    rotation (y grows downward): positive for a right palm, negative for a left palm.
    """
    w, i, p = hand.points[WRIST], hand.points[INDEX_MCP], hand.points[PINKY_MCP]
    cross = (i[0] - w[0]) * (p[1] - w[1]) - (i[1] - w[1]) * (p[0] - w[0])
    return cross > 0 if hand.side == 'Right' else cross < 0


def is_thumb_only(hand: Hand) -> bool:
    """Thumbs-up / thumbs-sideways: thumb out, other four fingers curled."""
    return thumb_out(hand) and not any(fingers_out(hand))


def index_depth(hand: Hand) -> float:
    """How far the index tip is in front of the index base, in hand sizes (positive = toward camera)."""
    return (hand.points[INDEX_MCP][2] - hand.points[INDEX_TIP][2]) / size(hand)
