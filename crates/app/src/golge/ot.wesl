// Ot öbekleri: rüzgârda salınır, kameradan uzaklaştıkça küçülür.
import bevy_pbr::render::{
    mesh_functions, forward_io::{Vertex, VertexOutput, FragmentOutput}, view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{view, globals},
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> reach: vec4<f32>;
// Engebe yüksekliği: r32float, (x, y) sim ekseninde; relief = (x0, y0, 1/adım, kulvar ya da 0).
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var land: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> relief: vec4<f32>;
fn ground(p: vec2<f32>) -> f32 {
    let dim = vec2<i32>(textureDimensions(land));
    if dim.x < 2 { return 0.0; }
    var y = -p.y;
    if relief.w > 0.0 { y -= round(y / relief.w) * relief.w; }
    let q = (vec2(p.x, y) - relief.xy) * relief.z;
    let i = vec2<i32>(floor(q)); let f = fract(q);
    if i.x < 0 || i.y < 0 || i.x >= dim.x - 1 || i.y >= dim.y - 1 { return 0.0; }
    let a = mix(textureLoad(land, i, 0).r, textureLoad(land, i + vec2(1, 0), 0).r, f.x);
    return mix(a, mix(textureLoad(land, i + vec2(0, 1), 0).r, textureLoad(land, i + vec2(1, 1), 0).r, f.x), f.y);
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let m = mesh_functions::get_world_from_local(in.instance_index);
    // uv: öbek kökü (yerel xz); sap yüksekliği köke göre.
    let root = (m * vec4(in.uv.x, 0.0, in.uv.y, 1.0)).xyz;
    var p = (m * vec4(in.position, 1.0)).xyz;
    let d = distance(root.xz, view.world_position.xz);
    let k = 1.0 - smoothstep(reach.x * 0.55, reach.x, d);
    p = root + (p - root) * k;
    let h = p.y - root.y;
    let g = sin(globals.time * 1.7 + root.x * 0.35 + root.z * 0.22) * 0.5 + sin(globals.time * 3.9 + root.x * 1.3) * 0.2;
    p += vec3(0.42, 0.0, 0.16) * g * h * h * 5.0;
    p.y += ground(root.xz) - 0.004;
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
    // Görünmeyecek kadar küçülen öbek kırpma uzayının dışına atılır (kenar örneklemede kara nokta bırakmasın).
    if k < 0.06 { out.position = vec4(2.0, 2.0, 2.0, 1.0); }
    out.world_normal = vec3(0.0, 1.0, 0.0);
    out.uv = vec2(h, 0.0);
    out.color = in.color;
    return out;
}
@fragment
fn fragment(raw: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;
    // Pikselden küçük üçgende renk eksiye taşabilir (çoklu örnekleme dış değer bulur).
    var in = raw;
    in.color = clamp(raw.color, vec4(0.05), vec4(1.0));
    var pbr = pbr_input_from_standard_material(in, true);
    out.color = apply_pbr_lighting(pbr);
    // Güneşi geçiren sap uçları.
    out.color = vec4(out.color.rgb * (0.50 + 4.0 * clamp(in.uv.x, 0.0, 0.2)), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
