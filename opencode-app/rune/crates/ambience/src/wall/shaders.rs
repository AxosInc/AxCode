use std::collections::HashMap;
use std::sync::OnceLock;

use super::MODES;

const PRELUDE: &str = r#"fn whash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, vec3<f32>(q.y, q.z, q.x) + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn wn(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(whash(i), whash(i + vec2<f32>(1.0, 0.0)), u.x);
    let b = mix(whash(i + vec2<f32>(0.0, 1.0)), whash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(a, b, u.y) * 2.0 - 1.0;
}

fn wstop(i: i32) -> vec3<f32> {
    return u_rune.params[i + 1].rgb;
}

fn wramp(v0: f32) -> vec3<f32> {
    let v = clamp(v0, 0.0, 1.0) * 4.0;
    var o = mix(wstop(0), wstop(1), clamp(v, 0.0, 1.0));
    o = mix(o, wstop(2), clamp(v - 1.0, 0.0, 1.0));
    o = mix(o, wstop(3), clamp(v - 2.0, 0.0, 1.0));
    return mix(o, wstop(4), clamp(v - 3.0, 0.0, 1.0));
}
"#;

const TAIL: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let asp = u_rune.size.x / max(u_rune.size.y, 1.0);
    let uv = vec2<f32>(in.uv.x, 1.0 - in.uv.y);
    let p = (uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(asp, 1.0);
    let z = u_rune.params[6];
    let clock = u_rune.params[7];
    let flow = u_rune.params[8];
    let look = u_rune.params[9];
    let t = select(clock.x, u_rune.time, clock.y > 0.5);
    let shift = flow.x * 0.137;
    let ps = p + vec2<f32>(shift, shift * 0.61);
    let o = wall(uv, ps, t, z, in.pos.xy);
    let base = wstop(0);
    let dither = (whash(in.pos.xy) - 0.5) / 255.0;
    return vec4<f32>(o.rgb * o.a + base * (1.0 - o.a) + dither, 1.0);
}
"#;

