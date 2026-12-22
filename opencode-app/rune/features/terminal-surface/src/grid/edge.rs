
pub const EDGE: f32 = 30.0;
pub const LINES: isize = 3;
pub const STEP_SECS: f64 = 0.05;

pub fn edge_dir(y: f32, height: f32) -> i8 {
    if y < EDGE {
        return -1;
    }
    if y > height - EDGE {
        return 1;
    }
    0
}