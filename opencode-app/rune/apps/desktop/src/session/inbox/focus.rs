
use rune::machine::Effects;
use rune::{Key, KeyEvent};

use crate::App;
use crate::inbox_order::{Folds, Group, Order, inbox_successor};
use crate::restore::{InboxUi, WorkingPlacement};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modality {
    #[default]
    Pointer,
    Keyboard,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Track {
    #[default]
    Idle,
    Row {
        key: String,
        group: Group,
        in_shelf: bool,
        epoch: String,
        order: Vec<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusRescue {
    modality: Modality,
    track: Track,
}

pub enum FocusEvent<'a> {
    Key(&'a KeyEvent),
    Pointer,
    Focused {
        key: String,
        group: Group,
        in_shelf: bool,
        epoch: String,
        order: Vec<String>,
        ring: bool,
    },
    OrderUpdated { order: Vec<String> },
    Blurred {
        key: &'a str,
        now_group: Option<Group>,
        now_in_shelf: bool,
        now_epoch: &'a str,
        now_order: &'a [String],
        suppressed: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusEffect {
    Focus { key: String, ring: bool, scroll: bool },
}

pub fn is_navigation_key(ev: &KeyEvent) -> bool {
    !(ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo)
        && matches!(ev.key, Key::Tab | Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End)
}

pub fn step(state: &mut FocusRescue, event: FocusEvent<'_>) -> Effects<FocusEffect> {
    match event {
        FocusEvent::Key(ev) => {
            if is_navigation_key(ev) {
                state.modality = Modality::Keyboard;
            }
            Effects::none()
        }
        FocusEvent::Pointer => {
            state.modality = Modality::Pointer;
            Effects::none()
        }
        FocusEvent::Focused { key, group, in_shelf, epoch, order, ring } => {
            if !ring {
                state.modality = Modality::Pointer;
            }
            state.track = Track::Row { key, group, in_shelf, epoch, order };
            Effects::none()
        }
        FocusEvent::OrderUpdated { order } => {
            if let Track::Row { key, order: saved, .. } = &mut state.track
                && order.iter().any(|k| k == key)
            {
                *saved = order;
            }
            Effects::none()
        }
        FocusEvent::Blurred { key, now_group, now_in_shelf, now_epoch, now_order, suppressed } => {
            let prev = match &state.track {
                Track::Row { key: k, .. } if k == key => std::mem::take(&mut state.track),
                _ => return Effects::none(),
            };
            let Track::Row { key, group, in_shelf, epoch, order } = prev else {
                return Effects::none();
            };
            if suppressed {
                return Effects::none();
            }
            if now_group == Some(group) && now_in_shelf == in_shelf && (in_shelf || now_epoch == epoch) {
                return Effects::none();
            }
            let ring = state.modality == Modality::Keyboard;
            if now_group.is_some() {
                return Effects::one(FocusEffect::Focus { key, ring, scroll: ring });
            }
            let next = inbox_successor(&order, &key, |k| now_order.iter().any(|v| v == k));
            match next {
                Some(target) => Effects::one(FocusEffect::Focus { key: target, ring, scroll: ring }),
                None => Effects::none(),
            }
        }
    }
}

impl FocusRescue {
    pub fn ring(&self) -> bool {
        self.modality == Modality::Keyboard
    }

    pub fn note_key(&mut self, ev: &KeyEvent) {
        let _ = step(self, FocusEvent::Key(ev));
    }

    pub fn note_pointer(&mut self) {
        let _ = step(self, FocusEvent::Pointer);
    }

    pub fn note_order(&mut self, order: Vec<String>) {
        let _ = step(self, FocusEvent::OrderUpdated { order });
    }
}

pub(crate) fn card_location(order: &Order, folds: Folds, placement: WorkingPlacement, key: &str) -> (Option<Group>, bool) {
    if order.shows(Group::Working, folds).iter().any(|&at| order.rows[at].key == key) {
        return (Some(Group::Working), placement == WorkingPlacement::Shelf);
    }
    for g in [Group::Current, Group::Needs, Group::Recent, Group::Archived] {
        if order.shows(g, folds).iter().any(|&at| order.rows[at].key == key) {
            return (Some(g), false);
        }
    }
    (None, false)
}

pub(crate) fn visible_card_keys_from(order: &Order, ui: InboxUi, drafts: &[String]) -> Vec<String> {
    order.visible_uids(ui, drafts).into_iter().map(|uid| format!("ib-{uid}")).collect()
}

pub(crate) fn visible_card_keys(app: &App) -> Vec<String> {
    let order = app.inbox_order();
    let ui = app.kernel.slots.get(&crate::restore::RESTORE).inbox;
    let drafts = crate::view::inbox::draft_ids(app);
    visible_card_keys_from(&order, ui, &drafts)
}