// Yaratık derisi: çift kuaterniyonla giydirme, doku/köşe renkli iki kip, malzeme başına ışık.
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::view,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput};

// [np, n, dizili, ayrıntı], np x [parça merkezi, yarıçap], sonra yaratık başına [renk, düşük] [saç rengi, ton] ve parça başına (kuaterniyon, öteleme).
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> herd: array<vec4<f32>>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var maps_s: sampler;

fn turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
fn qmul(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> { return vec4(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz)); }

@if(!PREPASS_PIPELINE)
struct Out {
    @builtin(position) position: vec4<f32>, @location(0) world: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) rest: vec3<f32>, @location(3) color: vec4<f32>,
    @location(4) tint: f32, @location(5) @interpolate(flat) base: u32,
}
@if(PREPASS_PIPELINE)
alias Out = VertexOutput;

@vertex
fn vertex(in: Vertex) -> Out {
    var out: Out;
    let np = u32(herd[0].x);
    let base = 1u + np + mesh_functions::get_tag(in.instance_index) * (2u + 2u * np);
    // Üç parça numarası tek sayıda; ağırlıklar yanında.
    let packed = u32(in.uv.x + 0.5);
    let id = vec3<u32>(packed & 63u, (packed >> 6u) & 63u, (packed >> 12u) & 63u);
    let w = vec3<f32>(in.uv.y, in.uv_b.x, max(1.0 - in.uv.y - in.uv_b.x, 0.0));
    // Çift kuaterniyon: bükülen dirsek, omuz ve diz hacmini korur.
    let q0 = herd[base + 2u + id[0] * 2u];
    var r = vec4<f32>(0.0);
    var d = vec4<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        let k = base + 2u + id[i] * 2u;
        let q = herd[k];
        let s = select(-w[i], w[i], dot(q, q0) >= 0.0);
        r += s * q;
        d += (0.5 * s) * qmul(vec4(herd[k + 1u].xyz, 0.0), q);
    }
    let l = 1.0 / length(r);
    r *= l; d *= l;
    let p = turn(r, in.position) + 2.0 * (r.w * d.xyz - d.w * r.xyz + cross(r.xyz, d.xyz));
    out.position = position_world_to_clip(p);
@if(!PREPASS_PIPELINE) {
    // Kumaş altındaki deri 5 cm geride sayılır: kol kalkınca gömlekten sızan küçük yama, kumaşın arkasında kalır.
    if in.color.a < 17.5 && in.color.a > 1.5 && in.uv_b.y > 0.0 {
        let back = position_world_to_clip(p + normalize(p - view.world_position.xyz) * 0.05 * in.uv_b.y);
        out.position.z = back.z / back.w * out.position.w;
    }
}
@if(PREPASS_PIPELINE) {
    out.world_position = vec4(p, 1.0);
}
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE) {
    out.world = p;
    out.normal = turn(r, in.normal);
    out.color = in.color;
    out.rest = in.position;
    out.tint = in.uv_b.y;
    out.base = base;
}
    return out;
}

fn hash(p: vec3<f32>) -> f32 { let q = fract(p * 0.3183099 + 0.1); let r = q * 17.0; return fract(r.x * r.y * r.z * (r.x + r.y + r.z)); }
fn noise(x: vec3<f32>) -> f32 {
    let i = floor(x); var f = fract(x); f = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(hash(i), hash(i + vec3(1., 0., 0.)), f.x), mix(hash(i + vec3(0., 1., 0.)), hash(i + vec3(1., 1., 0.)), f.x), f.y),
               mix(mix(hash(i + vec3(0., 0., 1.)), hash(i + vec3(1., 0., 1.)), f.x), mix(hash(i + vec3(0., 1., 1.)), hash(i + vec3(1., 1., 1.)), f.x), f.y), f.z);
}
const SUN: vec3<f32> = vec3(0.5053, 0.4649, 0.7276);

