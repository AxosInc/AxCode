
include!(concat!(env!("OUT_DIR"), "/i18n.rs"));

#[cfg(bundle_assets)]
mod bundle;
pub mod date;
mod intl;
pub mod names;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::on_loaded;

use std::borrow::Cow;

pub use intl::plural_category;

pub use rune_i18n::Key;
pub use rune_i18n::LocaleInfo;
pub use rune_i18n::Part;
pub use rune_i18n::PluralCategory;
pub use rune_i18n::PluralKey;
pub use rune_i18n::parts;
pub use rune_i18n::render;

pub static I18N: rune_i18n::I18n = rune_i18n::I18n::new(&CATALOG);

#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::I18N.text($crate::key!($key))
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::I18N.format($crate::key!($key), &[$((stringify!($name), &$value as &dyn ::core::fmt::Display)),+])
    };
}

#[macro_export]
macro_rules! key {
    ($key:literal) => {{
        const KEY: $crate::Key = $crate::Key::named($crate::KEYS, $key);
        KEY
    }};
}

#[macro_export]
macro_rules! plural {
    ($key:literal, $count:expr) => {{
        let count = ($count) as u64;
        $crate::render($crate::plural_text($crate::plural_key!($key), count), &[("count", &count)])
    }};
    ($key:literal, $count:expr, $($name:ident = $value:expr),+ $(,)?) => {{
        let count = ($count) as u64;
        $crate::render(
            $crate::plural_text($crate::plural_key!($key), count),
            &[$((stringify!($name), &$value as &dyn ::core::fmt::Display),)+ ("count", &count)],
        )
    }};
}

pub fn plural_text(key: PluralKey, count: u64) -> &'static str {
    I18N.plural_form(key, plural_category(count))
}

#[macro_export]
macro_rules! plural_key {
    ($key:literal) => {{
        const KEY: $crate::PluralKey = $crate::PluralKey::named($crate::PLURALS, $key);
        KEY
    }};
}

pub fn lookup(key: &str) -> Option<&'static str> {
    rune_i18n::find(KEYS, key).map(|_| I18N.text(Key::named(KEYS, key)))
}

pub fn lookup_plural(key: &str, count: u64) -> Option<&'static str> {
    rune_i18n::find(PLURALS, key).map(|_| plural_text(PluralKey::named(PLURALS, key), count))
}

pub fn locale() -> LocaleInfo {
    I18N.info()
}

pub fn locales() -> &'static [LocaleInfo] {
    I18N.locales()
}

pub fn set_locale(id: &str) -> bool {
    let Some(index) = I18N.find_locale(id) else { return false };
    #[cfg(target_arch = "wasm32")]
    if !web::load_or_spawn(index, id) {
        return false;
    }
    #[cfg(bundle_assets)]
    if !bundle::load(index, id) {
        return false;
    }
    I18N.set_locale(index)
}

pub fn detect() -> &'static str {
    locales()[system_locale()].id()
}

pub fn system_locale() -> usize {
    let languages = rune_i18n::system_languages();
    I18N.negotiate(languages.iter().map(String::as_str))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

pub fn direction() -> Direction {
    match DIRECTION.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Direction::Ltr,
        2 => Direction::Rtl,
        _ => locale_direction(),
    }
}

pub fn locale_direction() -> Direction {
    match locale().id() {
        "ar" | "he" | "ur" | "pa" | "fa" | "dv" => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

static DIRECTION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_direction(dir: Direction) {
    let forced = match dir {
        _ if dir == locale_direction() => 0,
        Direction::Ltr => 1,
        Direction::Rtl => 2,
    };
    DIRECTION.store(forced, std::sync::atomic::Ordering::Relaxed);
}

pub fn is_english() -> bool {
    locale().tag().split('-').next().is_some_and(|language| language.eq_ignore_ascii_case("en"))
}

pub fn t_dynamic(key: Key, source: &str) -> Cow<'_, str> {
    if is_english() {
        return Cow::Borrowed(source);
    }
    Cow::Borrowed(I18N.text(key))
}

pub fn list<S: AsRef<str>>(items: &[S]) -> String {
    intl::list(items)
}

pub fn ui_list<S: AsRef<str>>(items: &[S]) -> String {
    if is_english() {
        return items.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    }
    intl::list(items)
}

pub fn integer(n: i64) -> String {
    intl::integer(n)
}

pub fn percent(n: f64) -> String {
    t!("intl.percent", value = integer((n * 100.0).round() as i64))
}

pub fn decimal(n: f64, max_fraction: u8) -> String {
    intl::decimal(n, max_fraction)
}

pub fn fraction_digits(n: f64, min_fraction: u8, max_fraction: u8) -> String {
    intl::fraction_digits(n, min_fraction, max_fraction)
}

pub fn usd(n: f64, min_fraction: u8) -> String {
    t!("intl.currency.usd", value = fraction_digits(n, min_fraction, 2))
}

pub fn bytes(n: u64) -> String {
    let units = [plural_key!("intl.unit.byte"), plural_key!("intl.unit.kilobyte"), plural_key!("intl.unit.megabyte"), plural_key!("intl.unit.gigabyte")];
    let index = (1..units.len() as u32).take_while(|&i| n >= 1000u64.pow(i)).count();
    let value = n as f64 / 1000f64.powi(index as i32);
    let tenths = if value >= 100.0 || index == 0 { 0 } else { 1 };
    let shown = (value * 10f64.powi(tenths)).round() / 10f64.powi(tenths);
    let category = if shown.fract() == 0.0 { plural_category(shown as u64) } else { PluralCategory::Other };
    render(I18N.plural_form(units[index], category), &[("value", &decimal(value, tenths as u8))])
}