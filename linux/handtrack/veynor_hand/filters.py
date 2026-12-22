"""One Euro filter: smooth when the hand is still, responsive when it moves fast.

Casiez, Roussel & Vogel, CHI 2012. Much less lag than a plain moving average at the same smoothness.
"""
import math


class OneEuro:
    def __init__(self, min_cutoff: float = 1.4, beta: float = 0.03, d_cutoff: float = 1.0):
        self.min_cutoff = min_cutoff
        self.beta = beta
        self.d_cutoff = d_cutoff
        self.x = None
        self.dx = 0.0
        self.t = None

    @staticmethod
    def _alpha(cutoff: float, dt: float) -> float:
        tau = 1.0 / (2 * math.pi * cutoff)
        return 1.0 / (1.0 + tau / dt)

    def reset(self):
        self.x = None
        self.t = None
        self.dx = 0.0

    def __call__(self, x: float, t: float) -> float:
        if self.x is None or self.t is None or t <= self.t:
            self.x, self.t = x, t
            return x
        dt = t - self.t
        dx = (x - self.x) / dt
        a_d = self._alpha(self.d_cutoff, dt)
        self.dx = a_d * dx + (1 - a_d) * self.dx
        cutoff = self.min_cutoff + self.beta * abs(self.dx)
        a = self._alpha(cutoff, dt)
        self.x = a * x + (1 - a) * self.x
        self.t = t
        return self.x


class OneEuro2D:
    def __init__(self, min_cutoff: float, beta: float):
        self.fx = OneEuro(min_cutoff, beta)
        self.fy = OneEuro(min_cutoff, beta)

    def reset(self):
        self.fx.reset()
        self.fy.reset()

    def tune(self, min_cutoff: float, beta: float):
        for f in (self.fx, self.fy):
            f.min_cutoff, f.beta = min_cutoff, beta

    def __call__(self, x: float, y: float, t: float):
        return self.fx(x, t), self.fy(y, t)
