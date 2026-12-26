//! Ekransız evrim ve ölçüm.
//!   evrim-basliksiz evrim [--govde dort] [--nesil 200 | --dakika 25] [--tohum 1] [--surdur] [--is 10] [--sigma s] [--hiz lr] [--aile n]
//!       kaydı çalışma klasöründe kayitlar/3d/<gövde>-t<tohum>-yuru.evrim olarak bırakır; aynı kaydı iki süreç
//!       yazamaz, sürdürülmeyen eski kayıt silinmez, -eski-N adıyla kenara alınır
//!   evrim-basliksiz sinav --govde insansi --kayit yol [--poz yol] [--uzun]
//!       kayıttaki şampiyonu 64 görülmemiş koşulda 15 s yürütür; --uzun: 180 s itmeli ve tek itmeli sınavlar da
//!   evrim-basliksiz olcum [--govde dort]
use evrim_core::{body::{self, Body, CTRL_DT, frame}, brain::Brain, evolve::*, kontrat::Side, rng::{Rng, mix}, save, world::*};
use rayon::prelude::*;
use std::{io::ErrorKind, path::Path, sync::Arc, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let num = |k: &str, d: f64| opt(k).map_or(d, |v| v.parse().unwrap_or_else(|_| panic!("{k} sayı olmalı")));
    let key = opt("--govde").unwrap_or("dort".into());
    let body = match opt("--dosya") {
        Some(p) => Body::load(&key, &std::fs::read_to_string(p).expect("dosya okunamadı"), false).expect("gövde"),
        None if key == "dort" => body::stand_in(false),
        None => body::all(false).into_iter().find(|b| b.key == key).expect("böyle bir gövde yok"),
    };
    let body = Arc::new(body);
    rayon::ThreadPoolBuilder::new().num_threads(num("--is", 10.0) as usize).build_global().unwrap();
    println!("{}: {} kas, {} algı, {} nöron, {} gen, {:.1} kg, fizik {:.2} ms x {}", body.key, body.motors.len(), body.layout.n_in, body.layout.neurons(), body.layout.size(), body.mass, CTRL_DT * 1000.0 / body.substeps as f64, body.substeps);
    match args.first().map(String::as_str) {
        Some("olcum") => measure(&body),
        Some("sinav") => {
            let path = opt("--kayit").expect("--kayit gerekli");
            let p = save::read(Path::new(&path), &save::fingerprint(&body, TASKS[0]), &body).expect("kayıt bozuk ya da başka kurallarla evrilmiş");
            let best = p.best.expect("şampiyon yok");
            println!("{}", report(&body, &best.genome, best.support as f64));
            if let Some(f) = opt("--poz") { film(&body, &best.genome, best.support as f64, &f); }
            if args.iter().any(|a| a == "--uzun") { long(&body, &best.genome); }
        }
        _ => {
            let d = Tuning::default();
            let t = Tuning { sigma: num("--sigma", d.sigma as f64) as f32, lr: num("--hiz", d.lr as f64) as f32, momentum: num("--ivme", d.momentum as f64) as f32, families: num("--aile", d.families as f64) as usize };
            evolve(&body, num("--tohum", 1.0) as u64, num("--nesil", 1e6) as u32, num("--dakika", 1e6), t, num("--destek", 0.0), num("--satir", 15.0), args.iter().any(|a| a == "--surdur"));
        }
    }
}

