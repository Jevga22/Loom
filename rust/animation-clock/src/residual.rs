pub fn spring(mass: f64, stiffness: f64, damping: f64, velocity: f64, at: f64) -> f64 {
    let ok = mass > 0.0 && stiffness > 0.0;
    if !ok {
        return 1.0;
    }
    let omega = (stiffness / mass).sqrt();
    let zeta = damping / (2.0 * (stiffness * mass).sqrt());
    1.0 - remaining(omega, zeta, velocity, at)
}

pub fn remaining(omega: f64, damping: f64, velocity: f64, time: f64) -> f64 {
    let ok = damping < 1.0;
    if !ok {
        return (-omega * time).exp() * (1.0 + (omega - velocity) * time);
    }
    let turn = omega * (1.0 - damping * damping).sqrt();
    (-damping * omega * time).exp()
        * ((turn * time).cos() + (damping * omega - velocity) / turn * (turn * time).sin())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResidualMotion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ResidualMotion {
    pub fn new(from: (f64, f64), to: (f64, f64), old: (f64, f64), new: (f64, f64)) -> Option<Self> {
        let motion = Self { x: from.0 - to.0, y: from.1 - to.1, width: old.0 - new.0, height: old.1 - new.1 };
        let starts = motion.moves() || motion.height != 0.0 || motion.width != 0.0;
        starts.then_some(motion)
    }

    pub fn moves(&self) -> bool {
        Self::shows(self.x) || Self::shows(self.y)
    }

    pub fn changes_height(&self) -> bool {
        Self::shows(self.height)
    }

    pub fn changes_width(&self) -> bool {
        Self::shows(self.width)
    }

    pub fn fold_offset(&mut self, earlier: (f64, f64), left: f64) {
        self.x += earlier.0 * left;
        self.y += earlier.1 * left;
    }

    pub fn fold_height(&mut self, earlier: f64, left: f64) {
        self.height += earlier * left;
    }

    pub fn fold_width(&mut self, earlier: f64, left: f64) {
        self.width += earlier * left;
    }

    pub fn shows(change: f64) -> bool {
        change.abs() > 0.001
    }

    pub fn elapsed(begin: f64, now: f64) -> f64 {
        if begin == 0.0 { 0.0 } else { now - begin }
    }

    pub fn disturbs(path: Option<&[u8]>) -> bool {
        path.is_some_and(|path| path.starts_with(b"position") || path.starts_with(b"bounds"))
    }
}