const BODIES: &[(&str, &str)] = &[
    ("s1", r#"    var q = p * (1.6 / max(u_rune.params[8].z, 0.4));
    q += 0.55 * u_rune.params[8].y * vec2<f32>(wn(q + vec2<f32>(t * 0.08)), wn(q + vec2<f32>(7.0 - t * 0.06)));
    let f = sin((q.x + q.y * 0.6) * 4.0 + wn(q * 1.3) * 3.0 + t * 0.12);
    var v = 0.42 + 0.3 * f + 0.22 * (0.5 - uv.y);
    v += 0.0016 * u_rune.params[8].w * wn(vec2<f32>(q.x * 30.0, q.y * 3.0));
    v = 0.5 + (v - 0.5) * u_rune.params[9].x;
    v += 0.18 * u_rune.params[9].y * (0.5 - uv.y) * (0.5 - uv.y);
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s2", r#"    var v = 0.06 + 0.1 * (1.0 - uv.y);
    for (var i = 0; i < 3; i += 1) {
        let k = f32(i);
        let x = p.x + 0.18 * wn(vec2<f32>(p.y * 1.5 + k * 4.0, t * 0.1));
        let base = 0.28 + k * 0.13 + 0.12 * wn(vec2<f32>(x * 2.0 + k * 9.0, t * 0.07));
        let h = uv.y - base;
        let ray = 0.65 + 0.35 * wn(vec2<f32>(x * 22.0 + k * 5.0, t * 0.25));
        v += smoothstep(-0.04, 0.03, h) * exp(-max(h, 0.0) * 4.5) * ray * (0.55 - k * 0.1);
    }
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s3", r#"    var col = wramp(0.12 + 0.25 * uv.y);
    for (var i = 0; i < 4; i += 1) {
        let k = f32(i);
        let y = 0.66 - k * 0.15 + 0.07 * sin(p.x * (2.4 + k * 0.5) + t * (0.25 + k * 0.07) + k * 2.0)
            + 0.05 * wn(vec2<f32>(p.x * 2.0 + k * 3.0, t * 0.12));
        let m = 1.0 - smoothstep(y - 0.012, y + 0.012, uv.y);
        col = mix(col, wramp(0.35 + k * 0.19 + (uv.y - y) * 0.8), m);
    }
    return vec4<f32>(col, 1.0);"#),
    ("s4", r#"    var v = 0.22;
    for (var i = 0; i < 5; i += 1) {
        let k = f32(i);
        let c = vec2<f32>(sin(t * 0.11 + k * 2.3) * 0.6, cos(t * 0.09 + k * 1.7) * 0.35);
        let d = p - c;
        v += select(-0.17, 0.42, (k % 2.0) < 0.5) * exp(-dot(d, d) * 7.0);
    }
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s5", r#"    var a = 0.0;
    var v = 0.0;
    for (var i = 0; i < 7; i += 1) {
        let k = f32(i);
        let y = 0.5 + 0.14 * sin(p.x * 3.0 + t * 0.5 + k * 0.22) + 0.1 * wn(vec2<f32>(p.x * 1.6 + k * 0.12, t * 0.18));
        let l = exp(-abs(uv.y - y) * 85.0) * (0.3 + 0.08 * k);
        a += l;
        v += l * (0.4 + k * 0.1);
    }
    let fade = smoothstep(0.0, 0.2, uv.x) * (1.0 - smoothstep(0.8, 1.0, uv.x));
    return vec4<f32>(wramp(v / max(a, 0.001)), clamp(a, 0.0, 1.0) * fade);"#),
    ("s6", r#"    var d = 0.0;
    let a = z.y;
    var q = vec2<f32>(0.0, 0.0);
    if (z.x < 0.5) {
        let row = floor(uv.y * 5.0);
        q = vec2<f32>(p.x - 0.5 * sin(row * 2.4 + a), (fract(uv.y * 5.0) - 0.5) / 5.0);
        let b = abs(q) - vec2<f32>(0.55 + 0.2 * whash(vec2<f32>(row, a)), 0.065) + 0.065;
        d = length(max(b, vec2<f32>(0.0, 0.0))) + min(max(b.x, b.y), 0.0) - 0.065;
    } else if (z.x < 1.5) {
        let l = length(p - vec2<f32>(0.75, -0.5));
        d = abs(fract(l * 3.5) - 0.5) / 3.5 - 0.04;
    } else if (z.x < 2.5) {
        q = vec2<f32>(0.82 * p.x - 0.57 * p.y, 0.57 * p.x + 0.82 * p.y);
        let row = floor(q.y * 3.5);
        let shifted = q.x + row * 0.47;
        q = vec2<f32>(fract(shifted / 1.4) * 1.4 - 0.7, (fract(q.y * 3.5) - 0.5) / 3.5);
        q.x = max(abs(q.x) - 0.45, 0.0);
        d = length(q) - 0.1;
    } else {
        q = fract(p * 2.2 + vec2<f32>(0.5)) - vec2<f32>(0.5);
        d = (abs(q.x) + abs(q.y) - 0.4) / 3.1;
    }
    let s = 0.5 + 0.5 * sin(p.x * 2.5 + p.y * 1.7 - t * 0.5 + a);
    let inner = (1.0 - smoothstep(-0.003, 0.003, d)) * smoothstep(-0.11, 0.0, d);
    let rim = exp(-abs(d) * 240.0) + 0.35 * exp(-abs(d) * 35.0) * s;
    return vec4<f32>(
        mix(wramp(0.03 + 0.12 * uv.y + 0.25 * inner * s), wramp(0.55 + 0.45 * s), clamp(rim * (0.35 + 0.65 * s), 0.0, 1.0)),
        1.0,
    );"#),
    ("s7", r#"    var q = p * 1.4 + vec2<f32>(z.y);
    q += 0.6 * vec2<f32>(wn(q + vec2<f32>(t * 0.07)), wn(q + vec2<f32>(5.0 - t * 0.06)));
    let f = wn(q * 1.3) * 4.0 + q.x;
    let d = abs(fract(f) - 0.5);
    let line = exp(-d * 28.0);
    let pool = smoothstep(0.2, 0.8, wn(q * 1.8 + vec2<f32>(11.0 + t * 0.1)));
    return vec4<f32>(wramp(line * (0.55 + 0.45 * wn(q * 2.0 + vec2<f32>(3.0))) + pool * 0.75), 1.0);"#),
    ("s8", r#"    let y = 0.16 * sin(p.x * 2.1 + t * 0.3) + 0.06 * wn(vec2<f32>(p.x * 2.0, t * 0.15)) - 0.05;
    let d = p.y - y;
    let v = 0.04 + exp(-abs(d) * 45.0) + 0.4 * exp(-abs(d) * 7.0) * select(0.5, 1.0, d < 0.0);
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s9", r#"    var q = p * 1.5 + vec2<f32>(z.y);
    q += 0.6 * vec2<f32>(wn(q + vec2<f32>(t * 0.09)), wn(q + vec2<f32>(4.0 - t * 0.07)));
    var col = wramp(0.65 + 0.8 * wn(q * 1.1 + vec2<f32>(t * 0.05)));
    col = mix(col, wstop(2), smoothstep(0.0, 0.5, wn(q * 1.7 + vec2<f32>(9.0 - t * 0.04))));
    col = mix(col, wstop(0), smoothstep(0.1, 0.55, wn(q * 1.2 + vec2<f32>(20.0 + t * 0.03))));
    col += vec3<f32>((whash(g + vec2<f32>(fract(t) * 61.0)) - 0.5) * 0.17);
    if (z.x > 0.5) {
        let x = g.x * 2.094;
        col *= 0.76 + 0.34 * step(1.5, g.y - 3.0 * floor(g.y / 3.0));
        col *= 1.0 + 0.2 * vec3<f32>(cos(x), cos(x + 2.094), cos(x + 4.189));
    }
    return vec4<f32>(col, 1.0);"#),
    ("s10", r#"    var v = 0.0;
    if (z.x < 0.5) {
        let a = vec2<f32>(cos(z.z), sin(z.z));
        v = 0.5 + 0.17 * sin(dot(p, a) * 24.0 - t * 0.5) + 0.22 * wn(p * 1.5 + vec2<f32>(t * 0.05));
    } else if (z.x < 1.5) {
        v = 0.3 + 0.16 * wn(p * 2.0 + vec2<f32>(z.z));
        for (var i = 0; i < 3; i += 1) {
            let k = f32(i) * 2.1 + z.z;
            let d = p - vec2<f32>(0.55 * sin(t * 0.13 + k), 0.3 * cos(t * 0.1 + k * 1.6));
            v += 0.38 * exp(-dot(d, d) * 14.0);
        }
    } else if (z.x < 2.5) {
        v = 0.06 + 0.88 * uv.y * uv.y + 0.06 * wn(p * 3.0 + vec2<f32>(t * 0.1));
    } else if (z.x < 3.5) {
        v = 0.04 + 0.84 * smoothstep(0.1, 0.95, length(p * vec2<f32>(0.8, 1.25)))
            + 0.05 * wn(p * 2.0 + vec2<f32>(t * 0.15));
    } else {
        let x = p.x * 28.0;
        v = 0.58 + 0.4 * wn(vec2<f32>(floor(x) * 0.17 + t * 0.08, p.y * 1.3 + z.z)) + 0.18 * (fract(x) - 0.5);
    }
    let gr = fract(p * 26.0) - vec2<f32>(0.5);
    let e = abs(gr);
    let dist = length(gr);
    if (z.y < 0.5) {
        v += 0.22 * (1.0 - smoothstep(0.05, 0.11, dist));
    } else if (z.y < 1.5) {
        v += 0.09 * step(0.45, max(e.x, e.y));
    } else if (z.y < 2.5) {
        let s = 0.12 + 0.28 * (1.0 - uv.y);
        v -= 0.17 * (1.0 - smoothstep(s - 0.07, s + 0.07, dist));
    } else if (z.y < 3.5) {
        v += 0.22 * step(min(e.x, e.y), 0.04) * step(max(e.x, e.y), 0.2);
    }
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s11", r#"    let a = z.z;
    let r = vec2<f32>(cos(a) * p.x + sin(a) * p.y, -sin(a) * p.x + cos(a) * p.y);
    let q = vec2<f32>(r.x, r.y + 0.2 * wn(vec2<f32>(r.x * 1.2 + z.y, t * 0.08)));
    var v = 0.3 + 0.14 * wn(p * 1.2 + vec2<f32>(z.y));
    for (var i = 0; i < 3; i += 1) {
        let k = f32(i);
        let d0 = q.y - (k - 1.0) * 0.36 - 0.12 * sin(t * 0.12 + k * 2.0 + z.y);
        let e = (d0 - 0.16) * 7.0;
        let d = d0 * 8.0;
        v += 0.55 * exp(-d * d) * (0.55 + 0.55 * wn(vec2<f32>(r.x * 1.5 + k * 7.0, t * 0.1))) - 0.25 * exp(-e * e);
    }
    return vec4<f32>(wramp(v), 1.0);"#),
    ("s12", r#"    var q = p * z.z + vec2<f32>(z.y);
    for (var i = 0; i < 3; i += 1) {
        let k = f32(i);
        q += 0.55 * vec2<f32>(sin(q.y * 1.7 + t * 0.15 + k), cos(q.x * 1.5 - t * 0.12 + k * 2.0));
    }
    let v = 0.5 + 0.5 * sin(q.x * 2.0 + q.y * 1.6 + 3.0 * wn(q * 0.8));
    var col = wramp(v * 0.85 + 0.15 * wn(q * 1.3 + vec2<f32>(7.0)) + 0.07);
    col = mix(col, vec3<f32>(1.0), 0.65 * pow(0.5 + 0.5 * sin(v * 14.0), 10.0));
    return vec4<f32>(col, 1.0);"#),
];

fn compose(body: &'static str) -> &'static str {
    Box::leak(
        format!(
            "{PRELUDE}\nfn wall(uv: vec2<f32>, p: vec2<f32>, t: f32, z: vec4<f32>, g: vec2<f32>) -> vec4<f32> {{\n{body}\n}}\n{TAIL}"
        )
        .into_boxed_str(),
    )
}

/// The whole WGSL source for a shader id: the prelude, the mode's own body, and the tail that maps it
/// through the five stops. Composed once and kept, because an element shader keys its pipeline on the
/// source text and a fresh `String` every frame would defeat that.
pub fn source(shader: &str) -> Option<&'static str> {
    static SOURCES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let sources = SOURCES.get_or_init(|| BODIES.iter().map(|(id, body)| (*id, compose(body))).collect());
    sources.get(shader).copied()
}

/// The shader id the wall draws for a mode, or `None` when the mode is off or unknown.
pub fn shader_for(mode: &str) -> Option<&'static str> {
    if mode == "brushed-light" {
        return Some("s1");
    }
    MODES.iter().find(|item| item.id == mode).map(|item| item.shader)
}