fn evolve(body: &Arc<Body>, seed: u64, gens: u32, minutes: f64, t: Tuning, support: f64, every: f64, resume: bool) {
    let (task, mut p, mut worlds, t0) = (TASKS[0], Population::new(&body.layout, seed, t, support), vec![], Instant::now());
    let mut told = -1e9;
    let path = save::path(Path::new("kayitlar/3d"), &format!("{}-t{seed}", body.key), task.key());
    let id = save::fingerprint(body, task);
    let stop = |t: String| -> ! { eprintln!("t{seed}: {t}"); std::process::exit(1) };
    // koşu bitene kadar elde tutulur: aynı kaydı sürdüren ikinci süreç, eskimiş bir nesli yeninin üstüne yazabilirdi
    let slot = save::Slot::open(&path).unwrap_or_else(|e| stop(if e.kind() == ErrorKind::WouldBlock { "bu koşu başka bir süreçte açık".into() } else { format!("{} açılamadı: {e}", path.display()) }));
    if slot.unlocked.is_some() { eprintln!("t{seed}: {} dosya kilidi tanımıyor; aynı koşuyu iki süreçte açma, biri ötekinin kaydının üstüne yazar", path.parent().unwrap().display()); }
    let (old, aside) = save::resume(Some(&slot), &path, &id, body, !resume).unwrap_or_else(|e| stop(format!("eski kayıt kenara alınamadı, koşu başlamadı: {e}")));
    if let Some(q) = aside { println!("t{seed}: eski kayıt {}, kenara alındı: {}", if resume { "bozuk ya da başka kurallarla evrilmiş" } else { "sürdürülmüyor" }, q.display()); }
    let mut saved = Ok(());
    if let Some((old, _)) = old {
        p = old;
        if let Some(b) = &mut p.best { b.mark = exam(body, task, &[&b.genome], FINAL, b.support as f64)[0].score as f32; }
        println!("t{seed}: nesil {} kaydından sürüyor", p.generation);
    }
    for g in p.generation..=gens {
        let born = p.newborns(&body.layout);
        let out = evaluate(&mut worlds, body, task, &born, p.cond());
        let (s, n, now) = (p.support, out.len() as f64, t0.elapsed().as_secs_f64());
        p.evolve(body, task, &born, &out);
        let last = g == gens || now > minutes * 60.0;
        if now - told > every * 60.0 / 10.0 || last {
            told = now;
            let st = p.progress.stats.last().unwrap();
            let c = p.best.as_ref().unwrap();
            println!("t{seed} nesil {g:4} destek {s:.2} | en iyi {:5.2} m, ort {:5.2} m, nitelik {:.2}, ayakta {:3}, süre {:4.1} s, puan {:6.2} | şampiyon {:5.2} m (nesil {}, {}) | {:.0} s",
                st.best, st.mean, out.iter().map(|o| o.quality).sum::<f64>() / n, st.alive, out.iter().map(|o| o.time).sum::<f64>() / n, out.iter().map(|o| o.score).sum::<f64>() / n, c.info.value, c.info.generation, if c.info.unsupported { "desteksiz" } else { "destekli" }, now);
            // yazılamayan kayıt koşuyu yıkmaz, sıradaki satırda yeniden denenir
            saved = slot.write(&id, 0, &p);
            if let Err(e) = &saved { eprintln!("t{seed}: kaydedilemiyor: {e}"); }
        }
        if last { break; }
    }
    for (g, n) in &p.progress.notes { println!("  {g}: {n}"); }
    println!("SON ortalama t{seed}: {}", report(body, &p.mean_genome(&body.layout), 0.0));
    println!("SON şampiyon t{seed}: {}", report(body, &p.best.as_ref().unwrap().genome, 0.0));
    if saved.is_err() { stop("son nesil kaydedilemedi".into()); }
}

