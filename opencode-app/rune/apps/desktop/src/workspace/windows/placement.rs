
use rune::{Display, WindowPlacement};

use super::store::Frame;

const DEFAULT_SIZE: (f32, f32) = (1280.0, 800.0);
const SETTINGS_DEFAULT_SIZE: (f32, f32) = (980.0, 720.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Normal {
    pub position: (i32, i32),
    pub size: (u32, u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Restored,
    Maximized,
    FullScreen { maximized: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Opening { mode: Mode, normal: Option<Normal> },
    Placed { mode: Mode, normal: Normal, display: Option<[i32; 4]> },
}

impl Default for Placement {
    fn default() -> Self {
        Placement::Opening { mode: Mode::Restored, normal: None }
    }
}

impl Placement {
    pub fn opening(frame: Option<&Frame>) -> Placement {
        let Some(f) = frame else { return Placement::default() };
        let mode = match (f.full_screen, f.maximized) {
            (true, maximized) => Mode::FullScreen { maximized },
            (false, true) => Mode::Maximized,
            (false, false) => Mode::Restored,
        };
        let normal = f.x.zip(f.y).map(|position| Normal { position, size: (f.width, f.height) });
        Placement::Opening { mode, normal }
    }

    pub fn step(self, p: WindowPlacement) -> (Placement, Option<Frame>) {
        if p.minimized {
            return (self, None);
        }
        let (was, before) = match self {
            Placement::Opening { mode, normal } => (mode, normal),
            Placement::Placed { mode, normal, .. } => (mode, Some(normal)),
        };
        let current = Normal { position: p.position, size: p.content_size };
        let restore = p.restore.map(|(position, size)| Normal { position, size });
        let (mode, normal) = match (p.full_screen, p.maximized) {
            (true, _) => (Mode::FullScreen { maximized: was_maximized(was) }, before.or(restore).unwrap_or(current)),
            (false, true) => (Mode::Maximized, restore.or(before).unwrap_or(current)),
            (false, false) => (Mode::Restored, current),
        };
        let display = p.display.map(|((x, y), (w, h))| [x, y, w as i32, h as i32]);
        let next = Placement::Placed { mode, normal, display };
        (next, Some(next.frame()))
    }

    fn frame(self) -> Frame {
        let Placement::Placed { mode, normal, display } = self else { return Frame::default() };
        Frame {
            x: Some(normal.position.0),
            y: Some(normal.position.1),
            width: normal.size.0,
            height: normal.size.1,
            maximized: was_maximized(mode),
            full_screen: matches!(mode, Mode::FullScreen { .. }),
            display,
        }
    }
}

fn was_maximized(mode: Mode) -> bool {
    matches!(mode, Mode::Maximized | Mode::FullScreen { maximized: true })
}

pub fn fit(f: Frame, displays: &[Display]) -> Option<Frame> {
    let (Some(fx), Some(fy)) = (f.x, f.y) else { return Some(f) };
    let bounds = |d: &Display| [d.position.0, d.position.1, d.size.0 as i32, d.size.1 as i32];
    let within = |b: [i32; 4], slack: i32| {
        fx >= b[0] - slack && fy >= b[1] - slack && fx + f.width as i32 <= b[0] + b[2] + slack && fy + f.height as i32 <= b[1] + b[3] + slack
    };
    let target = (f.maximized || f.full_screen).then(|| f.display.and_then(|saved| displays.iter().find(|d| bounds(d) == saved))).flatten();
    if let Some(target) = target.filter(|d| !within(bounds(d), 0)) {
        let [x, y, w, h] = bounds(target);
        let (width, height) = (f.width.min(w as u32), f.height.min(h as u32));
        return Some(Frame { x: Some(x + (w - width as i32) / 2), y: Some(y + (h - height as i32) / 2), width, height, ..f });
    }
    if displays.iter().any(|d| within(bounds(d), 16)) {
        return Some(f);
    }
    let primary = displays.iter().find(|d| d.primary).or(displays.first())?;
    let (w, h) = default_size(primary);
    let x = primary.position.0 + (primary.size.0 as i32 - w as i32).max(0) / 2;
    let y = primary.position.1 + (primary.size.1 as i32 - h as i32).max(0) / 2;
    Some(Frame { x: Some(x), y: Some(y), width: w, height: h, display: Some(bounds(primary)), ..f })
}

pub fn first(displays: &[Display]) -> Option<Frame> {
    let primary = displays.iter().find(|d| d.primary).or(displays.first())?;
    let (w, h) = default_size(primary);
    let x = primary.position.0 + (primary.size.0 as i32 - w as i32).max(0) / 2;
    let y = if cfg!(target_os = "macos") { primary.position.1 } else { primary.position.1 + (primary.size.1 as i32 - h as i32).max(0) / 2 };
    let display = [primary.position.0, primary.position.1, primary.size.0 as i32, primary.size.1 as i32];
    Some(Frame { x: Some(x), y: Some(y), width: w, height: h, display: Some(display), ..Frame::default() })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn settings_default(displays: &[Display]) -> Option<Frame> {
    let primary = displays.iter().find(|d| d.primary).or(displays.first())?;
    let (w, h) = size_on(primary, SETTINGS_DEFAULT_SIZE);
    let x = primary.position.0 + (primary.size.0 as i32 - w as i32).max(0) / 2;
    let y = primary.position.1 + (primary.size.1 as i32 - h as i32).max(0) / 2;
    let display = [primary.position.0, primary.position.1, primary.size.0 as i32, primary.size.1 as i32];
    Some(Frame { x: Some(x), y: Some(y), width: w, height: h, display: Some(display), ..Frame::default() })
}

fn default_size(d: &Display) -> (u32, u32) {
    size_on(d, DEFAULT_SIZE)
}

fn size_on(d: &Display, points: (f32, f32)) -> (u32, u32) {
    let px = |v: f32| (f64::from(v) * d.scale) as u32;
    (px(points.0).min(d.size.0), px(points.1).min(d.size.1))
}