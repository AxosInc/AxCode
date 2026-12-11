
use rune_psychoscript::Data;

pub const AIM_TIMEOUT: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub row: String,
    pub side: rune::Side,
    pub data: Data,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Flyout {
    Closed { issued: u32 },
    Open { list: Row, issued: u32 },
    Aiming { list: Row, target: Row, attempt: u32, due: f64 },
}

impl Default for Flyout {
    fn default() -> Self {
        Flyout::Closed { issued: 0 }
    }
}

pub enum FlyoutEvent {
    Entered(Row),
    Activated(Row),
    Moved { row: Row, aiming: bool, now: f64 },
    Settled,
    AimDue { attempt: u32 },
    Close,
}

#[derive(Default)]
pub struct FlyoutEffect {
    pub changed: bool,
    pub wake_at: Option<f64>,
}

impl Flyout {
    pub fn step(self, event: FlyoutEvent) -> (Flyout, FlyoutEffect) {
        let shown = self.row().map(str::to_owned);
        let (next, wake_at) = match (self, event) {
            (Flyout::Closed { issued }, FlyoutEvent::Entered(list) | FlyoutEvent::Activated(list)) => (Flyout::Open { list, issued }, None),
            (state @ Flyout::Closed { .. }, _) => (state, None),
            (state, FlyoutEvent::Close) => (Flyout::Closed { issued: state.issued() }, None),
            (state, FlyoutEvent::Settled) => (state.settle(), None),
            (state, FlyoutEvent::Entered(_)) => (state, None),
            (state, FlyoutEvent::Activated(row)) => (state.show(row), None),
            (Flyout::Aiming { target, attempt, .. }, FlyoutEvent::AimDue { attempt: due }) if attempt == due => (Flyout::Open { list: target, issued: attempt }, None),
            (state, FlyoutEvent::AimDue { .. }) => (state, None),
            (state, FlyoutEvent::Moved { row, .. }) if state.row() == Some(row.row.as_str()) => (state.settle(), None),
            (state, FlyoutEvent::Moved { row, aiming: true, now }) => {
                let due = now + AIM_TIMEOUT;
                (state.aim(row, due), Some(due))
            }
            (state, FlyoutEvent::Moved { row, aiming: false, .. }) => (state.show(row), None),
        };
        let changed = next.row() != shown.as_deref();
        (next, FlyoutEffect { changed, wake_at })
    }

    pub fn row(&self) -> Option<&str> {
        self.list().map(|l| l.row.as_str())
    }

    pub fn list(&self) -> Option<&Row> {
        match self {
            Flyout::Open { list, .. } | Flyout::Aiming { list, .. } => Some(list),
            Flyout::Closed { .. } => None,
        }
    }

    pub fn due(&self) -> Option<(u32, f64)> {
        match self {
            Flyout::Aiming { attempt, due, .. } => Some((*attempt, *due)),
            _ => None,
        }
    }

    fn issued(&self) -> u32 {
        match self {
            Flyout::Closed { issued } | Flyout::Open { issued, .. } => *issued,
            Flyout::Aiming { attempt, .. } => *attempt,
        }
    }

    fn settle(self) -> Flyout {
        match self {
            Flyout::Aiming { list, attempt, .. } => Flyout::Open { list, issued: attempt },
            state => state,
        }
    }

    fn show(self, row: Row) -> Flyout {
        let issued = self.issued();
        Flyout::Open { list: row, issued }
    }

    fn aim(self, target: Row, due: f64) -> Flyout {
        match self {
            Flyout::Aiming { list, target: t, attempt, .. } if t.row == target.row => Flyout::Aiming { list, target, attempt, due },
            Flyout::Aiming { list, attempt, .. } => Flyout::Aiming { list, target, attempt: attempt + 1, due },
            Flyout::Open { list, issued } => Flyout::Aiming { list, target, attempt: issued + 1, due },
            closed => closed,
        }
    }
}

pub fn inside_triangle(point: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (point[1] - p[1]) - (q[1] - p[1]) * (point[0] - p[0]);
    let sides = [side(a, b), side(b, c), side(c, a)];
    sides.iter().all(|v| *v >= 0.0) || sides.iter().all(|v| *v <= 0.0)
}

#[derive(Default)]
pub struct Aim {
    pub trail: std::cell::Cell<[f32; 4]>,
    pub list: std::cell::Cell<Option<[f32; 4]>>,
    pub rows: std::cell::RefCell<std::collections::HashMap<String, [f32; 4]>>,
}

impl Aim {
    pub fn point(&self, row: &str, local: [f32; 2]) -> Option<[f32; 2]> {
        self.rows.borrow().get(row).map(|r| [r[0] + local[0], r[1] + local[1]])
    }

    pub fn step(&self, point: [f32; 2]) {
        let [x, y, _, _] = self.trail.get();
        if (point[0] - x).hypot(point[1] - y) >= 2.0 {
            self.trail.set([point[0], point[1], x, y]);
        }
    }

    pub fn heading(&self, point: [f32; 2], side: rune::Side) -> bool {
        let Some([x, y, w, h]) = self.list.get() else { return false };
        let [_, _, px, py] = self.trail.get();
        let edge = if side == rune::Side::Left { x + w } else { x };
        inside_triangle(point, [px, py], [edge, y - 8.0], [edge, y + h + 8.0])
    }
}

#[derive(Default)]
pub enum Overlay {
    #[default]
    Closed,
    Popover {
        plugin: std::rc::Rc<str>,
        id: String,
        anchor: String,
        side: rune::Side,
        align: rune::Align,
        gap: f32,
        data: Data,
        flyout: Box<Flyout>,
        back: Option<String>,
    },
    PillMenu {
        plugin: std::rc::Rc<str>,
        id: String,
        anchor: String,
        data: Data,
    },
}

impl Overlay {
    pub fn popover_open(&self, plugin: &str, id: &str) -> bool {
        match self {
            Overlay::Popover { plugin: p, id: i, flyout, .. } if &**p == plugin => {
                i == id || flyout.list().is_some_and(|l| l.id == id)
            }
            _ => false,
        }
    }

    pub fn flyout_row(&self, plugin: &str) -> Option<&str> {
        match self {
            Overlay::Popover { plugin: p, flyout, .. } if &**p == plugin => flyout.row(),
            _ => None,
        }
    }

    pub fn flyout_list(&self) -> Option<&Row> {
        match self {
            Overlay::Popover { flyout, .. } => flyout.list(),
            _ => None,
        }
    }

    pub fn flyout_due(&self) -> bool {
        matches!(self, Overlay::Popover { flyout, .. } if flyout.due().is_some())
    }

    pub fn pill_open(&self, plugin: &str, id: &str) -> bool {
        matches!(self, Overlay::PillMenu { plugin: p, id: i, .. } if &**p == plugin && i == id)
    }

    pub fn is_open(&self) -> bool {
        !matches!(self, Overlay::Closed)
    }

    pub fn close_for(&mut self, plugin: &str) {
        if matches!(self, Overlay::Popover { plugin: p, .. } | Overlay::PillMenu { plugin: p, .. } if &**p == plugin) {
            *self = Overlay::Closed;
        }
    }
}