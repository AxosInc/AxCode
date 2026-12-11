
use crate::KernelBuilder;

pub trait Feature<S> {
    fn id(&self) -> &'static str;

    fn register(&self, builder: &mut KernelBuilder<S>);
}