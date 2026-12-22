
use std::any::{Any, type_name};
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};
use std::sync::atomic::{AtomicUsize, Ordering};

use rune::Tracked;

const UNASSIGNED: usize = usize::MAX;
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

pub struct Slot<T: 'static> {
    index: AtomicUsize,
    _marker: PhantomData<fn(T) -> T>,
}

impl<T: 'static> Slot<T> {
    pub const fn new() -> Self {
        Self { index: AtomicUsize::new(UNASSIGNED), _marker: PhantomData }
    }

    #[inline]
    pub fn index(&self) -> usize {
        let idx = self.index.load(Ordering::Relaxed);
        if idx != UNASSIGNED {
            return idx;
        }
        self.assign()
    }

    #[cold]
    fn assign(&self) -> usize {
        let candidate = NEXT_SLOT.fetch_add(1, Ordering::Relaxed);
        match self.index.compare_exchange(
            UNASSIGNED,
            candidate,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => candidate,
            Err(existing) => existing,
        }
    }
}

impl<T: 'static> Default for Slot<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: 'static> fmt::Debug for Slot<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let idx = self.index.load(Ordering::Relaxed);
        f.debug_struct("Slot")
            .field("type", &type_name::<T>())
            .field("index", &(idx != UNASSIGNED).then_some(idx))
            .finish()
    }
}

#[cold]
#[inline(never)]
fn missing_slot<T>(idx: usize) -> ! {
    panic!(
        "StateSlots: slot `{}` (index {idx}) is not registered; register it in Feature::register via builder.register_slot(&SLOT)",
        type_name::<T>()
    )
}

#[inline]
fn downcast_tracked<T: 'static>(entry: &dyn Any) -> &Tracked<T> {
    match entry.downcast_ref::<Tracked<T>>() {
        Some(cell) => cell,
        None => unreachable!("Slot<{}> index always maps to Tracked<T>", type_name::<T>()),
    }
}

#[inline]
fn downcast_tracked_mut<T: 'static>(entry: &mut dyn Any) -> &mut Tracked<T> {
    match entry.downcast_mut::<Tracked<T>>() {
        Some(cell) => cell,
        None => unreachable!("Slot<{}> index always maps to Tracked<T>", type_name::<T>()),
    }
}

pub struct StateSlots {
    entries: Vec<Option<Box<dyn Any>>>,
    count: usize,
    presence: Tracked<()>,
}

impl Default for StateSlots {
    fn default() -> Self {
        Self::new()
    }
}

impl StateSlots {
    pub fn new() -> Self {
        Self { entries: Vec::new(), count: 0, presence: Tracked::new(()) }
    }

