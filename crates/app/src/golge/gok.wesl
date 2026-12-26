// Gökyüzü: sabah ışığı, ince bulut, sıra dağlar ve karlı bir yanardağ. Dağlar yöne göre çizilir, geometri yoktur.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sun: vec4<f32>; // yön, w: ayrıntı

fn ih(p: vec2<i32>) -> f32 { var n = u32(p.x) * 374761393u + u32(p.y) * 668265263u; n = (n ^ (n >> 13u)) * 1274126177u; return f32((n ^ (n >> 16u)) & 0xffffffu) / 16777215.0; }
fn h2(p: vec2<f32>) -> f32 { return ih(vec2<i32>(floor(p))); }
fn h1(n: f32) -> f32 { return h2(vec2(n, 7.0)); }
fn n1(x: f32) -> f32 { let i = floor(x); let f = fract(x); return mix(h1(i), h1(i + 1.0), f * f * (3.0 - 2.0 * f)); }
fn n2(p: vec2<f32>) -> f32 {
    let i = floor(p); var f = fract(p); f = f * f * (3.0 - 2.0 * f);
    return mix(mix(h2(i), h2(i + vec2(1., 0.)), f.x), mix(h2(i + vec2(0., 1.)), h2(i + vec2(1., 1.)), f.x), f.y);
}
fn ridge(a: f32, s: f32) -> f32 { return n1(a * 3.0 + s) * 0.55 + n1(a * 9.0 + s * 2.0) * 0.27 + n1(a * 27.0 + s) * 0.12 + n1(a * 80.0 + s) * 0.05; }

fn sky(d: vec3<f32>) -> vec3<f32> {
    let t = max(d.y, 0.0);
    let horizon = vec3(0.86, 0.78, 0.64);
    let mid = vec3(0.30, 0.54, 0.70);
    let top = vec3(0.045, 0.17, 0.36);
    var c = mix(horizon, mid, smoothstep(0.0, 0.26, t));
    c = mix(c, top, smoothstep(0.12, 0.85, t));
    let s = max(dot(d, sun.xyz), 0.0);
    c += vec3(1.0, 0.62, 0.30) * (0.34 * pow(s, 6.0) + 0.5 * pow(s, 60.0));
    return c;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = normalize(in.world_position.xyz - view.world_position.xyz);
    var c = sky(d);
    let s = max(dot(d, sun.xyz), 0.0);
    c += vec3(1.0, 0.86, 0.62) * (smoothstep(0.99955, 0.99975, s) * 14.0 + 2.2 * pow(s, 900.0));
    if d.y > 0.01 && sun.w > 0.5 {
        let r = d.xz / (d.y + 0.14);
        let u = vec2(r.x * 0.86 + r.y * 0.5, (r.y * 0.86 - r.x * 0.5) * 2.4);
        let p = u + 0.55 * vec2(n2(u * 1.3 + 9.0), n2(u * 1.3 + 31.0));
        let w = n2(p * 1.6) * 0.5 + n2(p * 3.7 + 4.0) * 0.27 + n2(p * 8.3) * 0.15 + n2(p * 19.0) * 0.08;
        let k = smoothstep(0.50, 0.80, w) * smoothstep(0.03, 0.22, d.y);
        c = mix(c, vec3(1.0, 0.93, 0.82) * (0.92 + 0.6 * pow(s, 4.0)), k * 0.62);
    }
    // Dağ sıraları, uzaktan yakına.
    let a = atan2(d.z, d.x);
    let e = d.y / max(length(d.xz), 1e-3);
    let px = fwidth(e) + 1e-5;
    let haze = mix(sky(normalize(vec3(d.x, 0.015, d.z))), vec3(0.66, 0.66, 0.60), 0.45);
    // Yanardağ
    let va = a + 1.98;
    let vh = 0.205 * exp(-pow(abs(va) * 3.4, 1.15)) + 0.012 * ridge(a * 5.0, 3.0) - 0.012 * smoothstep(0.035, 0.0, abs(va));
    if e < vh + px {
        let snow = smoothstep(0.075, 0.125, e + 0.05 * (n2(vec2(a * 46.0, e * 60.0)) - 0.5) + 0.03 * (n2(vec2(a * 120.0 + e * 90.0, e * 150.0)) - 0.5) - 0.02);
        let lit = 0.72 + 0.36 * smoothstep(-0.12, 0.12, va + 0.09 * (n2(vec2(a * 40.0 + e * 60.0, e * 50.0)) - 0.5)) * sign(sun.z + 1e-3) * 1.0;
        var gully = 0.5;
        if sun.w > 0.5 { gully = n2(vec2(a * 260.0 + 9.0 * n2(vec2(a * 60.0, e * 30.0)), e * 22.0)); }
        let rock = mix(vec3(0.17, 0.25, 0.35) * (0.80 + 0.45 * gully), vec3(0.93, 0.93, 0.95) * lit * (0.90 + 0.16 * gully), snow);
        c = mix(c, mix(rock, haze, 0.26 + 0.42 * exp(-e * 18.0)), smoothstep(-px, px, vh - e));
    }
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let hgt = (0.085 - f * 0.021) * ridge(a * (1.0 + f * 0.6), 11.0 + f * 17.0) + 0.010;
        let col = mix(vec3(0.21, 0.30, 0.38), vec3(0.24, 0.29, 0.22), f * 0.5);
        let sh = 0.88 + 0.24 * n1(a * 60.0 + e * 150.0 + f * 9.0);
        c = mix(c, mix(col * sh, haze, 0.62 - 0.14 * f + 0.2 * exp(-e * 60.0)), smoothstep(-px, px, hgt - e));
    }
    // Ufka çöken ince pus.
    c = mix(c, haze, 0.55 * exp(-max(e, 0.0) * 55.0));
    if e < 0.0 { c = mix(haze * 0.8, vec3(0.45, 0.40, 0.26), smoothstep(0.0, -0.08, e)); }
    return vec4(c * view.exposure * 1500.0, 1.0);
}
