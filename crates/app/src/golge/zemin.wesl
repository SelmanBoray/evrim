// Bozkır zemini: kuru ot ve toprak, üstünde kireçle çizilmiş metre çizgileri ve sayılar.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::view,
};
struct Track { record: f32, half: f32, lane: f32, detail: f32 }
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> track: Track;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var digits: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var digits_s: sampler;

// Sürü tamponu (deri.wesl ile aynı): ayakların dibine düşen temas gölgesi için.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> herd: array<vec4<f32>>;
fn turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
/// Kulvardaki yaratığın parça küreleri göğün ne kadarını kapatıyor (0..1).
fn contact(p: vec3<f32>, n: vec3<f32>, who: i32) -> f32 {
    let np = u32(herd[0].x);
    if who < 0 || who >= i32(herd[0].y) { return 0.0; }
    let base = 1u + np + u32(who) * (2u + 2u * np);
    if herd[base].w > 1.5 { return 0.0; } // kamera önünden çekilip gizlenen
    var o = 0.0;
    for (var i = 0u; i < np; i++) {
        let b = herd[1u + i];
        let d = turn(herd[base + 2u + 2u * i], b.xyz) + herd[base + 3u + 2u * i].xyz - p;
        let l2 = max(dot(d, d), b.w * b.w);
        o += max(dot(d, n), 0.0) * b.w * b.w / (l2 * sqrt(l2));
    }
    return o;
}

