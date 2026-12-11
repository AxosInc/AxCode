
#![forbid(unsafe_code)]

pub mod commands;
pub mod feature;
pub mod host;
pub mod overlay;
pub mod scheduler;
pub mod slots;

use std::fmt;

pub use commands::{CommandEntry, CommandRegistry, CommandTitle};
pub use feature::Feature;
pub use host::{AppEnv, AppFeedback, AppOverlays};
pub use overlay::{
    EscapeActionFn, EscapeBand, EscapeLayer, EscapePredicateFn, KeyBand, OverlayDismissFn,
    OverlayDispatcher, OverlayEffect, OverlayEntry, OverlayEvent, OverlayKeyFn, OverlayKind,
    OverlayLayer, OverlayRegistration, OverlayRenderFn, OverlayStack, OverlayState,
};
pub use scheduler::{
    CloseFn, LifecycleScheduler, Phase, RestFn, Scheduled, SetupFn, Stage, System, SystemFn,
    VisibilityFn,
};
pub use slots::{Slot, StateSlots};

pub struct Kernel<S> {
    pub slots: StateSlots,
    pub overlays: OverlayStack,
    pub overlay_dispatcher: OverlayDispatcher<S>,
    pub scheduler: LifecycleScheduler<S>,
    pub commands: CommandRegistry<S>,
    features: Vec<&'static str>,
}

impl<S> Default for Kernel<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Kernel<S> {
    pub fn new() -> Self {
        Self {
            slots: StateSlots::new(),
            overlays: OverlayStack::new(),
            overlay_dispatcher: OverlayDispatcher::new(),
            scheduler: LifecycleScheduler::new(),
            commands: CommandRegistry::new(),
            features: Vec::new(),
        }
    }

    pub fn builder() -> KernelBuilder<S> {
        KernelBuilder::new()
    }

    pub fn features(&self) -> &[&'static str] {
        &self.features
    }

    pub fn has_feature(&self, id: &str) -> bool {
        self.features.contains(&id)
    }

    pub fn step_overlay(&mut self, event: OverlayEvent) -> Vec<OverlayEffect> {
        overlay::step(&mut self.overlays, event)
    }

    pub fn register_overlay_dismiss(&mut self, id: &'static str, on_dismiss: OverlayDismissFn<S>) {
        self.overlay_dispatcher.register(id, on_dismiss);
    }

    pub fn dismiss_top_overlay(&mut self, state: &mut S, tx: &mut rune::Tx) -> bool {
        let effects = self.step_overlay(OverlayEvent::Escape);
        if effects.is_empty() {
            return false;
        }
        self.overlay_dispatcher.apply_effects(&effects, state, tx)
    }
}

impl<S> fmt::Debug for Kernel<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kernel")
            .field("features", &self.features)
            .field("slots", &self.slots)
            .field("overlays", &self.overlays)
            .field("overlay_dispatcher", &self.overlay_dispatcher)
            .field("scheduler", &self.scheduler)
            .field("commands", &self.commands)
            .finish()
    }
}

pub struct KernelBuilder<S> {
    kernel: Kernel<S>,
}

impl<S> Default for KernelBuilder<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> KernelBuilder<S> {
    pub fn new() -> Self {
        Self { kernel: Kernel::new() }
    }

    pub fn with_feature(&mut self, feature: &dyn Feature<S>) -> &mut Self {
        let id = feature.id();
        if self.kernel.features.contains(&id) {
            return self;
        }
        self.kernel.features.push(id);
        feature.register(self);
        self
    }

    pub fn add_stage(&mut self, stage: Stage) -> &mut Self {
        self.kernel.scheduler.add_stage(stage);
        self
    }

    pub fn add_stages(&mut self, stages: &[Stage]) -> &mut Self {
        self.kernel.scheduler.add_stages(stages);
        self
    }

    pub fn schedule(&mut self, stage: Stage, name: &'static str, run: SystemFn<S>) -> Scheduled<'_, S> {
        self.kernel.scheduler.schedule(stage, name, run)
    }

    pub fn schedule_system(&mut self, system: System<S>) -> &mut Self {
        self.kernel.scheduler.schedule_system(system);
        self
    }

    pub fn add_setup(&mut self, name: &'static str, f: SetupFn<S>) -> &mut Self {
        self.kernel.scheduler.add_setup(name, f);
        self
    }

    pub fn add_rest(&mut self, name: &'static str, f: RestFn<S>) -> &mut Self {
        self.kernel.scheduler.add_rest(name, f);
        self
    }

    pub fn add_visibility(&mut self, name: &'static str, f: VisibilityFn<S>) -> &mut Self {
        self.kernel.scheduler.add_visibility(name, f);
        self
    }

    pub fn add_close(&mut self, name: &'static str, f: CloseFn<S>) -> &mut Self {
        self.kernel.scheduler.add_close(name, f);
        self
    }

    pub fn add_command(&mut self, entry: CommandEntry<S>) -> &mut Self {
        self.kernel.commands.register(entry);
        self
    }

    pub fn add_overlay_layers(&mut self, layers: &[OverlayLayer]) -> &mut Self {
        self.kernel.overlay_dispatcher.add_layers(layers);
        self
    }

    pub fn add_overlay_key_bands(&mut self, bands: &[KeyBand]) -> &mut Self {
        self.kernel.overlay_dispatcher.add_key_bands(bands);
        self
    }

    pub fn add_escape_bands(&mut self, bands: &[EscapeBand]) -> &mut Self {
        self.kernel.overlay_dispatcher.add_escape_bands(bands);
        self
    }

    pub fn register_overlay(&mut self, reg: OverlayRegistration<S>) -> &mut Self {
        self.kernel.overlay_dispatcher.register_overlay(reg);
        self
    }

    pub fn register_escape_layer(&mut self, layer: EscapeLayer<S>) -> &mut Self {
        self.kernel.overlay_dispatcher.register_escape_layer(layer);
        self
    }

    pub fn register_overlay_dismiss(&mut self, id: &'static str, on_dismiss: OverlayDismissFn<S>) -> &mut Self {
        self.kernel.register_overlay_dismiss(id, on_dismiss);
        self
    }

    pub fn register_slot<T: Default + 'static>(&mut self, slot: &'static Slot<T>) -> &mut Self {
        self.kernel.slots.insert(slot, T::default());
        self
    }

    pub fn register_slot_with<T: 'static>(&mut self, slot: &'static Slot<T>, val: T) -> &mut Self {
        self.kernel.slots.insert(slot, val);
        self
    }

    pub fn build(mut self) -> Kernel<S> {
        self.kernel.scheduler.resolve();
        self.kernel.overlay_dispatcher.resolve();
        self.kernel
    }
}