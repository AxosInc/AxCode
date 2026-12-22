
use opencode_i18n::t;
use rune::{Align, Cursor, Drag, El, KeyEvent, Phase, PointerPress, PopupAnchor, Tx, col, el, row};
use rune_psychoscript::NodeArgs;

use super::p;
use crate::App;
use crate::keymap::Bind;
use crate::popup::{self, Item, Menu};
use crate::review::chrome;

pub const DEFAULT_W: f32 = 240.0;
pub const MIN_W: f32 = 200.0;
pub const MAX_W: f32 = 480.0;
pub const SINGLE_PANE_W: f32 = 420.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Resize {
    #[default]
    Idle,
    Dragging { from: f32, was: Option<f32> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizeEvent {
    Down { width: f32 },
    Move { dx: f32, min: f32, max: f32 },
    Up { cancelled: bool },
    Reset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Start,
    End,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Start => "start",
            Side::End => "end",
        }
    }

    pub fn parse(name: &str) -> Side {
        if name == "end" { Side::End } else { Side::Start }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NarrowPane {
    #[default]
    Main,
    Sidebar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelSidebar {
    pub opened: bool,
    pub width: Option<f32>,
    pub side: Side,
    pub resize: Resize,
    pub narrow_pane: NarrowPane,
}

impl Default for PanelSidebar {
    fn default() -> Self {
        Self { opened: true, width: None, side: Side::Start, resize: Resize::Idle, narrow_pane: NarrowPane::Main }
    }
}

impl PanelSidebar {
    pub fn load() -> Self {
        let v = crate::storage::json("opencode.global.dat", "review-panel-v2").unwrap_or_default();
        Self {
            opened: v["sidebarOpened"].as_bool().unwrap_or(true),
            width: v["sidebarWidth"].as_f64().map(|w| (w as f32).clamp(MIN_W, MAX_W)),
            side: Side::parse(v["sidebarSide"].as_str().unwrap_or_default()),
            resize: Resize::Idle,
            narrow_pane: NarrowPane::Main,
        }
    }

    fn save(&self) {
        if crate::attended() {
            crate::storage::set_json("opencode.global.dat", "review-panel-v2", &serde_json::json!({ "sidebarOpened": self.opened, "sidebarWidth": self.width.unwrap_or(DEFAULT_W), "sidebarSide": self.side.name() }));
        }
    }

    pub fn is_single_pane(pane_w: f32) -> bool {
        pane_w > 0.0 && pane_w < SINGLE_PANE_W
    }

    pub fn is_opened(&self, pane_w: f32) -> bool {
        if Self::is_single_pane(pane_w) {
            self.narrow_pane == NarrowPane::Sidebar
        } else {
            self.opened
        }
    }

    pub fn toggle(&mut self) {
        self.opened = !self.opened;
        self.save();
    }

    pub fn toggle_for(&mut self, pane_w: f32) {
        if Self::is_single_pane(pane_w) {
            self.narrow_pane = match self.narrow_pane {
                NarrowPane::Main => NarrowPane::Sidebar,
                NarrowPane::Sidebar => NarrowPane::Main,
            };
            return;
        }
        self.toggle();
    }

    pub fn close_narrow(&mut self) {
        self.narrow_pane = NarrowPane::Main;
    }

    pub fn move_to(&mut self, side: Side) {
        if self.side != side {
            self.side = side;
            self.save();
        }
    }

    pub fn step(&mut self, event: ResizeEvent) {
        let before = self.width;
        self.step_resize(event);
        if self.resize == Resize::Idle && self.width != before || matches!(event, ResizeEvent::Up { cancelled: false }) {
            self.save();
        }
    }

    fn step_resize(&mut self, event: ResizeEvent) {
        self.resize = match (self.resize, event) {
            (_, ResizeEvent::Down { width }) => Resize::Dragging { from: width, was: self.width },
            (Resize::Dragging { from, was }, ResizeEvent::Move { dx, min, max }) => {
                self.width = Some((from + dx).clamp(min, max));
                Resize::Dragging { from, was }
            }
            (Resize::Dragging { was, .. }, ResizeEvent::Up { cancelled: true }) => {
                self.width = was;
                Resize::Idle
            }
            (_, ResizeEvent::Reset) => {
                self.width = None;
                Resize::Idle
            }
            (_, ResizeEvent::Up { .. }) | (Resize::Idle, ResizeEvent::Move { .. }) => Resize::Idle,
        };
    }
}

pub(crate) fn current_panel_width(app: &App) -> f32 {
    let active = app.plugins.panel_width.get();
    if active > 0.0 {
        return active;
    }
    let last = app.plugins.last_sidebar_panel_w.get();
    if last > 0.0 {
        return last;
    }
    let laid_w = app.kernel.slots.get(&crate::panels::SIDE).laid_w.get();
    app.side_width(laid_w)
}

fn toggle(s: &mut App, tx: &mut Tx) {
    let pane_w = current_panel_width(s);
    toggle_for_width(s, pane_w, tx);
}

fn toggle_for_width(s: &mut App, pane_w: f32, tx: &mut Tx) {
    tx.instant();
    s.workspace_panes.panel_sidebar.toggle_for(pane_w);
    crate::plugin_host::bump();
}

fn open_side_menu(s: &mut App, at: PointerPress, tx: &mut Tx) {
    open_side_menu_at(s, at.into(), tx);
}

fn open_side_menu_at(s: &mut App, anchor: PopupAnchor, tx: &mut Tx) {
    let rtl = opencode_i18n::direction() == opencode_i18n::Direction::Rtl;
    let right = (s.workspace_panes.panel_sidebar.side == Side::End) != rtl;
    let edges = Menu::new(t!("ui.sessionReviewV2.sidebarPosition"))
        .item(Item::new("left", t!("ui.sessionReviewV2.sidebarPosition.left")).radio(!right))
        .item(Item::new("right", t!("ui.sessionReviewV2.sidebarPosition.right")).radio(right));
    let menu = Menu::new(t!("ui.sessionReviewV2.sidebarPosition"))
        .align(Align::Start)
        .submenu("position", t!("ui.sessionReviewV2.sidebarPosition"), edges);
    tx.instant();
    popup::open(s, menu, anchor, tx, move |s: &mut App, picked, tx| {
        let right = match picked {
            Some("left") => false,
            Some("right") => true,
            _ => return,
        };
        tx.instant();
        s.workspace_panes.panel_sidebar.move_to(if right != rtl { Side::End } else { Side::Start });
        crate::plugin_host::bump();
    });
}

pub fn key(app: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !Bind::TreeToggle.matches_tx(ev, tx) || !(app.is_review_active() || app.active_file_tab().is_some()) || app.new_tab_covers_active() {
        return false;
    }
    toggle(app, tx);
    true
}

pub fn view(a: &mut NodeArgs) -> Result<El, String> {
    crate::plugin_host::cx::with_app(|app| {
        let pal = p(a);
        let id = a.string("id").unwrap_or("panel").to_owned();
        let min = a.number("minWidth").map_or(MIN_W, |n| n as f32);
        let max = a.number("maxWidth").map_or(MAX_W, |n| n as f32).max(min);
        let default = a.number("width").map_or(DEFAULT_W, |n| n as f32);
        let mut children = std::mem::take(&mut a.children).into_iter();
        let (side, main) = (children.next().unwrap_or_else(el), children.next().unwrap_or_else(el));
        let st = &app.workspace_panes.panel_sidebar;
        let pane_w = current_panel_width(app);
        app.plugins.last_sidebar_panel_w.set(pane_w);
        let single_pane = PanelSidebar::is_single_pane(pane_w);
        let locked = a.flag("locked");
        let opened = st.is_opened(pane_w) || locked;
        let w = st.width.unwrap_or(default).clamp(min, max);
        let at = st.side;
        let mut body = row().key(format!("{id}-body")).w_full().grow(1.0).min_h(0.0).clip_soft(0.0);
        let main = col().key(format!("{id}-main")).grow(1.0).min_w(0.0).h_full().clip_soft(0.0).child(main);
        let edge = match at {
            Side::Start => [0.0, 1.0, 0.0, 0.0],
            Side::End => [0.0, 0.0, 0.0, 1.0],
        };
        let sidebar = opened.then(|| {
            let base = col()
                .key(format!("{id}-sidebar"))
                .h_full()
                .fill(pal.bg_base)
                .clip_soft(0.0)
                .on_secondary_press(|s: &mut App, at: PointerPress, tx: &mut Tx| {
                    if !tx.by_keys() {
                        open_side_menu(s, at, tx);
                    }
                });
            if single_pane {
                base.w_full().grow(1.0).min_w(0.0).child(side)
            } else {
                base.w(w).border_sides(edge, pal.border).border_layout().child(side)
            }
        });
        if single_pane {
            body = if let Some(sidebar) = sidebar { body.child(sidebar) } else { body.child(main) };
        } else {
            body = match at {
                Side::Start => body.children(sidebar).child(main),
                Side::End => body.child(main).children(sidebar),
            };
            if opened {
                let resize_inputs = (w.to_bits(), min.to_bits(), max.to_bits(), at);
                body = body.child(rune::memo(format!("{id}-sidebar-resize"), resize_inputs, || handle(w, min, max, at)));
            }
        }
        let toggle_key = crate::plugin_host::icons::intern(&format!("{id}-tree-toggle"));
        col()
            .key(format!("{id}-panel"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .fill(pal.bg_base)
            .child(body)
            .child(
                chrome::sidebar_toggle(&pal, toggle_key, opened, locked, at == Side::End, move |s: &mut App, tx: &mut Tx| {
                    toggle_for_width(s, pane_w, tx);
                })
                    .on_secondary_press(move |s: &mut App, at: PointerPress, tx: &mut Tx| {
                        let anchor = if tx.by_keys() { PopupAnchor::Key(toggle_key.to_owned()) } else { at.into() };
                        open_side_menu_at(s, anchor, tx);
                    }),
            )
    })
    .ok_or_else(|| "ui.panelSidebar draws only in a render".into())
}

fn handle(width: f32, min: f32, max: f32, at: Side) -> El {
    let pinned = match at {
        Side::Start => el().pin(Some(width - 4.0), Some(0.0), None, Some(0.0)),
        Side::End => el().pin(None, Some(0.0), Some(width - 4.0), Some(0.0)),
    };
    pinned
        .w(8.0)
        .cursor(Cursor::ResizeColumn)
        .on_double_press_tx(|s: &mut App, tx: &mut Tx| {
            tx.instant();
            s.workspace_panes.panel_sidebar.step(ResizeEvent::Reset);
        })
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
            tx.instant();
            let rtl = opencode_i18n::direction() == opencode_i18n::Direction::Rtl;
            let dx = if (at == Side::End) != rtl { -d.dx } else { d.dx };
            let event = match d.phase {
                Phase::Down => ResizeEvent::Down { width },
                Phase::Move => ResizeEvent::Move { dx, min, max },
                Phase::Up => ResizeEvent::Up { cancelled: d.cancelled() },
            };
            s.workspace_panes.panel_sidebar.step(event);
        })
}