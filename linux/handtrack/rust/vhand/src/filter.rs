//! One Euro filter (Casiez et al., CHI 2012): smooth at rest, little lag when moving fast.

#[derive(Clone, Debug)]
pub struct OneEuro {
    pub min_cutoff: f32,
    pub beta: f32,
    d_cutoff: f32,
    x: Option<f32>,
    dx: f32,
    t: f64,
}

impl OneEuro {
    pub fn new(min_cutoff: f32, beta: f32) -> Self {
        Self { min_cutoff, beta, d_cutoff: 1.0, x: None, dx: 0.0, t: 0.0 }
    }
    fn alpha(cutoff: f32, dt: f32) -> f32 {
        let tau = 1.0 / (2.0 * std::f32::consts::PI * cutoff);
        1.0 / (1.0 + tau / dt)
    }
    pub fn reset(&mut self) {
        self.x = None;
        self.dx = 0.0;
    }
    pub fn step(&mut self, x: f32, t: f64) -> f32 {
        let Some(prev) = self.x else {
            self.x = Some(x);
            self.t = t;
            return x;
        };
        if t <= self.t {
            return prev;
        }
        let dt = (t - self.t) as f32;
        let a_d = Self::alpha(self.d_cutoff, dt);
        self.dx = a_d * ((x - prev) / dt) + (1.0 - a_d) * self.dx;
        let a = Self::alpha(self.min_cutoff + self.beta * self.dx.abs(), dt);
        let v = a * x + (1.0 - a) * prev;
        self.x = Some(v);
        self.t = t;
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooths_jitter_and_follows_motion() {
        let mut f = OneEuro::new(1.4, 0.03);
        let out: Vec<f32> = (0..60).map(|i| f.step(500.0 + if i % 2 == 0 { -3.0 } else { 3.0 }, i as f64 / 30.0)).collect();
        let tail = &out[30..];
        assert!(tail.iter().cloned().fold(f32::MIN, f32::max) - tail.iter().cloned().fold(f32::MAX, f32::min) < 3.0);
        let mut g = OneEuro::new(1.4, 0.03);
        let mut v = 0.0;
        for i in 0..30 {
            v = g.step(i as f32 * 30.0, i as f64 / 30.0);
        }
        assert!(v > 29.0 * 30.0 * 0.8);
    }
}
