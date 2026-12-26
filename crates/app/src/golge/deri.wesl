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
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, FragmentOutput};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> herd: array<vec4<f32>>;

fn turn(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let tag = mesh_functions::get_tag(in.instance_index);
    let base = 1u + tag * (1u + 2u * u32(herd[0].x));
    // Üç parça numarası tek sayıda; ağırlıklar yanında.
    let packed = u32(in.uv.x + 0.5);
    let id = vec3<u32>(packed & 63u, (packed >> 6u) & 63u, (packed >> 12u) & 63u);
    let w = vec3<f32>(in.uv.y, in.uv_b.x, max(1.0 - in.uv.y - in.uv_b.x, 0.0));
    var p = vec3<f32>(0.0);
    var n = vec3<f32>(0.0);
@if(!PREPASS_PIPELINE)
    let nr = in.normal;
    for (var i = 0u; i < 3u; i++) {
        let k = base + 1u + id[i] * 2u;
        let q = herd[k];
        p += w[i] * (turn(q, in.position) + herd[k + 1u].xyz);
@if(!PREPASS_PIPELINE)
        n += w[i] * turn(q, nr);
    }
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE) {
    out.world_normal = normalize(n);
    let c = herd[base];
    var rgb = in.color.rgb * mix(vec3(1.0), c.rgb, in.uv_b.y);
    // Düşen yaratık solar.
    rgb = mix(rgb, vec3(dot(rgb, vec3(0.3, 0.55, 0.15))) * 0.8 + 0.02, c.w * 0.55);
    out.color = vec4(rgb, in.color.a);
    // Dinlenme duruşundaki konum: kumaş ve kürk dokusu deriyle birlikte hareket eder.
    out.uv = in.position.xy;
    out.uv_b = vec2(in.position.z, 0.0);
}
    return out;
}

fn hash(p: vec3<f32>) -> f32 { let q = fract(p * 0.3183099 + 0.1); let r = q * 17.0; return fract(r.x * r.y * r.z * (r.x + r.y + r.z)); }
fn noise(x: vec3<f32>) -> f32 {
    let i = floor(x); var f = fract(x); f = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(hash(i), hash(i + vec3(1., 0., 0.)), f.x), mix(hash(i + vec3(0., 1., 0.)), hash(i + vec3(1., 1., 0.)), f.x), f.y),
               mix(mix(hash(i + vec3(0., 0., 1.)), hash(i + vec3(1., 0., 1.)), f.x), mix(hash(i + vec3(0., 1., 1.)), hash(i + vec3(1., 1., 1.)), f.x), f.y), f.z);
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    var pbr = pbr_input_from_standard_material(in, is_front);
    let rough = in.color.a;
    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let dist = length(to_eye);
    // Yakında ince doku: pürüzlü yüzeylerde (kumaş, kürk) güçlü, deride zayıf.
    let q = vec3(in.uv, in.uv_b.x);
    let k = smoothstep(9.0, 2.0, dist) * smoothstep(0.35, 0.9, rough);
    if k > 0.0 {
        let g = noise(q * vec3(210.0, 420.0, 420.0)) - 0.5;
        pbr.material.base_color = vec4(in.color.rgb * (1.0 + 0.34 * g * k), 1.0);
    } else { pbr.material.base_color = vec4(in.color.rgb, 1.0); }
    pbr.material.perceptual_roughness = rough;
    let facing = saturate(dot(pbr.N, to_eye / dist));
    out.color = apply_pbr_lighting(pbr);
    // Tüy ve kumaş kenarında ışık tutan hav.
    let rim = pow(1.0 - facing, 3.0) * smoothstep(0.4, 0.9, rough);
    out.color = vec4(out.color.rgb * (1.0 + 0.9 * rim), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
