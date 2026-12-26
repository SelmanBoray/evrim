//! Belirlenimlilik, kayıt ve ekran arayüzü.
use evrim_core::{body, engine::Simulation, evolve::*, kontrat::*, save, world::*};
use std::{path::PathBuf, sync::Arc, time::{Duration, Instant}};

fn stand(rough: bool) -> Vec<body::Body> { vec![body::stand_in(rough)] }
fn temp(name: &str) -> PathBuf { let p = std::env::temp_dir().join(format!("evrim-sinama-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); p }
fn bits(w: &World) -> Vec<u64> { w.d.qpos().iter().chain(w.d.qvel()).map(|x| x.to_bits()).chain(w.brain.v.iter().map(|v| *v as u64)).collect() }

#[test]
fn same_bits_alone_in_a_crowd_and_on_any_thread_count() {
    let (body, task) = (Arc::new(body::stand_in(false)), TASKS[0]);
    let p = Population::new(&body.layout, 4, Tuning::default(), 0.5);
    let born = p.newborns(&body.layout);
    let mut all = vec![];
    for threads in [1, 3, 8] {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
            let mut w = vec![];
            evaluate(&mut w, &body, task, &born, Cond { seed: 99, support: 0.0 });       // kirli bellek
            let o = evaluate(&mut w, &body, task, &born, p.cond());
            all.push((w.iter().map(bits).collect::<Vec<_>>(), o.iter().map(|o| o.score.to_bits()).collect::<Vec<_>>()));
        });
    }
    assert!(all[0] == all[1] && all[0] == all[2]);
    for i in [0, 17, 90] {
        let mut w = World::new(&body, &born[i].genome, p.cond());
        w.run(task);
        assert_eq!(bits(&w), all[0].0[i]);
    }
}

#[test]
fn evolution_repeats_and_continues_from_a_save() {
    let (body, task, dir) = (Arc::new(body::stand_in(false)), TASKS[0], temp("kayit"));
    let id = save::fingerprint(&body, task);
    assert_eq!(id, save::fingerprint(&body, task));
    let go = |p: &mut Population, n| { let mut w = vec![]; for _ in 0..n { let b = p.newborns(&body.layout); let o = evaluate(&mut w, &body, task, &b, p.cond()); p.evolve(&body, task, &b, &o); } };
    let (mut a, file) = (Population::new(&body.layout, 8, Tuning::default(), 1.0), save::path(&dir, "dort", "yuru"));
    go(&mut a, 2);
    save::write(&file, &id, &a).unwrap();
    let mut b = save::read(&file, &id, &body).expect("kayıt açılmalı");
    go(&mut a, 2);
    go(&mut b, 2);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    // başka kural ya da bozuk bayt: okunmaz
    assert!(save::read(&file, &[0; 32], &body).is_none());
    let mut bytes = std::fs::read(&file).unwrap();
    let k = bytes.len() / 2;
    bytes[k] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    assert!(save::read(&file, &id, &body).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn equal_scores_do_not_move_the_family() {
    let (body, task) = (Arc::new(body::stand_in(false)), TASKS[0]);
    for families in [1, 16] {
        let mut p = Population::new(&body.layout, 3, Tuning { families, ..Tuning::default() }, 0.0);
        p.generation = 41;                                       // sınavsız bir nesil
        let (born, before) = (p.newborns(&body.layout), p.families.clone());
        let out: Vec<Outcome> = (0..POP).map(|i| Outcome { value: i as f64, score: 1.0, ..Outcome::default() }).collect();
        p.evolve(&body, task, &born, &out);
        assert!(p.families.iter().zip(&before).all(|(a, b)| a.mean == b.mean));
        assert_eq!(p.progress.stats[0].best, (POP - 1) as f32);     // en uzağa giden, en puanlı değil
    }
}

#[test]
fn mirrored_creature_walks_the_mirrored_way() {
    // aynalı beyin + aynalı gövde: yan sapması olmayan koşulda halka fazı dışında simetrik algı tablosu
    let b = body::stand_in(false);
    let l = &b.layout;
    for (i, t) in l.twin.iter().enumerate() { assert_eq!(l.twin[*t], i); }
    let mut q = b.rest.clone();
    q[3..7].copy_from_slice(&[0.98, 0.1, 0.05, 0.02]);
    let read = |q: &[f64], v: [f64; 6]| { let mut d = evrim_core::mj::Data::new(&b.model); d.qpos_mut().copy_from_slice(q); d.qvel_mut()[..6].copy_from_slice(&v); let mut x = vec![]; b.sense(&d, &mut x); x };
    let x = read(&q, [0.3, 0.2, 0.1, 0.5, 0.4, 0.3]);
    q[4] = -q[4]; q[6] = -q[6];
    let y = read(&q, [0.3, -0.2, 0.1, -0.5, 0.4, -0.3]);
    for i in 0..l.n_in { assert!((x[i] - y[l.twin[i]]).abs() < 1e-9, "algı {i}"); }
}

fn wait(e: &mut Simulation, mut f: impl FnMut(&Snapshot) -> bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(40) { if let Some(s) = e.poll() && f(&s) { return; } std::thread::sleep(Duration::from_millis(5)); }
    panic!("beklenen kare gelmedi");
}
#[test]
fn engine_serves_frames_without_losing_ticks() {
    let dir = temp("motor");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dort-yuru.evrim"), b"bozuk").unwrap();
    let mut e = Simulation::at(dir.clone(), stand);
    assert!(e.saved(0, 0).is_none());
    e.send(Command::Start { body: 0, skill: 0, fresh: false });
    let (mut next, mut frames) = (None, 0);
    wait(&mut e, |s| {
        if s.mode != Mode::Watch { return false; }
        assert_eq!((s.creatures.len(), s.poses.len()), (POP, POP * e_parts()));
        let f = s.focus.as_ref().unwrap();
        if let Some(n) = next { assert_eq!(n, f.first_tick, "tik kayboldu"); }
        next = Some(f.first_tick + f.ticks.len() as u64);
        frames += 1;
        std::thread::sleep(Duration::from_millis(40));          // yavaş ekran
        frames == 20
    });
    assert!(dir.join("dort-yuru-eski-1.evrim").exists());
    e.send(Command::Turbo(true));
    wait(&mut e, |s| s.generation >= 3);
    e.send(Command::PlayChampion(true));
    e.send(Command::Rough(true));
    wait(&mut e, |s| s.mode == Mode::Champion && s.time > 0.3 && s.creatures.len() == 1);
    assert!(!e.ground().blocks.is_empty());
    e.send(Command::Poke { creature: 0, dv: [0.0, 1.0, 0.0] });
    e.send(Command::Stop);
    wait(&mut e, |s| s.mode == Mode::Idle);
    assert!(e.saved(0, 0).is_some_and(|p| p.stats.len() >= 2));
    drop(e);
    assert!(Simulation::at(dir.clone(), stand).saved(0, 0).is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
fn e_parts() -> usize { body::stand_in(false).info.parts.len() }
#[test]
fn every_body_file_loads_and_runs() {
    for rough in [false, true] { for b in body::all(rough) {
        let l = &b.layout;
        assert!(l.twin.iter().enumerate().all(|(i, t)| l.twin[*t] == i), "{} ayna tablosu", b.key);
        assert_eq!(l.genes.iter().filter(|g| g.pre.is_none()).count(), l.blocks.len());
        let (key, b) = (b.key.clone(), Arc::new(b));
        let p = Population::new(&b.layout, 2, Tuning::default(), 1.0);
        let mut w = World::new(&b, &p.newborns(&b.layout)[0].genome, p.cond());
        for k in 0..30 {
            w.step(TASKS[0], None);
            let worst = w.d.qvel().iter().fold(0f64, |a, v| a.max(v.abs()));
            assert!(!w.d.diverged() && worst < 100.0, "{key}: engebe {rough}, adım {k}, en büyük hız {worst}, {:?}", &w.d.qpos()[..3]);
        }
        assert_eq!(w.brain.cores(), 1, "{key}");
    } }
}
/// Ekranın güvendiği tanımlar: dünya ekseninde dinlenme pozu, her kasın kendi motor nöronu öbeği, renk 0..1.
#[test]
fn screen_contract_holds() {
    for b in body::all(false) {
        let mut d = evrim_core::mj::Data::new(&b.model);
        d.qpos_mut()[7..].fill(0.0);
        d.forward();
        for (i, p) in b.info.parts.iter().enumerate() { for k in 0..3 {
            assert!((d.xpos()[(i + 1) * 3 + k] as f32 - p.rest.pos[k] - (d.xpos()[3 + k] as f32 - b.info.parts[0].rest.pos[k])).abs() < 1e-3 || d.qpos()[3] < 0.9999, "{} {}", b.key, p.name);
        } }
        let motor = b.info.groups.last().unwrap();
        let mut n: Vec<usize> = b.info.joints.iter().flat_map(|j| [Some(j.neurons.0), j.neurons.1]).flatten().flat_map(|n| n..n + b.info.pool).map(|n| n + b.info.inputs).collect();
        n.sort();
        assert_eq!(n, (motor.start..motor.start + motor.len).collect::<Vec<_>>(), "{}", b.key);
        assert_eq!(b.info.joints.len(), b.motors.len());
        assert!(b.info.parts.iter().map(|p| p.shapes.len()).sum::<usize>() > b.info.parts.len());
    }
    assert!((0..200).all(|i| (0.0..1.0).contains(&Population::hue(i))));
}
/// Bir beynin tikleri, sonraki neslin yaratığına yazılmaz; tik numarası ve saat nesiller boyunca artar.
#[test]
fn ticks_stay_with_their_brain() {
    let dir = temp("nesil");
    let mut e = Simulation::at(dir.clone(), stand);
    e.send(Command::Start { body: 0, skill: 0, fresh: true });
    e.send(Command::Speed(32.0));
    let (mut end, mut clock, mut gen_) = (0, 0.0, 1);
    wait(&mut e, |s| {
        if s.mode != Mode::Watch { return false; }
        let f = s.focus.as_ref().unwrap();
        assert!(f.first_tick >= end && s.clock >= clock);
        // yeni nesilde en çok kendi süresi kadar tik vardır
        assert!(f.ticks.len() as f32 <= s.time * 1000.0 / 1.9 + 9.0, "{} tik, {} s", f.ticks.len(), s.time);
        (end, clock, gen_) = (f.first_tick + f.ticks.len() as u64, s.clock, s.generation);
        gen_ >= 3
    });
    // şampiyon izlenirken turbo gerçekten turboya geçer
    e.send(Command::PlayChampion(true));
    wait(&mut e, |s| s.mode == Mode::Champion);
    e.send(Command::Turbo(true));
    wait(&mut e, |s| s.mode == Mode::Turbo && s.generation > gen_);
    drop(e);
    // turboda kapanış koşuyu kaybetmez
    assert!(Simulation::at(dir.clone(), stand).saved(0, 0).unwrap().stats.len() as u32 >= gen_);
    std::fs::remove_dir_all(dir).unwrap();
}