/// Bir yürüyüşün gözle aranan özellikleri, puanlamadan bağımsız ölçülür.
#[derive(Default)]
struct Gait { time: f64, alive: bool, speed: f64, steps: usize, turns: f64, knee: f64, apart: f64, crossed: f64, pitch: f64, height: f64, fly: f64, arms: f64, shoulder: f64, elbow: f64, drift: f64, cadence: f64 }
fn gait(body: &Arc<Body>, genome: &[i16], c: Cond, seconds: f64) -> Gait {
    let mut w = World::new(body, genome, c);
    let leg: Vec<Option<usize>> = ["diz_sol", "diz_sag"].iter().map(|n| body.motors.iter().position(|m| m.name == *n)).collect();
    let angle = |w: &World, i: usize| w.d.qpos()[body.motors[i].qadr];
    let walkers: Vec<usize> = (0..body.limbs.len()).filter(|k| body.limbs[*k].side != Side::Middle).collect();
    let mut down = vec![true; body.limbs.len()];
    let (mut bend, mut lifted, mut last) = (vec![0f64; body.limbs.len()], vec![0.0; body.limbs.len()], vec![usize::MAX; body.limbs.len()]);
    let mut g = Gait::default();
    let (mut n, mut bends, mut good, mut arm) = (0.0, 0.0, 0.0, [0f64; 3]);
    let x0 = w.d.qpos()[0];
    while w.t < seconds - 1e-9 && w.alive {
        w.step(TASKS[0], None);
        n += 1.0;
        let q = w.d.qpos();
        g.pitch += frame(&q[3..7]).pitch.to_degrees();
        g.height += q[2] / body.height;
        if !w.contacts.iter().any(|c| *c) { g.fly += 1.0; }
        if let Some([al, ar, ll, lr]) = body.arms {
            let (a, l) = (angle(&w, al) - angle(&w, ar), angle(&w, lr) - angle(&w, ll));
            for (s, x) in arm.iter_mut().zip([a * l, a * a, l * l]) { *s += x; }
            g.shoulder += 0.5 * (angle(&w, al) + angle(&w, ar)).to_degrees();
        }
        if let Some(e) = body.motors.iter().position(|m| m.name == "dirsek_sol") { g.elbow += angle(&w, e).to_degrees(); }
        for &k in &walkers {
            let l = &body.limbs[k];
            let on = l.touch.iter().any(|t| w.contacts[*t]);
            if !on { lifted[k] += CTRL_DT; if let Some(j) = leg[(l.side == Side::Right) as usize] { bend[k] = bend[k].max(angle(&w, j)); } }
            if on && !down[k] && lifted[k] > 0.08 {
                let pos = |k: usize| { let l = &body.limbs[k]; let p = w.d.site_xpos(); [0, 1].map(|c| l.touch.iter().map(|t| p[body.touch[*t].1 * 3 + c]).sum::<f64>() / l.touch.len() as f64) };
                let (a, b) = (pos(k), pos(l.twin));
                let gap = (a[1] - b[1]) * if l.side == Side::Left { 1.0 } else { -1.0 };
                g.steps += 1;
                g.apart += gap;
                if gap < 0.02 { g.crossed += 1.0; }
                if last[k] != 0 { good += 1.0; }
                last[k] = 0; last[l.twin] = 1;
                bends += bend[k].to_degrees();
            }
            if on { bend[k] = 0.0; lifted[k] = 0.0; }
            down[k] = on;
        }
    }
    let s = (g.steps as f64).max(1.0);
    let q = w.d.qpos();
    (g.time, g.alive, g.speed, g.drift) = (w.t, w.alive, (q[0] - x0) / w.t.max(0.1), q[1].abs());
    (g.turns, g.knee, g.apart, g.crossed, g.cadence) = (good / s, bends / s, g.apart / s, g.crossed / s, g.steps as f64 / w.t.max(0.1));
    for x in [&mut g.pitch, &mut g.height, &mut g.fly, &mut g.shoulder, &mut g.elbow] { *x /= n; }
    g.arms = if arm[1] * arm[2] > 0.0 { arm[0] / (arm[1] * arm[2]).sqrt() } else { 0.0 };
    g
}
/// Kabul ölçüsü: 15 s ayakta, dik, sırayla basan, dizini büken, bacağını çaprazlamayan, gerçekten ilerleyen.
fn passes(g: &Gait) -> bool { g.alive && g.pitch.abs() < 12.0 && g.height > 0.9 && g.turns > 0.9 && g.knee > 30.0 && g.crossed < 0.1 && g.fly < 0.1 && g.speed > 0.4 }
fn report(body: &Arc<Body>, genome: &[i16], support: f64) -> String {
    let r: Vec<Gait> = (0..64u64).into_par_iter().map(|k| gait(body, genome, Cond { seed: mix(0xACCE_97 ^ k << 20), support }, 15.0)).collect();
    let m = |f: fn(&Gait) -> f64| r.iter().map(f).sum::<f64>() / r.len() as f64;
    format!("destek {support:.2}, 15 s ayakta %{:.0}, düzgün %{:.0}, süre {:.1} s, hız {:.2} m/s, adım/s {:.2}, sıralı {:.2}, salınan diz {:.0}°, ayak arası {:.0} mm, çapraz {:.2}, öne eğim {:.0}°, boy {:.2}, uçuş {:.2}, kol uyumu {:.2}, omuz {:.0}°, dirsek {:.0}°, yana kayma {:.1} m",
        100.0 * m(|g| g.alive as u8 as f64), 100.0 * m(|g| passes(g) as u8 as f64), m(|g| g.time), m(|g| g.speed), m(|g| g.cadence), m(|g| g.turns), m(|g| g.knee), 1000.0 * m(|g| g.apart), m(|g| g.crossed),
        m(|g| g.pitch), m(|g| g.height), m(|g| g.fly), m(|g| g.arms), m(|g| g.shoulder), m(|g| g.elbow), m(|g| g.drift))
}
/// Bir denemenin pozları: satır başına qpos, 60 Hz.
fn film(body: &Arc<Body>, genome: &[i16], support: f64, path: &str) {
    let (mut w, mut s) = (World::new(body, genome, Cond { seed: 0xF1, support }), String::new());
    for _ in 0..600 { w.step(TASKS[0], None); s += &w.d.qpos().iter().map(|x| format!("{x:.5}")).collect::<Vec<_>>().join(" "); s.push('\n'); }
    std::fs::write(path, s).unwrap();
}
/// A: 180 s, 5 s'de bir 0,3 m/s'ye kadar rastgele yönde itme. B: 3-4. saniyede tek 0,6 m/s itme, sonraki 5 s.
fn long(body: &Arc<Body>, genome: &[i16]) {
    let a: Vec<(f64, f64)> = (0..32u64).into_par_iter().map(|k| {
        let mut r = Rng::of(0xA180, k, 0);
        let mut w = World::new(body, genome, Cond { seed: mix(0xA181 ^ k), support: 0.0 });
        w.pushes.clear();
        let v = w.d.qvel_mut();
        (v[0], v[1]) = (r.range(-0.3, 0.3), r.range(-0.3, 0.3));
        for n in 0..180 * 60 {
            if n % 300 == 299 { let (t, m) = (r.range(0.0, std::f64::consts::TAU), r.range(0.0, 0.3)); w.poke([m * t.cos(), m * t.sin(), 0.0]); }
            w.step(TASKS[0], None);
            if !w.alive { break; }
        }
        (w.t, w.d.qpos()[0] / w.t)
    }).collect();
    let up = a.iter().filter(|x| x.0 > 179.9).count();
    println!("A (180 s, itmeli): {up}/32 ayakta (%{:.0}), ortalama süre {:.0} s, ortalama hız {:.2} m/s", up as f64 / 0.32, a.iter().map(|x| x.0).sum::<f64>() / 32.0, a.iter().map(|x| x.1).sum::<f64>() / 32.0);
    let b: Vec<bool> = (0..64u64).into_par_iter().map(|k| {
        let mut r = Rng::of(0xB06, k, 0);
        let mut w = World::new(body, genome, Cond { seed: mix(0xB061 ^ k), support: 0.0 });
        w.pushes.clear();
        let (at, t) = ((r.range(3.0, 4.0) * 60.0) as usize, r.range(0.0, std::f64::consts::TAU));
        for n in 0..at + 300 { if n == at { w.poke([0.6 * t.cos(), 0.6 * t.sin(), 0.0]); } w.step(TASKS[0], None); }
        w.alive
    }).collect();
    println!("B (tek 0,6 m/s itme): {}/64 beş saniye sonra ayakta", b.iter().filter(|x| **x).count());
}