fn ih(p: vec2<i32>) -> f32 { var n = u32(p.x) * 374761393u + u32(p.y) * 668265263u; n = (n ^ (n >> 13u)) * 1274126177u; return f32((n ^ (n >> 16u)) & 0xffffffu) / 16777215.0; }
fn h2(p: vec2<f32>) -> f32 { return ih(vec2<i32>(floor(p))); }
fn n2(p: vec2<f32>) -> f32 {
    let i = floor(p); var f = fract(p); f = f * f * (3.0 - 2.0 * f);
    return mix(mix(h2(i), h2(i + vec2(1., 0.)), f.x), mix(h2(i + vec2(0., 1.)), h2(i + vec2(1., 1.)), f.x), f.y);
}
/// Kenarı yumuşatılmış çizgi; uzakta incelip solarak titremez.
fn line(d: f32, w: f32, fw: f32) -> f32 { return (1.0 - smoothstep(w - fw * 0.5, w + fw, d)) * clamp(w * 2.5 / fw, 0.0, 1.0); }

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xz;
    let dist = length(view.world_position.xyz - in.world_position.xyz);
    let fw = max(fwidth(p), vec2(1e-4));
    let big = n2(p * 0.035) * 0.6 + n2(p * 0.11 + 7.0) * 0.4;
    let mid = n2(p * 0.9) * 0.6 + n2(p * 2.3 + 3.0) * 0.4;
    var fine = 0.5;
    if dist < 45.0 && track.detail > 0.5 { fine = mix(0.5, n2(p * 14.0) * 0.55 + n2(p * vec2(41.0, 47.0)) * 0.45, smoothstep(45.0, 8.0, dist)); }
    let inside = smoothstep(track.half + 3.0, track.half, abs(p.y)) * smoothstep(-7.0, -4.0, p.x);
    let soil = mix(vec3(0.27, 0.185, 0.115), vec3(0.42, 0.30, 0.195), mid);
    let grass = mix(vec3(0.150, 0.175, 0.080), vec3(0.36, 0.325, 0.180), big * 0.7 + mid * 0.3);
    let cover = smoothstep(0.30, 0.62, big * 0.5 + mid * 0.32 + fine * 0.30 - inside * 0.10);
    var c = mix(soil, grass, cover) * (0.52 + 0.80 * fine);
    // Engebe: köşe rengi çukur/tümsek (0.5 düz); çukur nemli ve koyu, tepe tozlu ve açık, dik yamaçta toprak.
    let bump = in.color.r * 2.0 - 1.0;
    // Alçak sabah ışığında bile okunsun diye eğim ışıklandırmada büyütülür.
    if inside > 0.0 { pbr.N = normalize(vec3(pbr.N.x * 2.1, pbr.N.y, pbr.N.z * 2.1)); }
    let steep = smoothstep(0.02, 0.16, 1.0 - pbr.N.y);
    c = mix(c, soil * (0.52 + 0.80 * fine), steep * 0.7);
    c *= select(1.0 + 0.55 * bump, 1.0 + 0.62 * bump, bump < 0.0);
    // Saman kırıntısı ve çakıl: yakında keskin.
    if dist < 16.0 && track.detail > 0.5 {
        let k = smoothstep(16.0, 4.0, dist);
        let st = smoothstep(0.84, 0.94, n2(p * vec2(34.0, 190.0) + n2(p * 5.0) * 14.0));
        let gr = smoothstep(0.86, 0.93, n2(p * 95.0));
        // Çatlak kabuk ve ince toz: yakında zemin bulanık kalmasın.
        let grit = n2(p * 170.0) * 0.6 + n2(p * 410.0) * 0.4;
        c *= 1.0 + (grit - 0.5) * 0.55 * smoothstep(9.0, 2.0, dist);
        c = mix(c, vec3(0.62, 0.52, 0.30), st * 0.55 * k);
        c = mix(c, vec3(0.30, 0.27, 0.24), gr * 0.5 * k);
    }
    // Uzak tepelerde tarla yamaları.
    let far = smoothstep(130.0, 260.0, length(p - vec2(60.0, 0.0)));
    if far > 0.0 {
    let cell = floor(p * vec2(0.012, 0.016) + n2(p * 0.006) * 1.6);
    c = mix(c, mix(vec3(0.18, 0.23, 0.09), vec3(0.52, 0.43, 0.22), h2(cell)) * (0.8 + 0.4 * mid), far * 0.75);
    }

    // Kireç: metre çizgisi ince, 5 metre kalın; sayılar her 6 kulvarda bir.
    var chalk = 0.0;
    if inside > 0.01 && p.x > -4.0 {
        let wear = smoothstep(0.18, 0.62, fine * 0.55 + mid * 0.6);
        let m = abs(fract(p.x + 0.5) - 0.5);
        chalk = max(chalk, line(m, 0.012, fw.x) * 0.50 * step(0.5, p.x));
        let m5 = abs(fract(p.x / 5.0 + 0.5) - 0.5) * 5.0;
        chalk = max(chalk, line(m5, 0.040, fw.x) * step(-0.5, p.x));
        chalk = max(chalk, line(abs(p.x), 0.085, fw.x));
        let l = abs(fract(p.y / track.lane) - 0.5) * track.lane;
        chalk = max(chalk, line(track.lane * 0.5 - l, 0.010, fw.y) * 0.22);
        // Sayı: 5 m çizgisinin hemen ötesinde, koşu yönünden okunur.
        let five = floor(p.x / 5.0);
        let u = p.x - five * 5.0;
        let block = track.lane * 6.0;
        let side = fract(p.y / block) * block - block * 0.5;
        let v = 1.0 - (u - 0.14) / 0.92;
        let val = i32(five) * 5;
        if val > 0 && val < 1000 && v > 0.0 && v < 1.0 {
            let count = select(select(1, 2, val >= 10), 3, val >= 100);
            let x = side / 0.56 + f32(count) * 0.5;
            let k = i32(floor(x));
            if k >= 0 && k < count {
                var dgt = val;
                for (var j = 0; j < count - 1 - k; j++) { dgt = dgt / 10; }
                dgt = dgt % 10;
                let g = textureSampleLevel(digits, digits_s, vec2((f32(dgt) + fract(x)) / 10.0, v), clamp(log2(max(fw.x, fw.y) * 140.0), 0.0, 5.0)).r;
                chalk = max(chalk, smoothstep(0.35, 0.65, g) * 0.92);
            }
        }
        c = mix(c, vec3(0.86, 0.83, 0.75), chalk * wear * 0.86);
        // Rekor çizgisi: kiremit kırmızısı kireç.
        if track.record > 0.5 { c = mix(c, vec3(0.70, 0.085, 0.035), line(abs(p.x - track.record), 0.055, fw.x) * mix(wear, 1.0, 0.5)); }
    }
    // Uzak yamaçta çalı benekleri: tepeler düz boya gibi durmasın.
    let away = smoothstep(70.0, 130.0, abs(p.y) + max(p.x - 210.0, 0.0));
    if away > 0.0 && track.detail > 0.5 { c = mix(c, vec3(0.105, 0.130, 0.055), away * 0.62 * smoothstep(0.62, 0.78, n2(p * 0.16) * 0.55 + n2(p * 0.47 + 5.0) * 0.45)); }
    var occ = 1.0;
    if dist < 32.0 && herd[0].w > 0.5 && inside > 0.0 {
        let l = p.y / track.lane;
        let k = i32(round(l));
        let side = select(-1, 1, l > round(l));
        var o = 0.0;
        if herd[0].z > 0.5 {
            o = contact(in.world_position.xyz, pbr.N, select(-2 * k, 2 * k - 1, k > 0));
            let m = k + side;
            o += contact(in.world_position.xyz, pbr.N, select(-2 * m, 2 * m - 1, m > 0));
        } else { for (var i = 0; i < min(i32(herd[0].y), 4); i++) { o += contact(in.world_position.xyz, pbr.N, i); } }
        occ = 1.0 - saturate(o * 0.85) * 0.80 * smoothstep(32.0, 20.0, dist);
    }
    pbr.material.base_color = vec4(c * (0.45 + 0.55 * occ), 1.0);
    pbr.diffuse_occlusion = vec3(occ);
    pbr.material.perceptual_roughness = 0.95;
    // Küçük kabartı.
    if dist < 25.0 && track.detail > 0.5 {
        let e = 0.03;
        let g = vec2(n2((p + vec2(e, 0.)) * 14.0) - n2((p - vec2(e, 0.)) * 14.0), n2((p + vec2(0., e)) * 14.0) - n2((p - vec2(0., e)) * 14.0));
        let f = 0.004;
        let h = vec2(n2((p + vec2(f, 0.)) * 95.0) - n2((p - vec2(f, 0.)) * 95.0), n2((p + vec2(0., f)) * 95.0) - n2((p - vec2(0., f)) * 95.0)) * smoothstep(10.0, 2.0, dist);
        pbr.N = normalize(pbr.N - vec3(g.x, 0.0, g.y) * 0.42 * smoothstep(25.0, 5.0, dist) - vec3(h.x, 0.0, h.y) * 0.40);
    }
    out.color = apply_pbr_lighting(pbr);
    // Uzaktaki tepe ufuk rengine karışır; tarla ile dağ arasında dikiş kalmaz.
    let air = 1.0 - exp(-pow(max(dist - 45.0, 0.0) / 420.0, 1.15));
    out.color = vec4(mix(out.color.rgb, vec3(0.66, 0.66, 0.60) * 1500.0 * view.exposure, air * 0.80), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
