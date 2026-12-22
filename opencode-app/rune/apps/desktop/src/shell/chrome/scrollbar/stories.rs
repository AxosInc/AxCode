
use rune::Play;

use crate::App;
use crate::stories::{Story, Trigger, replay, scroll_key};

const KEYS: &[Trigger] = &[
    replay(open),
    Trigger { key: 'u', label: "Page up", run: |s, tx| tx.scroll_page(scroll_key(s), -1) },
    Trigger { key: 'd', label: "Page down", run: |s, tx| tx.scroll_page(scroll_key(s), 1) },
    Trigger { key: 's', label: "Stream the reply", run: crate::stories::stream_open },
];

fn open(_: &mut App, tx: &mut Play<App>) {
    tx.after(0.4, |s, tx| tx.scroll_page(scroll_key(s), -3));
    tx.after(2.6, |s, tx| tx.scroll_to_bottom(scroll_key(s)));
}

rune_register::register!(crate::stories::STORY_LIST: Story = [
    Story::session("Timeline/Scroll bar", KEYS),
]);