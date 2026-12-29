use crate::Matrix;

pub(crate) struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 ^ self.0 >> 29
    }
    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
    pub fn part(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.
    }
    pub fn signed(&mut self, reach: f32) -> f32 {
        (self.part() * 2. - 1.) * reach
    }
    pub fn point<const N: usize>(&mut self, reach: f32) -> [f32; N] {
        std::array::from_fn(|_| self.signed(reach))
    }
}

pub(crate) fn ortho(width: f32, height: f32, near: f32, far: f32) -> Matrix {
    let z = 1. / (near - far);
    [[1. / width, 0., 0., 0.], [0., 1. / height, 0., 0.], [0., 0., z, 0.], [0., 0., near * z, 1.]]
}