@if(!PREPASS_PIPELINE)
struct Pixel { @location(0) color: vec4<f32>, @if(MULTISAMPLED) @builtin(sample_mask) mask: u32 }

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: Out, @builtin(front_facing) is_front: bool) -> Pixel {
    var out: Pixel;
    let c = herd[in.base];
    let look = herd[in.base + 1u];
    let to_eye = view.world_position.xyz - in.world;
    let dist = length(to_eye);
    let near = smoothstep(9.0, 2.0, dist) * herd[0].w;
    var n = normalize(in.normal);
    var rgb = in.color.rgb;
    var rough = in.color.a;
    var fuzz = 0.0;   // kenarda ışık tutan hav
    var warm = 0.0;   // deri altında dağılan ışık
    var occ = 1.0;
    var shine = 0.35;
    var alpha = 1.0;
    if in.color.a > 1.5 {
        // Dokulu insan: renk = (u, v, kapanma), a = 2 + tür * 16 + katman.
        let code = i32(in.color.a - 1.5);
        let kind = code / 16;
        let uv = in.color.xy;
        let t = textureSample(maps, maps_s, uv, code % 16);
        occ = in.color.b;
        if kind == 0 { // deri
            rgb = mix(vec3(dot(t.rgb, vec3(0.3, 0.55, 0.15))), t.rgb, 0.84) * mix(vec3(1.0), vec3(0.80, 0.70, 0.62), look.a);
            let pore = noise(in.rest * 1500.0) - 0.5;
            rgb *= 1.0 + 0.10 * pore * near;
            rough = 0.50 + 0.10 * pore * near;
            warm = 1.0; shine = 0.40;
        } else if kind == 1 || kind == 5 { // kumaş, ayakkabı
            let sh = select(t.r, dot(t.rgb, vec3(0.34)), kind == 5);
            let family = mix(vec3(dot(c.rgb, vec3(0.3, 0.55, 0.15))), c.rgb, 0.88) * 0.80;
            if kind == 1 {
                rgb = mix(vec3(0.020, 0.026, 0.042), family, in.tint) * (0.45 + 0.62 * sh);
                // Kırışık haritası: teğet uzayı ekran türevlerinden.
                let g = (t.gb * 2.0 - 1.0) * 2.2;
                let dp1 = dpdx(in.world); let dp2 = dpdy(in.world); let du1 = dpdx(uv); let du2 = dpdy(uv);
                let a = cross(dp2, n); let b = cross(n, dp1);
                let tt = a * du1.x + b * du2.x; let bb = a * du1.y + b * du2.y;
                n = normalize(n + (tt * g.x - bb * g.y) * inverseSqrt(max(max(dot(tt, tt), dot(bb, bb)), 1e-20)));
                // Haritanın düz kaldığı yerde bol kumaşın yumuşak kıvrımları.
                if herd[0].w > 0.5 && dist < 24.0 {
                let fold = in.rest * vec3(15.0, 15.0, 7.0) + vec3(0.0, in.rest.z * 9.0, 0.0);
                let f0 = noise(fold);
                n = normalize(n + (vec3(noise(fold + vec3(0.35, 0.0, 0.0)), noise(fold + vec3(0.0, 0.0, 0.35)), noise(fold + vec3(0.0, 0.35, 0.0))) - f0) * 0.95);
                rgb *= 0.86 + 0.28 * f0;
                }
                let weave = sin(in.rest.z * 2600.0) * sin((in.rest.y + in.rest.x) * 2600.0);
                rgb *= 1.0 + (0.10 * weave + 0.16 * (noise(in.rest * 900.0) - 0.5)) * near;
                rough = 0.92; fuzz = 0.8; shine = 0.2;
            } else {
                rgb = mix(vec3(0.70, 0.68, 0.64) * (0.86 + 0.14 * sin(in.rest.z * 900.0) * near), mix(vec3(0.022), family * 1.05, smoothstep(0.10, 0.32, sh)), in.tint);
                rough = mix(0.9, 0.55, in.tint);
            }
        } else if kind == 2 { // saç
            alpha = t.a;
            let s = t.r * 2.6;
            rgb = look.rgb * (0.25 + 0.75 * s * s);
            rough = 0.62; fuzz = 0.5; shine = 0.3;
        } else if kind == 3 { // göz: üst kapağın gölgesi ve ıslak parlaklık
            rgb = mix(vec3(dot(t.rgb, vec3(0.34))), t.rgb, 0.55) * vec3(1.02, 0.98, 0.94);
            rough = 0.14; occ = 0.80; shine = 0.5;
        } else { // kaş (0) ve kirpik (1)
            alpha = smoothstep(0.15, 0.75, t.a);
            rgb = mix(look.rgb * 0.55, vec3(0.008), in.tint);
            rough = 0.95; occ = mix(1.0, 0.1, in.tint); shine = 0.0;
        }
    } else {
        // Köşe renkli hayvan: tint aile rengi payı.
        rgb = rgb * mix(vec3(1.0), c.rgb, clamp(in.tint, 0.0, 1.0)) * (1.0 + 0.30 * (look.a - 0.5) * (1.0 - in.tint));
        let fur = smoothstep(0.70, 0.85, rough);
        if near > 0.0 {
            let q = in.rest;
            // Kürk: sırt boyunca uzayan tel; pul: küçük kabarcıklar.
            let g = noise(q * vec3(170.0, 520.0, 430.0) + noise(q * 60.0) * 3.0) - 0.5;
            let s = noise(q * 260.0) - 0.5;
            rgb *= 1.0 + near * mix(0.35 * s, 0.62 * g, fur);
            n = normalize(n + vec3(g, s, -g) * near * mix(0.12, 0.22, fur));
        }
        fuzz = fur; occ = 1.0;
        shine = mix(0.45, 0.15, fur);
    }
@if(MULTISAMPLED) {
    // Saç teli kenarı: saydamlık örnek maskesiyle yumuşar.
    let a4 = clamp(alpha * 1.35 - 0.12, 0.0, 1.0) * 4.0 + 0.5;
    out.mask = (1u << u32(a4)) - 1u;
    if out.mask == 0u { discard; }
}
@if(!MULTISAMPLED) {
    if alpha < 0.45 { discard; }
}
    // Düşen yaratık solar.
    rgb = mix(rgb, vec3(dot(rgb, vec3(0.3, 0.55, 0.15))) * 0.8 + 0.02, c.w * 0.55);
    // Yere bakan ve yere yakın yüzey gökten daha az ışık alır.
    occ *= mix(1.0, 0.62 + 0.38 * smoothstep(0.0, 0.35, in.rest.z), 0.5 - 0.5 * n.y);
    if !is_front && in.color.a > 1.5 { n = -n; }

    var vo: VertexOutput;
    vo.position = in.position;
    vo.world_position = vec4(in.world, 1.0);
    vo.world_normal = n;
    var pbr = pbr_input_from_standard_material(vo, true);
    pbr.N = n;
    pbr.material.base_color = vec4(rgb * (0.55 + 0.45 * occ), 1.0);
    pbr.material.perceptual_roughness = rough;
    pbr.material.reflectance = vec3(shine);
    pbr.diffuse_occlusion = vec3(occ);
    pbr.specular_occlusion = occ;
    out.color = apply_pbr_lighting(pbr);
    let facing = saturate(dot(n, to_eye / dist));
    let ndl = dot(n, SUN);
    // Deri: gölge sınırında kızıl geçiş.
    let bleed = saturate((ndl + 0.30) / 1.30) - saturate(ndl);
    out.color += vec4(rgb * vec3(1.0, 0.34, 0.20) * (warm * bleed * occ * 1500.0 * view.exposure), 0.0);
    out.color = vec4(out.color.rgb * (1.0 + fuzz * 0.9 * pow(1.0 - facing, 3.0)), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
