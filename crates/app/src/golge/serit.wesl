// Spike şeridi: her çizgi gerçek bir spike. Bir kası birlikte süren motor nöronları tek satırdadır, parlaklık
// o anda kaçının attığını gösterir. Tampon: başlık, bantlar, sonra tik başına bit satırı.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<storage, read> d: array<u32>;

fn f(i: u32) -> f32 { return bitcast<f32>(d[i]); }

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let cols = d[0]; let words = d[1]; let head = d[2]; let bands = d[3];
    let px = in.uv * in.size;
    var c = vec4(0.0);
    // Zaman: sağ kenar şimdi. `cols` halkanın boyu, `view` görünen pencere.
    let view = f32(d[4]);
    let t1 = view * (1.0 - in.uv.x);
    let step = view / in.size.x;
    // Yarım saniyede bir (250 tik) ince çizgi; spike'larla birlikte kayar.
    let since = (t1 - f32(d[5]) + 250.0 * 8.0) % 250.0;
    if since < step { c = vec4(0.95, 0.92, 0.85, 0.13); }
    for (var b = 0u; b < bands; b++) {
        let k = 8u + b * 8u;
        let y0 = f(k + 2u) * in.size.y; let y1 = f(k + 3u) * in.size.y;
        if px.y < y0 || px.y >= y1 { continue; }
        let start = d[k]; let len = d[k + 1u];
        let col = vec3(f(k + 4u), f(k + 5u), f(k + 6u));
        let pool = max(d[k + 7u], 1u);       // satır başına nöron; 0: temas
        let rows = max(len / pool, 1u);
        let h = (y1 - y0) / f32(rows);
        let row = min(u32((px.y - y0) / h), rows - 1u);
        let y = (px.y - y0) - f32(row) * h;
        let bar = d[k + 7u] == 0u;
        // Satırlar arasında boşluk: her nöron kendi çizgisinde.
        if h > 3.0 && y > h - max(1.0, h * 0.22) { return c; }
        if c.w == 0.0 { c = vec4(col, 0.030); }
        let first = start + row * pool;
        var hit = 0.0;
        // Spike en az 2,2 piksel genişliğinde bir çubuktur.
        let reach = select(max(1.0, 2.2 * step), step, bar);
        let a = i32(floor(t1 - reach * 0.5)); let z = i32(floor(t1 + reach * 0.5));
        for (var t = a; t <= z; t++) {
            if t < 0 || t >= i32(view) { continue; }
            let slot = (head + cols - 1u - u32(t)) % cols;
            for (var bit = first; bit < first + pool; bit++) { hit += f32((d[80u + slot * words + (bit >> 5u)] >> (bit & 31u)) & 1u); }
        }
        // Yeni spike parlak doğar, eskidikçe yatışır.
        let young = exp(-t1 / 28.0);
        if pool > 1u {
            // Dinlenen motor nöronu 8 tikte bir, en çok 4 tikte bir atar: payı tepe sıklığa oranlanır.
            let rate = min(4.0 * hit / f32(pool) / f32(z - a + 1), 1.0);
            if hit > 0.0 { c = vec4(mix(col, vec3(1.0, 0.97, 0.88), young * 0.6), 0.08 + 0.92 * rate); }
        } else if hit > 0.0 { c = vec4(mix(col, vec3(1.0, 0.97, 0.88), young * 0.8), select(mix(0.72, 1.0, young), 0.55, bar)); }
    }
    return c;
}
