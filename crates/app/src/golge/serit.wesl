// Spike şeridi: her çizgi gerçek bir spike. Tampon: başlık, bantlar, sonra tik başına bit satırı.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<storage, read> d: array<u32>;

fn f(i: u32) -> f32 { return bitcast<f32>(d[i]); }

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let cols = d[0]; let words = d[1]; let head = d[2]; let bands = d[3];
    let px = in.uv * in.size;
    var c = vec4(0.0);
    // Zaman: sağ kenar şimdi. Bir piksel birden çok tike düşebilir.
    let t1 = f32(cols) * (1.0 - in.uv.x);
    let step = f32(cols) / in.size.x;
    for (var b = 0u; b < bands; b++) {
        let k = 8u + b * 8u;
        let y0 = f(k + 2u) * in.size.y; let y1 = f(k + 3u) * in.size.y;
        if px.y < y0 || px.y >= y1 { continue; }
        let start = d[k]; let len = d[k + 1u];
        let col = vec3(f(k + 4u), f(k + 5u), f(k + 6u));
        let h = (y1 - y0) / f32(len);
        let row = min(u32((px.y - y0) / h), len - 1u);
        c = vec4(col, 0.022 + 0.018 * f32((row / 4u) & 1u));
        let bar = d[k + 7u] == 1u;
        if bar && fract((px.y - y0) / h) > 0.80 { return vec4(0.0); }
        let bit = start + row;
        var hit = 0.0;
        // Spike en az 1.6 piksel genişliğinde çizilir.
        let reach = select(max(step, 1.6 * step), step, bar);
        let a = i32(floor(t1 - reach * 0.5)); let z = i32(floor(t1 + reach * 0.5));
        for (var t = a; t <= z; t++) {
            if t < 0 || t >= i32(cols) { continue; }
            let slot = (head + cols - 1u - u32(t)) % cols;
            let w = d[80u + slot * words + (bit >> 5u)];
            if ((w >> (bit & 31u)) & 1u) == 1u { hit = 1.0; }
        }
        if hit > 0.0 { c = vec4(col, select(0.95, 0.62, bar)); }
    }
    return c;
}
