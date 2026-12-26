//! Betikli çekim ve ölçüm: pencere açmadan gerçek programı sürer, resim/video yazar.
//! evrim --cekim KLASOR --betik "basla insansi; bekle 4; cek izleme; kayit yuruyus 6; cik" [--boyut 1920x1080] [--kalite orta]
use crate::{camera::*, state::*};
use bevy::{asset::RenderAssetUsages, diagnostic::DiagnosticsStore, prelude::*, render::{render_resource::{TextureFormat, TextureUsages}, view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk}}};
use std::{collections::VecDeque, io::Write, path::PathBuf, process::{Child, Command as Proc, Stdio}, sync::{Arc, Mutex}, time::Instant};

#[derive(Resource)]
pub struct Script { dir: PathBuf, steps: VecDeque<String>, wait: f32, bodies: Vec<String>, rec: Option<Rec>, size: UVec2, bench: Option<Bench>, warm: f32, tail: u32 }
struct Rec { proc_: Arc<Mutex<Option<Child>>>, left: u32, acc: f32 }
/// Ana iş parçacığının bir kareye harcadığı süre (oyun döngüsü, çizim komutları hariç).
#[derive(Resource)]
pub struct MainTime(Instant, Vec<f32>);
impl Default for MainTime { fn default() -> Self { Self(Instant::now(), vec![]) } }
pub fn main_begin(mut m: ResMut<MainTime>) { m.0 = Instant::now(); }
pub fn main_end(mut m: ResMut<MainTime>, s: Option<Res<Script>>) { if s.is_some_and(|s| s.bench.is_some()) { let t = m.0.elapsed().as_secs_f32() * 1000.0; m.1.push(t); } }
struct Bench { name: String, t: Vec<f32>, left: f32, last: Instant, cpu: f64, clock: Option<f64>, wall: Instant, stalls: u32, gaps: Vec<f32> }

