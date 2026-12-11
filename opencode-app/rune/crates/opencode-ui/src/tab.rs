
use rune::{El, Tx};

pub trait TabExt {
    fn closable_tab<S: 'static>(self, on_close: impl Fn(&mut S, &mut Tx) + 'static) -> Self;

    fn non_closable_tab<S: 'static>(self) -> Self;
}

impl TabExt for El {
    fn closable_tab<S: 'static>(self, on_close: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_middle_press(on_close)
    }

    fn non_closable_tab<S: 'static>(self) -> Self {
        self.on_middle_press(|_: &mut S, tx: &mut Tx| tx.live_only())
    }
}