// İlerleme: en iyi ve ortalama, nesil nesil. Kesikli dikey çizgi: soy tükendi, yeni aileler başladı.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<storage, read> d: array<vec4<f32>>;

fn seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 { let v = b - a; let t = saturate(dot(p - a, v) / max(dot(v, v), 1e-6)); return length(p - a - v * t); }

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let n = i32(d[0].x); let top = max(d[0].y, 1e-3); let grid = d[0].z;
    let p = in.uv * in.size;
    var c = vec4(0.0);
    let v = (1.0 - in.uv.y) * top;
    let gy = abs(fract(v / grid + 0.5) - 0.5) * grid / top * in.size.y;
    if gy < 0.6 { c = vec4(0.93, 0.88, 0.78, 0.13); }
    if n < 1 { return c; }
    let dx = in.size.x / f32(max(n - 1, 1));
    let i = i32(floor(p.x / dx));
    var db = 1e3; var dm = 1e3;
    let reach = i32(clamp(ceil(3.0 / dx), 1.0, 8.0));
    for (var k = max(i - reach, 0); k <= min(i + reach, n - 2); k++) {
        let a = d[1 + k]; let b = d[2 + k];
        let xa = f32(k) * dx; let xb = xa + dx;
        db = min(db, seg(p, vec2(xa, (1.0 - a.x / top) * in.size.y), vec2(xb, (1.0 - b.x / top) * in.size.y)));
        dm = min(dm, seg(p, vec2(xa, (1.0 - a.y / top) * in.size.y), vec2(xb, (1.0 - b.y / top) * in.size.y)));
    }
    let near = clamp(i32(round(p.x / dx)), 0, n - 1);
    if d[1 + near].z > 0.5 && abs(p.x - f32(near) * dx) < 1.0 && fract(p.y / 8.0) < 0.6 { c = vec4(0.93, 0.88, 0.78, 0.6); }
    let j = clamp(i, 0, n - 1);
    let mean = mix(d[1 + j].y, d[1 + min(j + 1, n - 1)].y, fract(p.x / dx));
    if v < mean { c = max(c, vec4(0.56, 0.78, 0.74, 0.16)); }
    c = mix(c, vec4(0.56, 0.78, 0.74, 1.0), 1.0 - smoothstep(0.8, 1.9, dm));
    c = mix(c, vec4(0.90, 0.47, 0.03, 1.0), 1.0 - smoothstep(1.1, 2.3, db));
    return c;
}
