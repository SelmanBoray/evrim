//! Ekransız evrim ve ölçüm.
//!   evrim-basliksiz evrim [--govde dort] [--nesil 200] [--tohum 1] [--is 10] [--sigma s] [--hiz lr] [--aile n]
//!   evrim-basliksiz olcum [--govde dort]
use evrim_core::{body::{self, Body, CTRL_DT}, brain::Brain, evolve::*, rng::Rng, world::*};
use std::{sync::Arc, time::Instant};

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
        _ => {
            let d = Tuning::default();
            let t = Tuning { sigma: num("--sigma", d.sigma as f64) as f32, lr: num("--hiz", d.lr as f64) as f32, momentum: num("--ivme", d.momentum as f64) as f32, families: num("--aile", d.families as f64) as usize };
            evolve(&body, num("--tohum", 1.0) as u64, num("--nesil", 200.0) as u32, t, num("--destek", 1.0));
        }
    }
}

fn evolve(body: &Arc<Body>, seed: u64, gens: u32, t: Tuning, support: f64) {
    let (task, mut p, mut worlds, t0) = (TASKS[0], Population::new(&body.layout, seed, t, support), vec![], Instant::now());
    for g in 1..=gens {
        let born = p.newborns(&body.layout);
        let out = evaluate(&mut worlds, body, task, &born, p.cond());
        let (s, n) = (p.support, out.len() as f64);
        p.evolve(body, task, &born, &out);
        if g % (gens / 12).max(1) == 0 || g == 1 {
            let st = p.progress.stats.last().unwrap();
            let c = p.best.as_ref().unwrap();
            println!("t{seed} nesil {g:4} destek {s:.2} | en iyi {:5.2} m, ort {:5.2} m, ayakta {:3}, süre {:4.1} s, puan {:6.2} | şampiyon {:5.2} m (nesil {}, {}) | {:.0} s",
                st.best, st.mean, st.alive, out.iter().map(|o| o.time).sum::<f64>() / n, out.iter().map(|o| o.score).sum::<f64>() / n, c.info.value, c.info.generation, if c.info.unsupported { "desteksiz" } else { "destekli" }, t0.elapsed().as_secs_f64());
        }
    }
    let c = p.best.as_ref().unwrap();
    let e = exam(body, task, &[&c.genome], 64, 0.0)[0];
    println!("SONUÇ t{seed}: şampiyon nesil {}, 64 yeni koşulda desteksiz ortalama {:.2} m, %{:.0} ayakta; {:.2} nesil/s", c.info.generation, e.0, e.1 * 100.0, gens as f64 / t0.elapsed().as_secs_f64());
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
