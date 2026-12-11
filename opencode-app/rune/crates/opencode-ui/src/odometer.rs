
use rune::{Color, El, Spring, TextStyle};
use rune_kit::RollingText;

pub const SPRING: Spring = crate::roll::ROLL;

pub fn odometer(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text), value, font, color)
}

pub fn odometer_end(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text).trailing(), value, font, color)
}

pub fn odometer_staggered(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    odometer(key, text, value, font, color)
}

fn build(label: RollingText, value: f64, font: TextStyle, color: Color) -> El {
    label
        .value(value)
        .font(font.features("\"tnum\""))
        .color(color)
        .spring(SPRING)
        .build(crate::palette::kit(crate::palette::pal(true)))
}