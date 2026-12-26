// Çip: her kare bir nöron. Dolum = zar gerilimi / eşik, parlama = az önce atılan gerçek spike.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<storage, read> d: array<vec4<f32>>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let n = u32(d[0].x);
    let p = in.uv * in.size;
    for (var g = 0u; g < n; g++) {
        let r = d[1u + g * 3u];             // x, y, genişlik, yükseklik (0..1)
        let m = d[2u + g * 3u];             // sütun, satır, ilk hücre, hücre sayısı
        let q = d[3u + g * 3u];             // renk, tür
        let o = r.xy * in.size; let s = r.zw * in.size;
        let l = p - o;
        if any(l < vec2(0.0)) || any(l >= s) { continue; }
        let cs = s / m.xy;
        let ij = floor(l / cs);
        let k = ij.y * m.x + ij.x;
        if k >= m.w { return vec4(0.0); }
        let v = d[32u + u32(m.z + k)];
        let gap = select(max(1.0, min(cs.x, cs.y) * 0.10), 2.0, q.w > 0.5);
        let e = fract(l / cs) * cs;
        let inside = min(min(e.x, cs.x - e.x), min(e.y, cs.y - e.y)) - gap;
        if inside < 0.0 {
            // Parlama hücre dışına hafif taşar.
            return vec4(q.rgb, v.y * 0.35 * step(q.w, 0.5));
        }
        if q.w > 0.5 {
            // Kas çubuğu: orta çizgiden komut, altta tork oranı.
            if v.w < 0.5 { return vec4(0.0); }
            let x = (e.x - gap) / (cs.x - 2.0 * gap) * 2.0 - 1.0;
            let y = (e.y - gap) / (cs.y - 2.0 * gap);
            var c = vec4(q.rgb, 0.10);
            if y < 0.62 && x * sign(v.x) > 0.0 && abs(x) < abs(v.x) { c = vec4(q.rgb, 0.95); }
            if y > 0.74 && (x + 1.0) * 0.5 < v.y { c = vec4(0.93, 0.88, 0.78, 0.85); }
            if abs(x) < 0.02 { c = vec4(0.93, 0.88, 0.78, 0.6); }
            return c;
        }
        let up = 1.0 - (e.y - gap) / (cs.y - 2.0 * gap);
        var a = 0.13;
        if up < v.x { a = 0.46; }
        let edge = 1.0 - smoothstep(0.0, 1.2, inside);
        a = max(a, edge * 0.42);
        let col = mix(q.rgb, vec3(1.0, 0.97, 0.88), v.y);
        return vec4(col, max(a, v.y));
    }
    return vec4(0.0);
}
