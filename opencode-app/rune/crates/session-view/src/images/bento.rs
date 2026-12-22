
pub const BASE: f32 = 360.0;
const MAX_ROW: f32 = 420.0;
pub const GAP: f32 = 4.0;
pub const RADIUS: f32 = 10.0;

pub type Tile = [f32; 4];

pub fn tiles(sizes: &[(f32, f32)], width: f32) -> ((f32, f32), Vec<Tile>) {
    let aspect = |&(w, h): &(f32, f32)| (w / h.max(1.0)).clamp(0.4, 2.5);
    let aspects: Vec<f32> = sizes.iter().map(aspect).collect();
    let b = Block { width: width.max(BASE) };
    match sizes {
        [] => ((0.0, 0.0), Vec::new()),
        [(w, h)] => ((*w, *h), vec![[0.0, 0.0, *w, *h]]),
        [_, _, _] => b.hero(&aspects),
        _ => {
            let mut tiles = Vec::new();
            let mut y = 0.0;
            for (start, n) in rows(aspects.len()) {
                let h = b.justified(&aspects[start..start + n], y, &mut tiles);
                y += h + GAP;
            }
            ((b.width, y - GAP), tiles)
        }
    }
}

fn rows(n: usize) -> Vec<(usize, usize)> {
    let pairs = match n % 3 { _ if n <= 2 => 1, 0 => 0, 1 => 2, _ => 1 };
    let mut out = Vec::new();
    let mut at = 0;
    for _ in 0..pairs.min(n / 2) {
        out.push((at, 2));
        at += 2;
    }
    while at < n {
        let take = (n - at).min(3);
        out.push((at, take));
        at += take;
    }
    out
}

struct Block {
    width: f32,
}

impl Block {
    fn h(&self, at_base: f32) -> f32 {
        (at_base * self.width / BASE).min(MAX_ROW)
    }

    fn justified(&self, aspects: &[f32], y: f32, out: &mut Vec<Tile>) -> f32 {
        let room = self.width - GAP * (aspects.len() - 1) as f32;
        let sum: f32 = aspects.iter().sum();
        let ceiling = self.h(if aspects.len() == 2 { 240.0 } else { 170.0 });
        let h = (room / sum).clamp(self.h(96.0), ceiling).round();
        let mut x = 0.0;
        for (i, a) in aspects.iter().enumerate() {
            let w = if i + 1 == aspects.len() { self.width - x } else { (room * a / sum).round() };
            out.push([x, y, w, h]);
            x += w + GAP;
        }
        h
    }

    fn hero(&self, a: &[f32]) -> ((f32, f32), Vec<Tile>) {
        let width = self.width;
        if a[0] < 1.0 {
            let h = self.h(280.0).round();
            let big = (h * a[0]).clamp(width * 0.5, width * 0.62).round();
            let (x, w, half) = (big + GAP, width - big - GAP, ((h - GAP) / 2.0).round());
            ((width, h), vec![[0.0, 0.0, big, h], [x, 0.0, w, half], [x, half + GAP, w, h - half - GAP]])
        } else {
            let top = (width / a[0]).clamp(self.h(150.0), self.h(220.0)).round();
            let mut tiles = vec![[0.0, 0.0, width, top]];
            let below = self.justified(&a[1..], top + GAP, &mut tiles);
            ((width, top + GAP + below), tiles)
        }
    }
}