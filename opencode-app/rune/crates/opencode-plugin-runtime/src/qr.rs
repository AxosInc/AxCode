
#![forbid(unsafe_code)]

use qrcode::bits::Bits;
use qrcode::{EcLevel, QrCode, Version};
use rune_psychoscript::bridge::{HostCtx, Val};
use rune_psychoscript::{JsError, JsResult};

use crate::js::{arg_str, method, record};

pub const BORDER: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoded {
    pub size: usize,
    pub modules: Vec<bool>,
    pub icon: String,
}

pub fn build(ctx: &mut HostCtx<'_>, obj: Val) -> JsResult<()> {
    method(ctx, obj, "Encode", |ctx, args| {
        let text = arg_str(ctx, args, 0)?;
        let encoded = encode(&text).ok_or_else(|| {
            JsError::runtime(format!(
                "Qr.Encode: the text is too long for a QR code ({} bytes)",
                text.len()
            ))
        })?;
        Ok(record(ctx, 3, |out| {
            out.int("size", encoded.size as i64);
            out.str("icon", &encoded.icon);
            out.array("modules", encoded.modules.len(), |ctx, arr| {
                for dark in encoded.modules {
                    ctx.array_push(arr, Val::bool(dark));
                }
            });
        }))
    });
    Ok(())
}

pub fn encode(text: &str) -> Option<Encoded> {
    let (size, modules) = encode_matrix(text)?;
    let icon = intern_icon(text, size, &modules);
    Some(Encoded { size, modules, icon })
}

pub fn encode_matrix(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = (1..=40).find_map(|v| {
        let mut bits = Bits::new(Version::Normal(v));
        bits.push_byte_data(text.as_bytes()).ok()?;
        bits.push_terminator(EcLevel::L).ok()?;
        QrCode::with_bits(bits, EcLevel::L).ok()
    })?;
    let width = code.width();
    let modules = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((width, modules))
}

pub fn intern_icon(text: &str, width: usize, modules: &[bool]) -> String {
    let name = format!("qr-{:016x}", fnv(text));
    let mut path = String::with_capacity(width * width * 8);
    for (i, _) in modules.iter().enumerate().filter(|(_, dark)| **dark) {
        let (x, y) = (i % width + BORDER, i / width + BORDER);
        path.push_str(&format!("M{x} {y}h1v1h-1z"));
    }
    let body = format!(r#"<path d="{path}" fill="currentColor" shape-rendering="crispEdges"/>"#);
    crate::icons::intern_icon("", &name, &body, (width + 2 * BORDER) as f32);
    name
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}