pub fn target(images: &mut Assets<Image>, size: UVec2) -> Handle<Image> {
    let mut i = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    i.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    i.asset_usage = RenderAssetUsages::RENDER_WORLD;
    images.add(i)
}
impl Script {
    pub fn new(dir: &str, script: &str, bodies: Vec<String>, size: UVec2) -> Self {
        let _ = std::fs::create_dir_all(dir);
        Self { dir: dir.into(), steps: script.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(), wait: 0.5, bodies, rec: None, size, bench: None, warm: 0.0, tail: 0 }
    }
}
/// Sürecin harcadığı işlemci süresi (sn); yalnız Linux.
fn cpu_time() -> f64 {
    std::fs::read_to_string("/proc/self/stat").ok().and_then(|s| { let f: Vec<&str> = s.rsplit(") ").next()?.split(' ').collect(); Some((f[11].parse::<f64>().ok()? + f[12].parse::<f64>().ok()?) / 100.0) }).unwrap_or(0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn run(mut commands: Commands, script: Option<ResMut<Script>>, off: Res<Offscreen>, time: Res<Time>, mut acts: MessageWriter<Act>, mut rig: ResMut<Rig>, skins: Res<crate::herd::Skins>, mut exit: MessageWriter<AppExit>, diag: Res<DiagnosticsStore>, ui: Res<Ui>, mut q: ResMut<Quality>, mut main: ResMut<MainTime>, sim: Res<crate::sim::Sim>) {
    let (Some(mut s), Some(img)) = (script, off.0.clone()) else { return };
    let s = &mut *s;
    let dt = time.delta_secs();
    s.warm += dt;
    if let Some(b) = &mut s.bench {
        let now = Instant::now();
        b.t.push((now - b.last).as_secs_f32() * 1000.0);
        b.last = now;
        b.left -= dt;
        if sim.fresh { b.gaps.push(sim.gap * 1000.0); }
        if b.left > 0.0 { return; }
        let wall: f32 = b.t.iter().sum::<f32>() / 1000.0;
        let mut t = b.t.clone();
        t.sort_by(f32::total_cmp);
        let at = |p: f32| t[((t.len() - 1) as f32 * p) as usize];
        println!("OLCUM {}: {} kare, ort {:.2} ms, %50 {:.2}, %95 {:.2}, %99 {:.2}, en kötü {:.2} ms; süreç işlemci {:.0}% (tek çekirdek = 100)", b.name, t.len(), wall * 1000.0 / t.len() as f32, at(0.5), at(0.95), at(0.99), at(1.0), (cpu_time() - b.cpu) / wall as f64 * 100.0);
        let mut m = std::mem::take(&mut main.1);
        m.sort_by(f32::total_cmp);
        if !m.is_empty() { println!("  ana döngü: ort {:.2} ms, %95 {:.2} ms", m.iter().sum::<f32>() / m.len() as f32, m[(m.len() - 1) * 95 / 100]); }
        let mut g: Vec<(String, f64)> = diag.iter().filter(|d| d.path().as_str().contains("elapsed_gpu")).filter_map(|d| Some((d.path().as_str().to_string(), d.average()?))).collect();
        g.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("  GPU toplam {:.2} ms: {}", g.iter().filter(|x| x.0.matches('/').count() == 2).map(|x| x.1).sum::<f64>(), g.iter().take(12).map(|x| format!("{} {:.2}", x.0.trim_start_matches("render/").trim_end_matches("/elapsed_gpu"), x.1)).collect::<Vec<_>>().join(", "));
        if let (Some(c0), Some(c)) = (b.clock, &sim.cur) {
            b.gaps.sort_by(f32::total_cmp);
            let g = |p: f32| b.gaps.get(((b.gaps.len().max(1) - 1) as f32 * p) as usize).copied().unwrap_or(0.0);
            println!("  benzetim: gerçek zamanın %{:.1}'i (hız ×{}), kare aralığı ort {:.1} / %95 {:.1} / %99 {:.1} / en uzun {:.0} ms, çizim saatinin beklediği kare {}; nesil {}, {:.2} nesil/s; makine yükü {}",
                (c.clock - c0) / b.wall.elapsed().as_secs_f64() / ui.speed as f64 * 100.0, ui.speed, b.gaps.iter().sum::<f32>() / b.gaps.len().max(1) as f32, g(0.95), g(0.99), g(1.0), sim.stalls - b.stalls, c.generation, c.gens_per_s,
                std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split(' ').take(1).collect::<String>());
        }
        s.bench = None;
    }
    if let Some(r) = &mut s.rec {
        r.acc += dt * 30.0;
        if r.acc >= 1.0 && r.left > 0 {
            r.acc = (r.acc - 1.0).min(1.0);
            r.left -= 1;
            let p = r.proc_.clone();
            commands.spawn(Screenshot::image(img.clone())).observe(move |c: On<ScreenshotCaptured>| { if let (Some(d), Some(ch)) = (&c.image.data, p.lock().unwrap().as_mut()) { let _ = ch.stdin.as_mut().unwrap().write_all(d); } });
        }
        if r.left > 0 { return; }
        s.tail += 1;
        if s.tail < 30 { return; }
        s.tail = 0;
        if let Some(mut c) = s.rec.take().unwrap().proc_.lock().unwrap().take() { drop(c.stdin.take()); let _ = c.wait(); }
    }
    s.wait -= dt;
    if s.wait > 0.0 { return; }
    let Some(step) = s.steps.front().cloned() else { exit.write(AppExit::Success); return };
    let w: Vec<&str> = step.split_whitespace().collect();
    let f = |i: usize| w.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
    let body = |n: &str| s.bodies.iter().position(|b| b == n).unwrap_or(0);
    // Deri üretilmeden çekim yapılmaz.
    if matches!(w[0], "cek" | "kayit" | "olc") && !skins.ready(ui.body) { return; }
    match w[0] {
        "bekle" => s.wait = f(1),
        "basla" | "sifirdan" => { let b = body(w.get(1).unwrap_or(&"")); acts.write(Act::Body(b)); acts.write(Act::Start(w[0] == "sifirdan")); }
        "beden" => { let b = body(w.get(1).unwrap_or(&"")); acts.write(Act::Body(b)); }
        "kamera" => { (rig.yaw, rig.pitch, rig.dist) = (f(1), f(2), f(3)); }
        "sec" => { acts.write(Act::Pick(f(1) as usize)); }
        "lider" => { acts.write(Act::Leader); }
        "panel" => { acts.write(Act::Panels); }
        "beyin" => { acts.write(Act::Brain); }
        // Köklerin yerini yazar: dürtme ve kulvar denetimi için.
        "yer" => println!("YER {} {:?} nesil {:?} saat {:.2}: {:?}", w.get(1).unwrap_or(&""), sim.mode(), sim.cur.as_ref().map(|c| c.generation), sim.cur.as_ref().map_or(0.0, |c| c.clock), sim.root(ui.focus.unwrap_or(0))),
        "yardim" => { acts.write(Act::Help); }
        "menu" => { acts.write(Act::Menu); }
        "turbo" => { acts.write(Act::Turbo); }
        "sampiyon" => { acts.write(Act::Champion); }
        "engebe" => { acts.write(Act::Rough); }
        "durt" => { acts.write(Act::Poke); }
        "hiz" => { acts.write(Act::Speed(f(1))); }
        "dur" => { acts.write(Act::Pause); }
        "kalite" => *q = match w.get(1) { Some(&"dusuk") => Quality::Low, Some(&"orta") => Quality::Mid, _ => Quality::High },
        "cek" => { commands.spawn(Screenshot::image(img)).observe(save_to_disk(s.dir.join(format!("{}.png", w[1])))); s.wait = 0.4; }
        "kayit" => {
            let out = s.dir.join(format!("{}.mp4", w[1]));
            let ch = Proc::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", s.size.x, s.size.y), "-r", "30", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"]).arg(out).stdin(Stdio::piped()).spawn();
            match ch { Ok(c) => s.rec = Some(Rec { proc_: Arc::new(Mutex::new(Some(c))), left: (f(2) * 30.0) as u32, acc: 0.0 }), Err(e) => error!("ffmpeg yok: {e}") }
        }
        "olc" => s.bench = Some(Bench { name: w[1].into(), t: vec![], left: f(2).max(2.0), last: Instant::now(), cpu: cpu_time(), clock: sim.cur.as_ref().map(|c| c.clock), wall: Instant::now(), stalls: sim.stalls, gaps: vec![] }),
        // Oyuncunun yolundan çıkar; kayıt yazılamazsa birkaç saniye sonra yine de biter.
        "cik" => { acts.write(Act::Quit); s.wait = 5.0; }
        x => error!("bilinmeyen adım: {x}"),
    }
    s.steps.pop_front();
}
