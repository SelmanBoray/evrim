// Ot öbekleri: rüzgârda salınır, kameradan uzaklaştıkça küçülür.
import bevy_pbr::render::{
    mesh_functions, forward_io::{Vertex, VertexOutput, FragmentOutput}, view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material, pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}, mesh_view_bindings::{view, globals},
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> reach: vec4<f32>;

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
