/// A small xorshift generator: the weather needs uniform samples per frame, and the caller owns
/// the seed so a frame is reproducible.
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed.max(1) }
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// A uniform sample in `0.0..1.0`.
    pub fn next(&mut self) -> f64 {
        f64::from(self.next_u32() >> 8) / 16_777_216.0
    }
}