    pub fn insert<T: 'static>(&mut self, slot: &'static Slot<T>, value: T) {
        let idx = slot.index();
        if idx >= self.entries.len() {
            self.entries.resize_with(idx + 1, || None);
        }
        if let Some(existing) = self.entries[idx].as_deref_mut() {
            **downcast_tracked_mut::<T>(existing) = value;
        } else {
            self.entries[idx] = Some(Box::new(Tracked::new(value)));
            self.count += 1;
            Tracked::touch(&self.presence);
        }
    }

    #[inline]
    pub fn get<T: 'static>(&self, slot: &'static Slot<T>) -> &T {
        self.tracked(slot)
    }

    #[inline]
    pub fn get_mut<T: 'static>(&mut self, slot: &'static Slot<T>) -> &mut T {
        let idx = slot.index();
        match self.entries.get_mut(idx).and_then(Option::as_deref_mut) {
            Some(entry) => downcast_tracked_mut::<T>(entry),
            None => missing_slot::<T>(idx),
        }
    }

    #[inline]
    pub fn try_get<T: 'static>(&self, slot: &'static Slot<T>) -> Option<&T> {
        match self.try_tracked(slot) {
            Some(cell) => Some(&**cell),
            None => {
                let _ = &*self.presence;
                None
            }
        }
    }

    #[inline]
    pub fn try_get_mut<T: 'static>(&mut self, slot: &'static Slot<T>) -> Option<&mut T> {
        let idx = slot.index();
        self.entries
            .get_mut(idx)
            .and_then(Option::as_deref_mut)
            .map(|entry| &mut **downcast_tracked_mut::<T>(entry))
    }

    #[inline]
    pub fn get_or_default<T: Default + 'static>(&mut self, slot: &'static Slot<T>) -> &mut T {
        let idx = slot.index();
        if idx >= self.entries.len() {
            self.entries.resize_with(idx + 1, || None);
        }
        if self.entries[idx].is_none() {
            self.entries[idx] = Some(Box::new(Tracked::new(T::default())));
            self.count += 1;
            Tracked::touch(&self.presence);
        }
        match self.entries[idx].as_deref_mut() {
            Some(entry) => downcast_tracked_mut::<T>(entry),
            None => unreachable!("slot populated immediately above"),
        }
    }

    #[inline]
    pub fn untracked<T: 'static>(&self, slot: &'static Slot<T>) -> &T {
        Tracked::untracked(self.tracked(slot))
    }

    #[inline]
    pub fn try_untracked<T: 'static>(&self, slot: &'static Slot<T>) -> Option<&T> {
        self.try_tracked(slot).map(Tracked::untracked)
    }

    #[inline]
    pub fn touch<T: 'static>(&self, slot: &'static Slot<T>) {
        Tracked::touch(self.tracked(slot));
    }

    #[inline]
    pub fn version<T: 'static>(&self, slot: &'static Slot<T>) -> u64 {
        Tracked::version(self.tracked(slot))
    }

    #[inline]
    pub fn cell_id<T: 'static>(&self, slot: &'static Slot<T>) -> u32 {
        Tracked::id(self.tracked(slot))
    }

    #[inline]
    pub fn tracked<T: 'static>(&self, slot: &'static Slot<T>) -> &Tracked<T> {
        let idx = slot.index();
        match self.entries.get(idx).and_then(Option::as_deref) {
            Some(entry) => downcast_tracked::<T>(entry),
            None => missing_slot::<T>(idx),
        }
    }

    #[inline]
    pub fn try_tracked<T: 'static>(&self, slot: &'static Slot<T>) -> Option<&Tracked<T>> {
        let idx = slot.index();
        self.entries.get(idx).and_then(Option::as_deref).map(downcast_tracked::<T>)
    }

    pub fn get_two_mut<A: 'static, B: 'static>(
        &mut self,
        a: &'static Slot<A>,
        b: &'static Slot<B>,
    ) -> (&mut A, &mut B) {
        let ia = a.index();
        let ib = b.index();
        assert!(ia != ib, "StateSlots::get_two_mut called with identical slot index {ia}");
        if ia < ib {
            if ib >= self.entries.len() {
                missing_slot::<B>(ib);
            }
            let (left, right) = self.entries.split_at_mut(ib);
            let ra = match left.get_mut(ia).and_then(Option::as_deref_mut) {
                Some(entry) => &mut **downcast_tracked_mut::<A>(entry),
                None => missing_slot::<A>(ia),
            };
            let rb = match right[0].as_deref_mut() {
                Some(entry) => &mut **downcast_tracked_mut::<B>(entry),
                None => missing_slot::<B>(ib),
            };
            (ra, rb)
        } else {
            if ia >= self.entries.len() {
                missing_slot::<A>(ia);
            }
            let (left, right) = self.entries.split_at_mut(ia);
            let rb = match left.get_mut(ib).and_then(Option::as_deref_mut) {
                Some(entry) => &mut **downcast_tracked_mut::<B>(entry),
                None => missing_slot::<B>(ib),
            };
            let ra = match right[0].as_deref_mut() {
                Some(entry) => &mut **downcast_tracked_mut::<A>(entry),
                None => missing_slot::<A>(ia),
            };
            (ra, rb)
        }
    }

    pub fn remove<T: 'static>(&mut self, slot: &'static Slot<T>) -> bool {
        let idx = slot.index();
        if let Some(entry) = self.entries.get_mut(idx)
            && entry.take().is_some()
        {
            self.count -= 1;
            Tracked::touch(&self.presence);
            return true;
        }
        false
    }

    #[inline]
    pub fn contains<T: 'static>(&self, slot: &'static Slot<T>) -> bool {
        let _ = &*self.presence;
        self.entries.get(slot.index()).is_some_and(Option::is_some)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn clear(&mut self) {
        if self.count > 0 {
            self.entries.clear();
            self.count = 0;
            Tracked::touch(&self.presence);
        }
    }
}

impl<T: 'static> Index<&'static Slot<T>> for StateSlots {
    type Output = T;

    #[inline]
    fn index(&self, slot: &'static Slot<T>) -> &T {
        self.get(slot)
    }
}

impl<T: 'static> IndexMut<&'static Slot<T>> for StateSlots {
    #[inline]
    fn index_mut(&mut self, slot: &'static Slot<T>) -> &mut T {
        self.get_mut(slot)
    }
}

impl fmt::Debug for StateSlots {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StateSlots").field("len", &self.count).finish()
    }
}