use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use rune::{El, Live};

#[derive(Default)]
pub struct Recall {
    marks: RefCell<HashMap<String, Rc<Marks>>>,
}

const ROWS_KEPT: usize = 256;
const ROWS_MAX: usize = 2 * ROWS_KEPT;

type RowMarks = HashMap<String, (Live<[f32; 4]>, u64)>;

pub struct Marks {
    view: Live<[f32; 4]>,
    rows: RefCell<RowMarks>,
    touched: Cell<u64>,
    visible: RefCell<Vec<String>>,
}

impl Recall {
    pub fn marks(&self, session: &str) -> Rc<Marks> {
        self.marks.borrow_mut().entry(session.to_owned()).or_insert_with(|| Rc::new(Marks {
            view: Live::new([0.0; 4]),
            rows: RefCell::default(),
            touched: Cell::new(0),
            visible: RefCell::default(),
        })).clone()
    }

    pub fn place(&self, session: &str) -> Option<(String, f32)> {
        self.drawn_place(session).map(|(key, row_y, view_y)| (key, row_y - view_y))
    }

    pub fn screen_place(&self, session: &str) -> Option<(String, f32)> {
        self.drawn_place(session).map(|(key, row_y, _)| (key, row_y))
    }

    fn drawn_place(&self, session: &str) -> Option<(String, f32, f32)> {
        let marks = self.marks.borrow().get(session)?.clone();
        let [_, top, _, h] = marks.view.get();
        if h <= 0.0 { return None; }
        let rows = marks.rows.borrow();
        marks.visible.borrow().iter().find_map(|key| {
            let [_, y, _, h] = rows.get(key)?.0.get();
            (h > 0.0 && y + h > top + 0.5).then(|| (key.clone(), y, top))
        })
    }

    pub fn forget(&self, session: &str) {
        self.marks.borrow_mut().remove(session);
    }

    pub fn sessions(&self) -> Vec<String> {
        self.marks.borrow().keys().cloned().collect()
    }

    pub fn retain(&self, keep: &dyn Fn(&str) -> bool) {
        self.marks.borrow_mut().retain(|id, _| keep(id));
    }
}

impl Marks {
    pub fn view(&self, el: El) -> El {
        el.drawn_rect_into(&self.view)
    }

    pub fn height(&self, key: &str) -> Option<f32> {
        let rows = self.rows.borrow();
        let [_, _, _, h] = rows.get(key)?.0.get();
        (h > 0.0).then_some(h)
    }

    pub fn row(&self, key: &str, el: El) -> El {
        let at = self.touch();
        let mut rows = self.rows.borrow_mut();
        if let Some((live, when)) = rows.get_mut(key) {
            *when = at;
            return el.drawn_rect_into(live);
        }
        el.drawn_rect_into(&rows.entry(key.to_owned()).or_insert_with(|| (Live::new([0.0; 4]), at)).0)
    }

    fn touch(&self) -> u64 {
        let at = self.touched.get() + 1;
        self.touched.set(at);
        at
    }

    pub fn visible(&self) -> Vec<String> {
        self.visible.borrow().clone()
    }

    pub fn shown<'a>(&self, keys: impl Iterator<Item = &'a str> + Clone) {
        let mut visible = self.visible.borrow_mut();
        if visible.iter().map(String::as_str).eq(keys.clone()) {
            return;
        }
        visible.clear();
        visible.extend(keys.map(str::to_owned));
        let at = self.touch();
        let mut rows = self.rows.borrow_mut();
        for key in visible.iter() {
            if let Some((_, when)) = rows.get_mut(key) { *when = at; }
        }
        if rows.len() > ROWS_MAX {
            let mut whens: Vec<u64> = rows.values().map(|(_, when)| *when).collect();
            let cut = whens.len() - ROWS_KEPT;
            let (_, oldest_kept, _) = whens.select_nth_unstable(cut);
            let oldest_kept = *oldest_kept;
            rows.retain(|_, (_, when)| *when >= oldest_kept);
        }
    }
}