fn measure(body: &Arc<Body>) {
    let (task, l) = (TASKS[0], &body.layout);
    let p = Population::new(l, 1, Tuning::default(), 1.0);
    let born = p.newborns(l);
    // beyin: tek iş parçacığı
    let mut brains: Vec<Brain> = born.iter().map(|b| Brain::new(l, &b.genome)).collect();
    let mut r = Rng::new(3);
    let x: Vec<f64> = (0..l.n_in).map(|_| r.f() * 0.4).collect();
    let t0 = Instant::now();
    for _ in 0..300 { for b in &mut brains { b.control(&x, None); } }
    println!("beyin: {:.2} µs / kontrol adımı (tek iş parçacığı)", t0.elapsed().as_secs_f64() * 1e6 / 300.0 / POP as f64);
    // sağlamlık: rastgele beyinlerle, düşerken de, fizik patlıyor mu; en hızlı serbestlik derecesi hangisi
    let mut bad = std::collections::BTreeMap::<String, usize>::new();
    for (b, support) in born.iter().flat_map(|b| [(b, 0.0), (b, 1.0)]) {
        let mut w = World::new(body, &b.genome, Cond { seed: 1, support });
        for _ in 0..120 {
            w.step(task, None);
            let (i, v) = w.d.qvel().iter().enumerate().fold((0, 0f64), |a, (i, v)| if v.abs() > a.1 { (i, v.abs()) } else { a });
            if w.d.diverged() || v > 100.0 {
                let j = body.model.jnt_dadr().iter().rposition(|d| *d as usize <= i).unwrap();
                *bad.entry(body.model.name(evrim_core::mj::OBJ_JOINT, j).to_string()).or_default() += 1;
                break;
            }
        }
    }
    println!("patlayan fizik: {}/{} deneme, ilk hızlanan eklem: {bad:?}", bad.values().sum::<usize>(), 2 * POP);
    for threads in [1, 6, 10, 14] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut w = vec![];
            prepare(&mut w, body, &born, Cond { seed: 1, support: 1.0 });
            // herkes ayakta kabul edilir: en ağır durum
            let frames = 300;
            let t0 = Instant::now();
            for _ in 0..frames {
                use rayon::prelude::*;
                w.par_iter_mut().with_min_len(4).for_each(|w| w.step(task, None));
            }
            let s = t0.elapsed().as_secs_f64();
            let alive = w.iter().filter(|w| w.alive).count();
            println!("izleme {threads:2} iş: {:.2} ms / kare ({POP} yaratık), gerçek zamanın {:.0} katı, {:.0} bin fizik adımı/s (sonda ayakta {alive})", s * 1000.0 / frames as f64, frames as f64 * CTRL_DT / s, (frames * POP * body.substeps) as f64 / s / 1000.0);
            let t0 = Instant::now();
            let out = evaluate(&mut w, body, task, &born, Cond { seed: 1, support: 1.0 });
            println!("  nesil: {:.0} ms, ortalama ömür {:.1} s", t0.elapsed().as_secs_f64() * 1000.0, out.iter().map(|o| o.time).sum::<f64>() / POP as f64);
        });
    }
}
