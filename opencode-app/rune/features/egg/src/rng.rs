
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fork {
    Unseeded,
    X64(u64),
    X32(u32),
}

impl Fork {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        match self {
            Fork::X32(s) => {
                let mut x = *s;
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                *s = if x == 0 { 1 } else { x };
                f64::from(x) / 4_294_967_296.0
            }
            Fork::X64(s) => {
                *s ^= *s >> 12;
                *s ^= *s << 25;
                *s ^= *s >> 27;
                (s.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
            }
            Fork::Unseeded => {
                *self = Fork::X64(1);
                self.next()
            }
        }
    }
}

thread_local! {
    static STREAM: Cell<Fork> = const { Cell::new(Fork::Unseeded) };
    static DRAWN: Cell<u64> = const { Cell::new(0) };
}

pub fn drawn() -> u64 {
    DRAWN.with(Cell::get)
}

#[derive(Clone, Copy, Debug)]
pub struct Rng(());

impl Rng {
    pub fn new(seed: u64) -> Rng {
        STREAM.with(|s| {
            if s.get() == Fork::Unseeded {
                let proof = crate::arg("--egg-seed").and_then(|v| v.parse::<u32>().ok());
                s.set(proof.map_or(Fork::X64(seed | 1), Fork::X32));
            }
        });
        Rng(())
    }

    pub fn shared() -> Rng {
        Rng(())
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        STREAM.with(|s| {
            let mut f = s.get();
            let v = f.next();
            s.set(f);
            DRAWN.with(|d| d.set(d.get() + 1));
            v
        })
    }
}

pub fn take(n: usize) -> Fork {
    STREAM.with(|s| {
        let fork = s.get();
        let mut f = fork;
        for _ in 0..n {
            f.next();
        }
        s.set(f);
        DRAWN.with(|d| d.set(d.get() + n as u64));
        fork
    })
}