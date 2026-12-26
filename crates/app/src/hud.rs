//! Arayüz: emaye tabela. Petrol mavisi levha, kırık beyaz çizgi ve yazı, sarı ile kiremit vurgu.
//! Görünüm değişince ağaç baştan kurulur; akan sayılar yalnız değişen metni günceller.
use crate::{brain::*, camera::Rig, herd::Skins, sim::*, state::*};
use bevy::{picking::{events::PointerClick, hover::Hovered, pointer::PointerButton}, prelude::*, render::storage::ShaderBuffer, text::{FontSize, FontSource, LineBreak, TextLayout}, ui::UiScale, ui_widgets::Button, window::{MonitorSelection, PrimaryWindow, WindowCloseRequested, WindowMode}};
use evrim_kontrat::{Command, *};

pub const PLATE: Color = Color::srgba(0.022, 0.165, 0.215, 0.965);
const PLATE_HI: Color = Color::srgba(0.06, 0.28, 0.345, 0.98);
const CREAM: Color = Color::srgb(0.955, 0.925, 0.850);
const DIM: Color = Color::srgb(0.62, 0.71, 0.70);
const LINE: Color = Color::srgba(0.955, 0.925, 0.850, 0.42);
const YELLOW: Color = Color::srgb(0.965, 0.745, 0.245);
const BEST: Color = Color::srgb(0.95, 0.70, 0.25);
const BRICK: Color = Color::srgb(0.80, 0.27, 0.15);

#[derive(Resource)]
pub struct Fonts { body: Handle<Font>, medium: Handle<Font>, semi: Handle<Font>, cond: Handle<Font>, bold: Handle<Font> }
#[derive(Component)] struct Root;
#[derive(Component, Clone)] struct Btn(Act);
#[derive(Component, Clone, Copy, PartialEq)]
enum Field { Gen, Clock, Alive, Mode, Record, RecordBy, Name(usize), Val(usize), Spikes, Synops, Energy, Rate, Who, Top, Note(usize), Turbo, TurboSub, Tag, SpeedT, Toast, Support }
/// Sıradaki kaçıncı yaratık: tıklanınca o an o sırada olan seçilir.
#[derive(Component)] struct Rank(usize);
#[derive(Component)] struct ClockBar;
#[derive(Component)] struct Dot(usize);
#[derive(Component)] struct TagNode;
#[derive(Component)] struct ToastNode;
#[derive(Component)] struct MuscleNode;
#[derive(Resource, Default)] struct Muscle(Handle<ShaderBuffer>);
#[derive(Resource, Default, PartialEq, Clone)]
struct View { menu: bool, help: bool, panels: bool, brain: bool, turbo: bool, champ: bool, support: bool, ask: bool, body: usize, skill: usize, rev: u32, runs: u64, quality: Option<Quality>, ready: bool, closing: bool, refused: bool, trouble: Option<std::sync::Arc<str>> }

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(BrainPlugin).init_resource::<View>().add_observer(click).add_systems(PreStartup, load).add_systems(Update, (scale, news, build, buttons, fields, tag, muscles).chain().in_set(Step::Hud));
    }
}
fn load(mut c: Commands, mut fonts: ResMut<Assets<Font>>, mut buffers: ResMut<Assets<ShaderBuffer>>) {
    let mut f = |b: &'static [u8]| fonts.add(Font::from_bytes(b.to_vec()));
    c.insert_resource(Fonts {
        body: f(include_bytes!("../assets/BarlowSemiCondensed-Regular.ttf")), medium: f(include_bytes!("../assets/BarlowSemiCondensed-Medium.ttf")), semi: f(include_bytes!("../assets/BarlowSemiCondensed-SemiBold.ttf")),
        cond: f(include_bytes!("../assets/BarlowCondensed-SemiBold.ttf")), bold: f(include_bytes!("../assets/BarlowCondensed-Bold.ttf")),
    });
    c.insert_resource(Muscle(buffers.add(ShaderBuffer::from(vec![[0f32; 4]; MUSCLES]))));
}

// ---- Eylemler ----
pub fn keys(k: Res<ButtonInput<KeyCode>>, ui: Res<Ui>, mut a: MessageWriter<Act>, sim: Res<Sim>) {
    use KeyCode::*;
    if ui.closing { return; }
    let digit = [Digit1, Digit2, Digit3, Digit4, Digit5].iter().position(|d| k.just_pressed(*d));
    if k.just_pressed(KeyH) || k.just_pressed(F1) { a.write(Act::Help); }
    if k.just_pressed(F11) { a.write(Act::Fullscreen); }
    if k.just_pressed(KeyQ) { a.write(Act::Quality); }
    if ui.menu {
        if let Some(d) = digit && d < sim.bodies.len() { a.write(Act::Body(d)); }
        if k.just_pressed(ArrowDown) { a.write(Act::Body((ui.body + 1) % sim.bodies.len())); }
        if k.just_pressed(ArrowUp) { a.write(Act::Body((ui.body + sim.bodies.len() - 1) % sim.bodies.len())); }
        if k.just_pressed(Enter) { a.write(Act::Start(false)); }
        if k.just_pressed(Escape) { a.write(if ui.help { Act::Help } else { Act::Quit }); }
        return;
    }
    if let Some(d) = digit { a.write(Act::Speed([0.1, 0.25, 0.5, 1.0, 2.0][d])); }
    for (key, act) in [(Space, Act::Pause), (Tab, Act::Turbo), (KeyR, Act::Champion), (KeyT, Act::Rough), (KeyL, Act::Leader), (KeyP, Act::Panels), (KeyB, Act::Brain), (KeyD, Act::Poke)] { if k.just_pressed(key) { a.write(act); } }
    if k.just_pressed(Escape) { a.write(if ui.help { Act::Help } else { Act::Menu }); }
}

#[allow(clippy::too_many_arguments)]
pub fn act(mut acts: MessageReader<Act>, sim: Res<Sim>, mut ui: ResMut<Ui>, mut quality: ResMut<Quality>, rig: Res<Rig>, mut win: Query<&mut Window, With<PrimaryWindow>>) {
    for a in acts.read() {
        match a.clone() {
            Act::Body(b) => { ui.body = b; ui.skill = 0; ui.ask_fresh = false; }
            Act::Skill(s) => { ui.skill = s; ui.ask_fresh = false; }
            Act::AskFresh(on) => ui.ask_fresh = on,
            Act::Start(fresh) => {
                // Motorun hızı, zemini ve turbosu önceki koşudan kalmasın.
                for c in [Command::Turbo(false), Command::Rough(false), Command::Speed(1.0)] { sim.send(c); }
                sim.send(Command::Start { body: ui.body, skill: ui.skill, fresh });
                *ui = Ui { menu: false, body: ui.body, skill: ui.skill, panels: ui.panels, brain: ui.brain, from: sim.cur.as_ref().map_or(0, |c| c.run), ..default() };
            }
            Act::Menu => { sim.send(Command::Stop); ui.menu = true; ui.help = false; ui.picked = None; ui.focus = None; }
            Act::Help => ui.help ^= true,
            Act::Panels => ui.panels ^= true,
            Act::Brain => { ui.brain = !(ui.brain && ui.panels); ui.panels = true; }
            Act::Pause => { ui.paused ^= true; sim.send(Command::Pause(ui.paused)); }
            Act::Turbo => { let on = sim.mode() != Mode::Turbo; ui.picked = None; go(&sim, &mut ui); sim.send(Command::Turbo(on)); }
            Act::Champion => {
                let on = sim.mode() != Mode::Champion;
                if on && sim.progress.champion.is_none() { ui.say("Henüz şampiyon yok: ilk nesil bitince seçilir", 4.0); continue; }
                ui.picked = None; go(&sim, &mut ui); sim.send(Command::PlayChampion(on));
            }
            Act::Rough if sim.mode() != Mode::Champion => ui.say("Engebeli zemin şampiyon tekrarında denenir: önce R", 4.0),
            Act::Rough => { ui.rough ^= true; sim.send(Command::Rough(ui.rough)); }
            // çizim saati ile motor hep aynı, sonlu ve artı hızı alır
            Act::Speed(s) => if let Some(s) = speed(s) { ui.speed = s; sim.send(Command::Speed(s)); },
            Act::Leader => ui.picked = None,
            Act::Pick(i) => ui.picked = Some(i),
            Act::Poke => if sim.mode() == Mode::Champion {
                // Yön: bakılan taraftan yana ve hafif yukarı.
                let s = if rig.yaw.sin() > 0.0 { 1.0 } else { -1.0 };
                sim.send(Command::Poke { creature: ui.focus.unwrap_or(0), dv: [0.0, 1.2 * s, 0.25] });
                ui.say("Dürtüldü: yana 1,2 m/s", 1.4);
            } else { ui.say("Dürtmek için önce şampiyonu izle: R", 4.0); },
            Act::Quality => *quality = quality.next(),
            Act::Fullscreen => for mut w in &mut win { w.mode = if w.mode == WindowMode::Windowed { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed }; },
            Act::Quit => if !ui.closing { ui.closing = true; sim.quit(); },
        }
    }
}

fn speed(s: f32) -> Option<f32> { (s.is_finite() && s > 0.0).then(|| s.clamp(0.05, 32.0)) }
/// Kapanış ve hiç başlamayan koşu. Pencere, koşu diske yazılana kadar çizilmeyi sürdürür. Yazılamazsa kapanmaz,
/// nedeni ekranda durur; ikinci istek bir kez daha dener ve sonuç ne olursa olsun kapatır.
pub fn leave(mut asked: MessageReader<WindowCloseRequested>, sim: Res<Sim>, mut ui: ResMut<Ui>, mut exit: MessageWriter<AppExit>) {
    if asked.read().count() > 0 && !ui.closing { ui.closing = true; sim.quit(); }
    if ui.closing { match sim.closed() {
        None => {}
        Some(false) if !ui.refused => { ui.closing = false; ui.refused = true; }
        Some(_) => { exit.write(AppExit::Success); }
    } }
    if ui.refused && !ui.closing && sim.trouble.is_none() { ui.refused = false; }
    if !ui.menu && sim.trouble.is_some() && sim.cur.as_ref().is_some_and(|c| c.mode == Mode::Idle && c.run > ui.from) { (ui.menu, ui.help, ui.picked, ui.focus) = (true, false, None, None); }
}
/// Duraklatılmışken kip değişirse sürer.
fn go(sim: &Sim, ui: &mut Ui) { if ui.paused { ui.paused = false; sim.send(Command::Pause(false)); } }
/// Nesil sonu ve dönüm noktaları kısa bir iletiyle duyurulur; kenara alınan kayıt da buradan söylenir.
fn news(sim: Res<Sim>, mut ui: ResMut<Ui>, time: Res<Time>, mut seen: Local<(u64, usize, u32)>, mut q: Query<&mut Visibility, With<ToastNode>>) {
    if let Some(c) = sim.cur.as_ref().filter(|c| !ui.menu && c.mode != Mode::Idle) {
        let (notes, last) = (&sim.progress.notes, sim.progress.stats.last());
        if c.run != seen.0 {
            *seen = (c.run, notes.len(), c.generation);
            if let Some(n) = notes.last().filter(|n| n.0 == 1 && c.generation == 1) { let t = n.1.clone(); ui.say(t, 12.0); }
        } else if notes.len() > seen.1 { seen.1 = notes.len(); let n = notes.last().unwrap(); ui.say(format!("{}. nesil: {}", n.0, n.1), 7.0); }
        else if c.generation != seen.2 && c.mode == Mode::Watch {
            if let Some(l) = last.filter(|l| l.generation + 1 == c.generation) { ui.say(format!("{}. nesil bitti · en iyi {} {}", l.generation, num(l.best, 1), unit(&sim)), 3.0); }
            seen.2 = c.generation;
        }
    }
    let ui = ui.bypass_change_detection();
    if let Some(t) = &mut ui.toast { t.1 -= time.delta_secs(); if t.1 <= 0.0 { ui.toast = None; } }
    let want = if ui.toast.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut q { if *v != want { *v = want; } }
}

// ---- Yapı taşları ----
type Kids<'a> = ChildSpawnerCommands<'a>;
fn font(h: &Handle<Font>, s: f32) -> TextFont { TextFont { font: FontSource::from(h.clone()), font_size: FontSize::Px(s), ..default() } }
fn text(p: &mut Kids, h: &Handle<Font>, s: f32, c: Color, t: impl Into<String>) { p.spawn((Text::new(t), font(h, s), TextColor(c), TextLayout { linebreak: LineBreak::NoWrap, ..default() })); }
fn para(p: &mut Kids, h: &Handle<Font>, s: f32, c: Color, t: impl Into<String>, w: f32) { p.spawn((Text::new(t), font(h, s), TextColor(c), Node { max_width: px(w), ..default() })); }
fn live(p: &mut Kids, h: &Handle<Font>, s: f32, c: Color, f: Field) { p.spawn((Text::new(""), font(h, s), TextColor(c), TextLayout { linebreak: LineBreak::NoWrap, ..default() }, f)); }
fn row(gap: f32) -> Node { Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: px(gap), ..default() } }
fn col(gap: f32) -> Node { Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() } }
fn between() -> Node { Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(12), ..default() } }
/// Emaye levha: dış yüzey, içeride ince beyaz çerçeve.
fn plate(p: &mut Kids, mut at: Node, inner: f32, f: impl FnOnce(&mut Kids)) {
    at.padding = UiRect::all(px(5));
    at.border_radius = BorderRadius::all(px(9));
    if at.position_type == PositionType::Relative { at.flex_shrink = 0.0; }
    p.spawn((at, BackgroundColor(PLATE), BoxShadow::new(Color::srgba(0.0, 0.03, 0.05, 0.38), px(0), px(5), px(0), px(14)), Hovered::default())).with_children(|p| {
        p.spawn((Node { width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, padding: UiRect::axes(px(inner), px(inner * 0.75)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(5)), ..default() }, BorderColor::all(LINE))).with_children(f);
    });
}
fn abs(l: Val, t: Val, r: Val, b: Val) -> Node { Node { position_type: PositionType::Absolute, left: l, top: t, right: r, bottom: b, ..default() } }
fn button(p: &mut Kids, fo: &Fonts, label: &str, act: Act, main: bool) {
    p.spawn((Button, Hovered::default(), Btn(act), Node { padding: UiRect::axes(px(20), px(9)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(5)), ..default() }, BackgroundColor(if main { YELLOW } else { PLATE_HI }), BorderColor::all(if main { YELLOW } else { LINE })))
        .with_children(|p| text(p, &fo.cond, 23.0, if main { Color::srgb(0.05, 0.13, 0.16) } else { CREAM }, label));
}
pub fn num(v: f32, d: usize) -> String { format!("{v:.d$}").replace('.', ",") }
fn big(v: u64) -> String { match v { 0..10_000 => v.to_string(), 10_000..1_000_000 => format!("{} bin", num(v as f32 / 1e3, 1)), _ => format!("{} mn", num(v as f32 / 1e6, 1)) } }
/// Aile adı: numaradan türeyen sabit takma ad.
fn family(f: u32) -> &'static str { ["Karayel", "Poyraz", "Bozdoğan", "Tulpar", "Akyürek", "Yıldırım", "Çevik", "Uçar", "Seyyah", "Yörük", "Alageyik", "Lodos", "Kıvılcım", "Göktürk", "Işık", "Şimşek"][f as usize % 16] }
fn upper(s: &str) -> String { s.chars().map(|c| match c { 'i' => "İ".to_string(), 'ı' => "I".into(), c => c.to_uppercase().collect() }).collect() }
fn unit(sim: &Sim) -> String { sim.cur.as_ref().and_then(|c| sim.bodies[c.body].skills.get(c.skill)).map_or("m".into(), |s| s.unit.clone()) }

fn scale(mut s: ResMut<UiScale>, cam: Query<&Camera>) {
    let Some(v) = cam.iter().next().and_then(|c| c.logical_viewport_size()) else { return };
    let k = (v.y / 1080.0).min(v.x / 1720.0).max(0.5);
    if (s.0 - k).abs() > 0.004 { s.0 = k; }
}

// ---- Kurulum ----
#[allow(clippy::too_many_arguments)]
fn build(mut commands: Commands, ui: Res<Ui>, sim: Res<Sim>, br: Res<Brain>, fo: Res<Fonts>, mut view: ResMut<View>, roots: Query<Entity, With<Root>>, q: Res<Quality>, skins: Res<Skins>, muscle: Res<Muscle>,
    mut sm: ResMut<Assets<StripMat>>, mut cm: ResMut<Assets<ChipMat>>, mut gm: ResMut<Assets<ChartMat>>) {
    let mode = sim.mode();
    let v = View { menu: ui.menu, help: ui.help, panels: ui.panels, brain: ui.brain, turbo: mode == Mode::Turbo, champ: mode == Mode::Champion, support: sim.cur.as_ref().is_some_and(|c| c.support > 0.001), ask: ui.ask_fresh, body: ui.body, skill: ui.skill, rev: br.layout_rev, runs: sim.cur.as_ref().map_or(0, |c| c.run), quality: Some(*q), ready: skins.ready(ui.body), closing: ui.closing, refused: ui.refused, trouble: sim.trouble.clone() };
    if *view == v { return; }
    *view = v.clone();
    for e in &roots { commands.entity(e).despawn(); }
    let fo = &*fo;
    commands.spawn((Root, Node { width: percent(100), height: percent(100), ..default() })).with_children(|p| {
        if ui.help && ui.menu { } else if ui.menu { menu(p, fo, &sim, &ui, v.ready, *q); }
        else if v.turbo { turbo(p, fo, gm.add(ChartMat { data: br.chart.clone() })); hints(p, fo, &v); }
        else {
            if ui.panels {
                let mut n = col(12.0);
                n.position_type = PositionType::Absolute; n.left = px(24); n.top = px(22); n.width = px(330);
                p.spawn(n).with_children(|p| {
                    status(p, fo, &v, gm.add(ChartMat { data: br.chart.clone() }));
                    if !ui.brain { mini(p, fo, sm.add(StripMat { data: br.mini.clone() })); } else if !v.champ { leaders(p, fo); }
                });
                if ui.brain { board(p, fo, &sim, &br, sm.add(StripMat { data: br.strip.clone() }), cm.add(ChipMat { data: br.chip.clone() }), cm.add(ChipMat { data: muscle.0.clone() })); }
            }
            tag_node(p, fo);
            hints(p, fo, &v);
        }
        if !ui.menu { toast(p, fo); }
        if ui.help { help(p, fo, ui.menu); }
        if let Some(t) = &v.trouble { trouble(p, fo, t, &v); }
        if v.closing { p.spawn((Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, width: percent(100), height: percent(100), ..abs(px(0), px(0), auto(), auto()) }, BackgroundColor(Color::srgba(0.02, 0.06, 0.08, 0.55)), GlobalZIndex(20), Hovered::default())).with_children(|p| plate(p, Node::default(), 30.0, |p| text(p, &fo.cond, 34.0, CREAM, "Koşu kaydediliyor…"))); }
        if cfg!(feature = "demo") { p.spawn((Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(6)), ..abs(px(24), auto(), auto(), px(14)) }, BackgroundColor(BRICK))).with_children(|p| text(p, &fo.semi, 17.0, CREAM, "SAHTE MOTOR: hareket ve spike'lar uydurma")); }
    });
}

/// Gövde dosyalarının tanıtımı ileride öğrenilecek becerileri de sayıyor; menü yalnız bugün olanı söyler.
fn blurb(b: &BodyInfo) -> String {
    match b.key.as_str() {
        "insansi" => "Gerçek ölçülü bir insan: iki ayak, yüksek ağırlık merkezi, en zor denge.",
        "raptor" => "Kuyruğuyla dengelenen iki ayaklı yırtıcı; bileği yerden yüksek, parmak ucunda durur.",
        "dortayakli" => "Kurt köpeği ölçülerinde: esnek bel, dört yaylı pati.",
        "kanguru" => "Kirişleri yay gibi çalışır; dururken kuyruğuna yaslanır.",
        "tirtil" => "Sekiz halkalı dev tırtıl; ilerlemek için boğumlarını dalgalandırması gerekir.",
        _ => return b.blurb.clone(),
    }.into()
}
fn menu(p: &mut Kids, fo: &Fonts, sim: &Sim, ui: &Ui, ready: bool, q: Quality) {
    plate(p, Node { width: px(560), ..abs(px(54), px(46), auto(), auto()) }, 26.0, |p| {
        text(p, &fo.bold, 128.0, CREAM, "EVRİM");
        text(p, &fo.medium, 23.0, DIM, "Yürümeyi kendi kendine öğrenen yaratıklar");
    });
    let mut list = col(9.0);
    list.position_type = PositionType::Absolute; list.left = px(54); list.top = px(300); list.width = px(560);
    p.spawn(list).with_children(|p| {
        for (i, b) in sim.bodies.iter().enumerate() {
            let on = i == ui.body;
            let saved = sim.saved(i, 0);
            p.spawn((Button, Hovered::default(), Btn(Act::Body(i)), Node { width: percent(100), padding: UiRect::axes(px(20), px(10)), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(7)), ..default() }, BackgroundColor(if on { CREAM } else { PLATE }), BorderColor::all(if on { CREAM } else { LINE }))).with_children(|p| {
                let ink = Color::srgb(0.05, 0.15, 0.185);
                p.spawn(row(18.0)).with_children(|p| {
                    text(p, &fo.cond, 26.0, if on { BRICK } else { YELLOW }, format!("{}", i + 1));
                    text(p, &fo.cond, 34.0, if on { ink } else { CREAM }, b.title.clone());
                });
                text(p, &fo.medium, 19.0, if on { ink } else { DIM }, saved.map_or("yeni".into(), |s| format!("{}. nesil", s.stats.len().max(1))));
            });
        }
    });
    let b = &sim.bodies[ui.body];
    plate(p, Node { width: px(560), ..abs(px(54), px(664), auto(), auto()) }, 24.0, |p| {
        para(p, &fo.medium, 22.0, CREAM, blurb(b), 500.0);
        p.spawn(Node { height: px(8), ..default() });
        text(p, &fo.body, 18.0, DIM, format!("{} parça · {} kas · {} nöron · {} duyu", b.parts.len(), b.joints.len(), b.neurons, b.inputs));
        p.spawn(Node { height: px(14), ..default() });
        if !b.skills.is_empty() {
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: px(8), ..row(8.0) }).with_children(|p| for (i, s) in b.skills.iter().enumerate() {
                let on = i == ui.skill;
                p.spawn((Button, Hovered::default(), Btn(Act::Skill(i)), Node { padding: UiRect::axes(px(13), px(5)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(if on { CREAM } else { Color::NONE }), BorderColor::all(LINE))).with_children(|p| text(p, &fo.semi, 19.0, if on { Color::srgb(0.05, 0.15, 0.185) } else { CREAM }, s.title.clone()));
            });
            p.spawn(Node { height: px(8), ..default() });
            if let Some(s) = b.skills.get(ui.skill) { para(p, &fo.body, 18.0, DIM, s.blurb.clone(), 500.0); }
            p.spawn(Node { height: px(14), ..default() });
        }
        let saved = sim.saved(ui.body, ui.skill);
        if let Some(c) = saved.as_ref().and_then(|s| s.champion.as_ref()) { text(p, &fo.semi, 20.0, YELLOW, format!("Rekor {} {} · {}. nesil", num(c.value, 1), b.skills.get(ui.skill).map_or("m", |s| &s.unit), c.generation)); p.spawn(Node { height: px(12), ..default() }); }
        if ui.ask_fresh {
            para(p, &fo.medium, 20.0, CREAM, "Kayıt yedeklenip sıfırdan başlanacak.", 500.0);
            p.spawn(Node { height: px(10), ..default() });
            p.spawn(row(12.0)).with_children(|p| { button(p, fo, "Sıfırdan başlat", Act::Start(true), true); button(p, fo, "Vazgeç", Act::AskFresh(false), false); });
        } else {
            p.spawn(row(12.0)).with_children(|p| {
                button(p, fo, if saved.is_some() { "Devam et" } else { "Başla" }, Act::Start(false), true);
                if saved.is_some() { button(p, fo, "Sıfırdan başla", Act::AskFresh(true), false); }
            });
        }
    });
    if !ready { p.spawn(abs(percent(62), percent(50), auto(), auto())).with_children(|p| text(p, &fo.cond, 26.0, CREAM, "Beden hazırlanıyor…")); }
    keyline(p, fo, &[("1-5", "beden"), ("Enter", "başlat"), ("H", "yardım"), ("Q", &format!("görüntü: {}", q.title())), ("F11", "tam ekran"), ("Esc", "çıkış")]);
}

fn keyline(p: &mut Kids, fo: &Fonts, k: &[(&str, &str)]) {
    p.spawn((Node { padding: UiRect::axes(px(16), px(5)), column_gap: px(20), border_radius: BorderRadius::all(px(6)), ..abs(auto(), auto(), px(24), px(14)) }, BackgroundColor(PLATE))).with_children(|p| for (a, b) in k {
        p.spawn(row(7.0)).with_children(|p| { text(p, &fo.cond, 18.0, YELLOW, *a); text(p, &fo.body, 17.0, CREAM, *b); });
    });
}
fn hints(p: &mut Kids, fo: &Fonts, v: &View) {
    let q = format!("görüntü: {}", v.quality.unwrap().title());
    let mut k: Vec<(&str, &str)> = vec![("Boşluk", "duraklat"), ("Tab", if v.turbo { "izlemeye dön" } else { "turbo" }), ("1-5", "hız"), ("R", if v.champ { "popülasyona dön" } else { "şampiyon" })];
    if v.champ { k.extend([("D", "dürt"), ("T", "engebe")]); } else if !v.turbo { k.push(("tık", "seç")); }
    if !v.turbo { k.push(("B", if v.brain { "sade görünüm" } else { "beyin" })); }
    k.extend([("H", "yardım"), ("Q", &q), ("Esc", "menü")]);
    keyline(p, fo, &k);
}

fn status(p: &mut Kids, fo: &Fonts, v: &View, chart: Handle<ChartMat>) {
    plate(p, Node { width: percent(100), ..default() }, 18.0, |p| {
        p.spawn(between()).with_children(|p| { live(p, &fo.cond, 21.0, DIM, Field::Mode); live(p, &fo.cond, 21.0, YELLOW, Field::SpeedT); });
        p.spawn(Node { align_items: AlignItems::Baseline, ..row(12.0) }).with_children(|p| { live(p, &fo.bold, 84.0, CREAM, Field::Gen); p.spawn(Node { margin: UiRect::bottom(px(12)), align_self: AlignSelf::FlexEnd, ..default() }).with_children(|p| text(p, &fo.cond, 30.0, DIM, if v.champ { "nesilden" } else { "nesil" })); });
        p.spawn((Node { width: percent(100), height: px(6), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::srgba(0.95, 0.92, 0.85, 0.16)))).with_children(|p| { p.spawn((ClockBar, Node { width: percent(0), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(YELLOW))); });
        p.spawn(Node { margin: UiRect::top(px(7)), ..between() }).with_children(|p| { live(p, &fo.medium, 19.0, CREAM, Field::Clock); live(p, &fo.medium, 19.0, CREAM, Field::Alive); });
        if v.support { live(p, &fo.body, 16.0, DIM, Field::Support); }
        p.spawn(Node { margin: UiRect::top(px(8)), align_items: AlignItems::Baseline, ..between() }).with_children(|p| { live(p, &fo.cond, 27.0, YELLOW, Field::Record); live(p, &fo.body, 17.0, DIM, Field::RecordBy); });
        p.spawn((Node { width: percent(100), height: px(74), margin: UiRect::top(px(8)), ..default() }, MaterialNode(chart)));
        p.spawn(Node { margin: UiRect::top(px(4)), ..between() }).with_children(|p| { p.spawn(row(12.0)).with_children(|p| { text(p, &fo.semi, 15.0, BEST, "en iyi"); text(p, &fo.semi, 15.0, GROUP_COL[0], "ortalama"); }); live(p, &fo.body, 15.0, DIM, Field::Top); });
    });
}
/// Sakin görünümün beyin levhası: izlenen yaratığın yalnız motor nöronları.
fn mini(p: &mut Kids, fo: &Fonts, mat: Handle<StripMat>) {
    plate(p, Node { width: percent(100), ..default() }, 18.0, |p| {
        p.spawn(Node { margin: UiRect::bottom(px(6)), ..between() }).with_children(|p| {
            text(p, &fo.cond, 19.0, DIM, "KASLARA GİDEN SPIKE'LAR");
            p.spawn(row(6.0)).with_children(|p| { text(p, &fo.cond, 18.0, YELLOW, "B"); text(p, &fo.body, 16.0, CREAM, "beyin"); });
        });
        p.spawn((Node { width: percent(100), height: px(118), ..default() }, MaterialNode(mat)));
    });
}
fn toast(p: &mut Kids, fo: &Fonts) {
    p.spawn(Node { width: percent(100), justify_content: JustifyContent::Center, ..abs(px(0), px(24), auto(), auto()) }).with_children(|p| {
        p.spawn((ToastNode, Node { padding: UiRect::axes(px(20), px(8)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(7)), ..default() }, BackgroundColor(PLATE), BorderColor::all(LINE), Visibility::Hidden)).with_children(|p| live(p, &fo.medium, 21.0, CREAM, Field::Toast));
    });
}
/// Kayıt sorunu: geçene kadar üstte durur, menüde de.
fn trouble(p: &mut Kids, fo: &Fonts, t: &str, v: &View) {
    // solda durum levhası ya da menü var
    p.spawn((Node { justify_content: JustifyContent::Center, ..abs(px(if v.menu { 640 } else { 380 }), px(if v.menu { 46 } else { 74 }), px(24), auto()) }, GlobalZIndex(15))).with_children(|p| {
        p.spawn((Node { padding: UiRect::axes(px(22), px(10)), border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(7)), ..col(4.0) }, BackgroundColor(BRICK), BorderColor::all(CREAM))).with_children(|p| {
            para(p, &fo.semi, 21.0, CREAM, t, 900.0);
            if v.refused { para(p, &fo.medium, 19.0, CREAM, "Kaydedilmediği için kapatılmadı. Bir daha kapatırsan yeniden denenir ve oyun her durumda kapanır.", 900.0); }
        });
    });
}
fn leaders(p: &mut Kids, fo: &Fonts) {
    plate(p, Node { width: percent(100), ..default() }, 16.0, |p| {
        p.spawn(Node { margin: UiRect::bottom(px(4)), ..between() }).with_children(|p| text(p, &fo.cond, 19.0, DIM, "ÖNDEKİLER"));
        for i in 0..5 { p.spawn((Button, Hovered::default(), Node { padding: UiRect::axes(px(6), px(2)), border_radius: BorderRadius::all(px(4)), ..between() }, BackgroundColor(Color::NONE), Rank(i))).with_children(|p| {
            p.spawn(row(10.0)).with_children(|p| { p.spawn((Dot(i), Node { width: px(11), height: px(11), border_radius: BorderRadius::all(px(6)), ..default() }, BackgroundColor(DIM))); live(p, &fo.medium, 19.0, CREAM, Field::Name(i)); });
            live(p, &fo.semi, 19.0, CREAM, Field::Val(i));
        }); }
    });
}
/// Beyin görünümü: altta tek pano. Solda spike akışı, ortada çip, sağda kaslar; yaratık üstte açıkta kalır.
fn board(p: &mut Kids, fo: &Fonts, sim: &Sim, br: &Brain, strip: Handle<StripMat>, chip: Handle<ChipMat>, muscle: Handle<ChipMat>) {
    let Some(b) = sim.body() else { return };
    const H: f32 = MUSCLE_H;
    plate(p, abs(px(24), auto(), px(24), px(56)), 18.0, |p| { p.spawn(Node { width: percent(100), column_gap: px(30), ..default() }).with_children(|p| {
        // spike akışı
        p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..col(8.0) }).with_children(|p| {
            p.spawn(between()).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Baseline, ..row(14.0) }).with_children(|p| { text(p, &fo.cond, 20.0, CREAM, "SPIKE AKIŞI"); text(p, &fo.body, 16.0, DIM, format!("motor satırı bir kasın {} nöronu, ötekiler tek nöron · son {} saniye, sağ kenar şimdi", b.pool, num(COLS as f32 * b.tick_ms / 1000.0, 1))); });
                live(p, &fo.semi, 18.0, YELLOW, Field::Who);
            });
            p.spawn(Node { width: percent(100), height: px(H), column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn(Node { width: px(78), height: percent(100), flex_shrink: 0.0, ..default() }).with_children(|p| for x in &br.bands {
                    let y = (x.y[0] + x.y[1]) * 0.5 * H - 11.0;
                    p.spawn(Node { width: percent(100), justify_content: JustifyContent::FlexEnd, column_gap: px(6), ..abs(auto(), px(y), px(0), auto()) }).with_children(|p| { text(p, &fo.semi, 17.0, GROUP_COL[x.col], x.title.clone()); text(p, &fo.body, 17.0, DIM, x.len.to_string()); });
                });
                p.spawn((Node { flex_grow: 1.0, height: percent(100), ..default() }, MaterialNode(strip)));
            });
        });
        // çip
        p.spawn(Node { width: px(CHIP[0]), flex_shrink: 0.0, ..col(8.0) }).with_children(|p| {
            p.spawn(between()).with_children(|p| { text(p, &fo.cond, 20.0, CREAM, "ÇİP"); text(p, &fo.body, 16.0, DIM, format!("Loihi 1 benzetimi · {} nöron", b.neurons)); });
            p.spawn((Node { width: px(CHIP[0]), height: px(CHIP[1]), ..default() }, MaterialNode(chip)));
            p.spawn(row(12.0)).with_children(|p| for (c, t) in [(0, format!("Duyu {}", b.inputs))].into_iter().chain(br.bands.iter().filter(|x| !x.bar).map(|x| (x.col, x.title.clone()))) {
                p.spawn(row(5.0)).with_children(|p| { p.spawn((Node { width: px(9), height: px(9), ..default() }, BackgroundColor(GROUP_COL[c]))); text(p, &fo.body, 15.0, CREAM, t); });
            });
            p.spawn(between()).with_children(|p| for (f, t) in [(Field::Spikes, "spike"), (Field::Synops, "sinaps olayı"), (Field::Rate, "nöron başına"), (Field::Energy, "enerji (tahmin)")] {
                p.spawn(col(0.0)).with_children(|p| { live(p, &fo.cond, 22.0, CREAM, f); text(p, &fo.body, 14.0, DIM, t); });
            });
        });
        // kaslar
        p.spawn(Node { width: px(372), flex_shrink: 0.0, ..col(8.0) }).with_children(|p| {
            p.spawn(between()).with_children(|p| { text(p, &fo.cond, 20.0, CREAM, "KASLAR"); text(p, &fo.body, 16.0, DIM, "üstte komut, altta harcanan tork"); });
            p.spawn(Node { width: percent(100), height: px(H), ..default() }).with_children(|p| {
                p.spawn((MuscleNode, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, MaterialNode(muscle)));
                let h = row_h(&br.muscles);
                let mut c = col(0.0); c.width = percent(100);
                p.spawn(c).with_children(|p| for s in &br.muscles {
                    let side = |p: &mut Kids, t: &str| { p.spawn(Node { width: percent(27), justify_content: JustifyContent::Center, ..default() }).with_children(|p| text(p, &fo.body, 15.0, DIM, t)); };
                    p.spawn(Node { width: percent(100), height: px(HEAD_H), align_items: AlignItems::Center, justify_content: if s.paired { JustifyContent::SpaceBetween } else { JustifyContent::FlexStart }, ..default() })
                        .with_children(|p| { if s.paired { side(p, "sol"); } text(p, &fo.cond, 17.0, YELLOW, s.title); if s.paired { side(p, "sağ"); } });
                    for m in &s.rows { p.spawn(Node { width: percent(if s.paired { 100 } else { 43 }), height: px(h), align_items: AlignItems::Center, justify_content: if s.paired { JustifyContent::Center } else { JustifyContent::FlexStart }, ..default() }).with_children(|p| text(p, &fo.body, (h * 0.86).min(16.0), CREAM, m.0.clone())); }
                });
            });
        });
    }); });
}
fn turbo(p: &mut Kids, fo: &Fonts, chart: Handle<ChartMat>) {
    p.spawn(Node { width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }).with_children(|p| {
        plate(p, Node { width: px(1080), ..default() }, 34.0, |p| {
            p.spawn(between()).with_children(|p| { text(p, &fo.cond, 24.0, YELLOW, "TURBO"); live(p, &fo.medium, 21.0, DIM, Field::TurboSub); });
            p.spawn(Node { align_items: AlignItems::Baseline, ..between() }).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Baseline, ..row(18.0) }).with_children(|p| { live(p, &fo.bold, 124.0, CREAM, Field::Gen); p.spawn(Node { margin: UiRect::bottom(px(20)), align_self: AlignSelf::FlexEnd, ..default() }).with_children(|p| text(p, &fo.cond, 44.0, DIM, "nesil")); });
                p.spawn(Node { align_items: AlignItems::FlexEnd, ..col(2.0) }).with_children(|p| { live(p, &fo.bold, 62.0, YELLOW, Field::Record); live(p, &fo.body, 20.0, DIM, Field::RecordBy); });
            });
            p.spawn((Node { width: percent(100), height: px(190), margin: UiRect::vertical(px(8)), ..default() }, MaterialNode(chart)));
            p.spawn(between()).with_children(|p| { live(p, &fo.medium, 21.0, CREAM, Field::Turbo); p.spawn(row(16.0)).with_children(|p| { live(p, &fo.body, 18.0, DIM, Field::Top); text(p, &fo.semi, 18.0, BEST, "en iyi"); text(p, &fo.semi, 18.0, GROUP_COL[0], "ortalama"); }); });
            p.spawn(Node { height: px(12), ..default() });
            for i in 0..3 { live(p, &fo.medium, 20.0, if i == 0 { CREAM } else { DIM }, Field::Note(i)); }
        });
    });
}
const STEM: f32 = 30.0;
fn tag_node(p: &mut Kids, fo: &Fonts) {
    p.spawn((TagNode, Node { padding: UiRect::axes(px(11), px(3)), border_radius: BorderRadius::all(px(5)), border: UiRect::all(px(1.5)), ..abs(px(0), px(0), auto(), auto()) }, BackgroundColor(PLATE), BorderColor::all(LINE), Visibility::Hidden)).with_children(|p| {
        live(p, &fo.semi, 18.0, CREAM, Field::Tag);
        // sap: levhayı yaratığın başına bağlar
        p.spawn(Node { width: px(0), align_items: AlignItems::Center, flex_direction: FlexDirection::Column, ..abs(percent(50), percent(100), auto(), auto()) }).with_children(|p| {
            p.spawn((Node { width: px(2), height: px(STEM), flex_shrink: 0.0, ..default() }, BackgroundColor(CREAM.with_alpha(0.75))));
            p.spawn((Node { width: px(7), height: px(7), flex_shrink: 0.0, border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(YELLOW)));
        });
    });
}
fn help(p: &mut Kids, fo: &Fonts, menu: bool) {
    p.spawn((Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, BackgroundColor(Color::srgba(0.02, 0.06, 0.08, 0.55)), GlobalZIndex(10), Hovered::default())).with_children(|p| {
        plate(p, Node { width: px(1240), ..default() }, 34.0, |p| {
            p.spawn(between()).with_children(|p| { text(p, &fo.bold, 54.0, CREAM, "Nasıl çalışır?"); button(p, fo, "Kapat (H)", Act::Help, false); });
            p.spawn(Node { height: px(14), ..default() });
            p.spawn(Node { column_gap: px(54), ..default() }).with_children(|p| {
                p.spawn(Node { width: px(650), ..col(15.0) }).with_children(|p| for (h, t) in [
                    ("Kimse yürümeyi öğretmez", "Her yaratık rastgele kurulmuş bir spiking beyinle başlar. Onu tutan bir şey yoktur: ilk nesiller bir iki saniyede düşer. Süre bitince en iyiler çoğalır, çocukları küçük farklarla doğar, kalanlar elenir. Yürüyüş nesiller içinde kendiliğinden çıkar. 180 nesilde yürüyemeyen soylar tükenir, yerlerine rastgele beyinli yeni aileler gelir; grafikteki kesikli çizgi o andır. Rekor silinmez."),
                    ("Beyin", "Nöronlar birbirine yalnız spike yollar: ya var ya yok. Kurallar Intel'in Loihi 1 çipindendir, ama bu bir benzetimdir; gerçek çip çalışmaz. Enerji değeri yayımlanmış çip ölçümlerinden hesaplanan bir tahmindir."),
                    ("Spike akışı", "Her çubuk gerçek bir spike'tır, sağ kenar şu andır. Her satır bir nörondur; motor satırı ise bir kası aynı yöne çeken 6 nöronu birlikte gösterir, sık attıkça parlar. Sade görünümde yalnız motor satırları, B ile açılan beyin görünümünde hepsi akar. Dolu şerit: o bölge yere değiyor."),
                    ("Çip ve kaslar", "Karenin dolması zar geriliminin eşiğe yaklaşmasıdır; dolunca nöron atar ve kare parlar. Uzvun içinde ışıyan çizgi, onu oynatan motor nöronları sık attıkça parlar. Kas çubuğu komutu, altındaki ince çizgi harcanan torku gösterir."),
                    ("Zemin", "Kalın beyaz çizgiler 5 metre arayladır. Kırmızı çizgi bu bedenin rekorudur: şampiyonun 64 ayrı denemede yürüdüğü yolun ortalaması, bu yüzden tek denemede geçilebilir. Giysi ve tüy rengi aileyi gösterir; düşenin rengi solar."),
                ] { p.spawn(col(2.0)).with_children(|p| { text(p, &fo.cond, 25.0, YELLOW, h); para(p, &fo.body, 19.0, CREAM, t, 650.0); }); });
                p.spawn(col(7.0)).with_children(|p| {
                    text(p, &fo.cond, 25.0, YELLOW, "Tuşlar");
                    for (k, t) in [("Boşluk", "duraklat, sürdür"), ("Tab", "turbo: çizmeden hızlı evrim"), ("1 2 3", "ağır çekim: 0,1 · 0,25 · 0,5"), ("4 5", "normal hız, iki kat hız"), ("R", "şampiyonu tek başına izle"), ("D", "şampiyonu dürt"), ("T", "şampiyona engebeli zemin"), ("Tık", "yaratık seç"), ("L", "yine lideri izle"), ("Sürükle", "kamerayı döndür"), ("Tekerlek", "yaklaş, uzaklaş"), ("B", "beyin görünümü"), ("P", "panelleri gizle"), ("Q", "görüntü kalitesi"), ("F11", "tam ekran, pencere"), ("Esc", if menu { "çıkış" } else { "menüye dön (kayıt durur)" })] {
                        p.spawn(row(12.0)).with_children(|p| { p.spawn(Node { width: px(88), ..default() }).with_children(|p| text(p, &fo.cond, 21.0, CREAM, k)); text(p, &fo.body, 19.0, CREAM, t); });
                    }
                });
            });
        });
    });
}

// ---- Canlı alanlar ----
/// Tıklama doğrudan dinlenir: `Activate`, basma ve bırakma aynı kareye düşünce (düşük kare hızı) kayboluyor.
fn click(on: On<PointerClick>, q: Query<&Btn>, r: Query<&Rank>, mut a: MessageWriter<Act>, sim: Res<Sim>) {
    if on.button != PointerButton::Primary { return; }
    if let Ok(b) = q.get(on.entity) { a.write(b.0.clone()); }
    if let Ok(k) = r.get(on.entity) && let Some(i) = ranks(&sim).get(k.0) { a.write(Act::Pick(*i)); }
}
fn buttons(mut q: Query<(&Hovered, &mut BorderColor), (Changed<Hovered>, With<Btn>)>, mut rows: Query<(&Hovered, &mut BackgroundColor), (Changed<Hovered>, With<Rank>)>) {
    for (h, mut c) in &mut q { *c = BorderColor::all(if h.get() { YELLOW } else { LINE }); }
    for (h, mut c) in &mut rows { c.0 = if h.get() { PLATE_HI } else { Color::NONE }; }
}
fn ranks(sim: &Sim) -> Vec<usize> {
    let Some(c) = &sim.cur else { return vec![] };
    let mut v: Vec<usize> = (0..c.creatures.len()).collect();
    v.sort_by(|&a, &b| c.creatures[b].value.total_cmp(&c.creatures[a].value).then(a.cmp(&b)));
    v.truncate(5);
    v
}
/// İzlenenin son iki saniyedeki yürüyüş hızı (m/s), gövdenin yerinden. Baştaki duruş hızı düşük göstermez; düşende yoktur.
#[derive(Default)]
struct Pace { who: (u64, u64), at: std::collections::VecDeque<(f32, f32)> }
impl Pace {
    fn add(&mut self, who: (u64, u64), t: f32, x: f32) {
        // geri sıçrama: şampiyon yeni tura başladı
        if self.who != who || self.at.back().is_some_and(|b| t < b.0 || x < b.1 - 1.0) { self.who = who; self.at.clear(); }
        if self.at.back().is_none_or(|b| t > b.0) { self.at.push_back((t, x)); }
        while self.at.len() > 2 && t - self.at[1].0 >= 2.0 { self.at.pop_front(); }
    }
    fn get(&self) -> Option<f32> { let (a, b) = (self.at.front()?, self.at.back()?); (b.0 - a.0 >= 1.0).then(|| (b.1 - a.1) / (b.0 - a.0)) }
}
fn fields(sim: Res<Sim>, ui: Res<Ui>, mut q: Query<(&Field, &mut Text)>, mut bar: Query<&mut Node, With<ClockBar>>, mut dots: Query<(&Dot, &mut BackgroundColor)>, time: Res<Time>, mut wait: Local<f32>, mut top: Local<Vec<usize>>, mut pace: Local<Pace>, mut who: Local<Option<(u64, Mode, Option<u64>)>>) {
    let Some(c) = &sim.cur else { return };
    if ui.menu { return; }
    // Sıralama saniyede dört kez değişir, sayılar okunabilsin.
    *wait -= time.delta_secs();
    // Gösterilen yaratık ya da koşu değişince sıra beklenmez: levha halkayla aynı karede geçer, eski sıra yeni karede kullanılmaz.
    let now = Some((c.run, c.mode, sim.shown(&ui).and_then(|i| c.creatures.get(i)).map(|x| x.id)));
    let slow = *wait <= 0.0 || *who != now;
    *who = now;
    if slow { *wait = 0.2; *top = ranks(&sim); }
    // nesil arası beklenirken süre durur ama yürüyüş sürer: ölçü benzetim saatiyledir
    if slow && let Some(i) = sim.shown(&ui) && let (Some(x), Some(p)) = (c.creatures.get(i), c.poses.get(i * sim.bodies[c.body].parts.len())) {
        if x.alive { pace.add((c.run, x.id), c.clock as f32, p.pos[0]); } else { pace.at.clear(); }
    }
    let speed = pace.get().map_or(String::new(), |v| format!(" · {} m/s", num(v.max(0.0), 1)));
    let pr = &sim.progress;
    let u = unit(&sim);
    let fo = c.focus.as_ref();
    let name = |i: usize| c.creatures.get(i).map_or(String::new(), |x| format!("{} #{}", family(x.family), x.id));
    for (f, mut t) in &mut q {
        // yeni kurulan boş alan sırasını beklemez
        if !slow && !t.0.is_empty() && matches!(f, Field::Name(_) | Field::Val(_) | Field::Spikes | Field::Synops | Field::Energy | Field::Rate | Field::Clock | Field::Tag | Field::Alive | Field::Support | Field::Record | Field::RecordBy | Field::Top | Field::Turbo | Field::TurboSub) { continue; }
        let s = match *f {
            Field::Toast => ui.toast.as_ref().map_or(String::new(), |t| t.0.clone()),
            Field::Gen => format!("{}.", c.generation),
            Field::Support => format!("askı desteği %{}", num(c.support * 100.0, 0)),
            Field::Mode => upper(&format!("{} · {}", sim.bodies[c.body].title, if c.mode == Mode::Champion { "şampiyon tekrarı".into() } else { sim.bodies[c.body].skills.get(c.skill).map_or(String::new(), |s| s.title.clone()) })),
            Field::SpeedT => if c.paused { "DURDU".into() } else if ui.speed != 1.0 { format!("×{}", num(ui.speed, if ui.speed < 0.3 { 2 } else if ui.speed < 1.0 { 1 } else { 0 })) } else { String::new() },
            Field::Clock => format!("{} / {} sn", num(c.time, 1), num(c.duration, 0)),
            Field::Alive => if c.creatures.len() > 1 { format!("ayakta {} / {}", c.creatures.iter().filter(|x| x.alive).count(), c.creatures.len()) } else if c.creatures.first().is_some_and(|x| !x.alive) { "düştü".into() } else { "ayakta".into() },
            Field::Record => pr.champion.as_ref().map_or("henüz rekor yok".into(), |x| format!("rekor {} {u}", num(x.value, 1))),
            Field::RecordBy => pr.champion.as_ref().map_or(String::new(), |x| format!("{}. nesil{}", x.generation, if x.unsupported { "" } else { " · destekli" })),
            Field::Name(i) => top.get(i).map_or(String::new(), |&k| name(k)),
            Field::Val(i) => top.get(i).and_then(|&k| c.creatures.get(k)).map_or(String::new(), |x| format!("{} {u}", num(x.value, 1))),
            Field::Spikes => fo.map_or("–".into(), |f| big(f.spikes)), Field::Synops => fo.map_or("–".into(), |f| big(f.synops)),
            Field::Energy => fo.map_or("–".into(), |f| format!("{} µJ", num(f.energy_uj, if f.energy_uj < 10.0 { 2 } else { 1 }))), Field::Rate => fo.map_or("–".into(), |f| format!("{} Hz", num(f.rate_hz, 0))),
            Field::Who => fo.map_or(String::new(), |f| name(f.creature)),
            Field::Top => { let (m, _) = chart_top(&pr.stats); format!("0 – {} {u}", num(m, if m < 3.0 { 1 } else { 0 })) }
            Field::Note(i) => pr.notes.iter().rev().nth(i).map_or(if i == 0 { "Henüz dönüm noktası yok.".into() } else { String::new() }, |n| format!("{}. nesil: {}", n.0, n.1)),
            Field::Turbo => pr.stats.last().map_or("İlk nesil koşuyor…".into(), |s| format!("son nesil: en iyi {} {u} · ortalama {} {u} · ayakta kalan {} · {} aile", num(s.best, 1), num(s.mean, 1), s.alive, s.families)),
            Field::TurboSub => format!("saniyede {} nesil", num(c.gens_per_s, if c.gens_per_s < 10.0 { 1 } else { 0 })),
            Field::Tag => sim.shown(&ui).map_or(String::new(), |i| format!("{} · {} {u}", if c.mode == Mode::Champion { format!("Şampiyon #{}", c.creatures.get(i).map_or(0, |x| x.id)) } else { name(i) }, num(c.creatures.get(i).map_or(0.0, |x| x.value), 1)) + &speed),
        };
        if t.0 != s { t.0 = s; }
    }
    let w = percent((c.time / c.duration.max(0.1) * 250.0).round() * 0.4);
    for mut n in &mut bar { if n.width != w { n.width = w; } }
    if slow { for (d, mut b) in &mut dots { if let Some(x) = top.get(d.0).and_then(|&k| c.creatures.get(k)) { let col: Color = family_color(x.hue).into(); if b.0 != col { b.0 = col; } } } }
}
/// İsim levhası yaratığın başının üstünde.
fn tag(sim: Res<Sim>, ui: Res<Ui>, skins: Res<Skins>, cam: Query<(&Camera, &Transform)>, mut q: Query<(&mut UiTransform, &mut Visibility, &ComputedNode), With<TagNode>>, s: Res<UiScale>) {
    for (mut n, mut v, cn) in &mut q {
        let at = (|| {
            let c = sim.cur.as_ref()?;
            let b = sim.body()?;
            let (i, np) = (sim.shown(&ui)?, b.parts.len());
            let ps = sim.poses.get(i * np..(i + 1) * np)?;
            // Sap başın tepesine iner. Başın merkezi kafayla birlikte döner: yaratık eğilince ya da düşünce levha başta kalır.
            let (head, mid, r) = skins.head(c.body);
            let at = sim_to_bevy(ps.get(head)?.0 + ps[head].1 * mid);
            if c.mode == Mode::Turbo { return None; }
            let (cam, tf) = cam.iter().next()?;
            cam.world_to_viewport(&GlobalTransform::from(*tf), at + Vec3::Y * (r + 0.05)).ok()
        })();
        match at {
            Some(p) => { let w = cn.size().x * cn.inverse_scale_factor() ; 
                // Dönüşümle taşınır: her karede yerleşim hesabı yapılmaz.
                let t = Val2::px(((p.x / s.0) - w * 0.5).round(), (p.y / s.0 - STEM - 40.0).round());
                if n.translation != t { n.translation = t; }
                if *v != Visibility::Inherited { *v = Visibility::Inherited; }
             }
            None => if *v != Visibility::Hidden { *v = Visibility::Hidden },
        }
    }
}
fn muscles(sim: Res<Sim>, br: Res<Brain>, m: Res<Muscle>, mut buffers: ResMut<Assets<ShaderBuffer>>, q: Query<(), With<MuscleNode>>) {
    if q.is_empty() || !sim.fresh { return; }
    if let Some(f) = sim.cur.as_ref().and_then(|c| c.focus.as_ref()) && let Some(mut b) = buffers.get_mut(&m.0) { b.clear(); b.extend_from_slice(&muscle_cells(&br, f)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Ekrandaki her yazı, oyunla gelen bütün yazı tiplerinde karşılığı olan harflerden oluşmalı.
    #[test]
    fn yazi_tipleri_turkce() {
        use ab_glyph::{Font, FontRef};
        for f in [&include_bytes!("../assets/BarlowSemiCondensed-Regular.ttf")[..], include_bytes!("../assets/BarlowSemiCondensed-Medium.ttf"), include_bytes!("../assets/BarlowSemiCondensed-SemiBold.ttf"), include_bytes!("../assets/BarlowCondensed-SemiBold.ttf"), include_bytes!("../assets/BarlowCondensed-Bold.ttf")] {
            let f = FontRef::try_from_slice(f).unwrap();
            for c in "ğüşıöçĞÜŞİÖÇâîµ×·–…'#%".chars() { assert_ne!(f.glyph_id(c).0, 0, "{c} yok"); }
        }
    }
    /// Alanlar gerçek sistemle, kareler elle verilerek doldurulur; saat ilerlemediği için bekleme süresi hiç dolmaz.
    #[test]
    fn levha_beklemez_bos_kare_cokertmez() {
        let mut sim = Sim::new(Box::new(crate::sim::tests::Mute));
        sim.bodies = std::sync::Arc::new(vec![evrim_core::body::stand_in(false).info]);
        let shot = |run: u64, mode: Mode, n: usize, who: usize| std::sync::Arc::new(Snapshot { run, mode, body: 0, skill: 0, generation: 1, time: 1.0, duration: 20.0, paused: false, clock: 1.0, poses: vec![], gens_per_s: 0.0, support: 0.0,
            creatures: (0..n).map(|i| Creature { id: i as u64 + 1, family: i as u32, value: i as f32, ..default() }).collect(), focus: (n > 0).then(|| Focus { creature: who, ..default() }) });
        sim.cur = Some(shot(1, Mode::Watch, 8, 2));
        let mut w = World::new();
        w.insert_resource(sim);
        w.insert_resource(Ui { menu: false, focus: Some(2), ..default() });
        w.insert_resource(Time::<()>::default());
        let [tag, val] = [Field::Tag, Field::Val(0)].map(|f| w.spawn((f, Text::new(""))).id());
        w.spawn((Dot(0), BackgroundColor(DIM)));
        let run = w.register_system(fields);
        w.run_system(run).unwrap();
        assert!(w.get::<Text>(tag).unwrap().0.contains("#3 ") && w.get::<Text>(val).unwrap().0.starts_with("7,0"));
        // seçim değişti ama motorun yeni beyni gelmedi: eski ad kalır; gelince aynı karede geçer
        w.resource_mut::<Ui>().focus = Some(5);
        w.run_system(run).unwrap();
        assert!(w.get::<Text>(tag).unwrap().0.contains("#3 "));
        w.resource_mut::<Sim>().cur = Some(shot(1, Mode::Watch, 8, 5));
        w.run_system(run).unwrap();
        assert!(w.get::<Text>(tag).unwrap().0.contains("#6 "), "{}", w.get::<Text>(tag).unwrap().0);
        // çöken benzetimin boş karesi, panel yeniden kurulurken gelir
        w.get_mut::<Text>(val).unwrap().0.clear();
        w.resource_mut::<Sim>().cur = Some(shot(2, Mode::Idle, 0, 0));
        w.run_system(run).unwrap();
        assert_eq!(w.get::<Text>(val).unwrap().0, "");
    }
    #[test]
    fn sayi_ve_buyuk_harf() { assert_eq!(num(13.72, 1), "13,7"); assert_eq!(upper("insansı ışık"), "İNSANSI IŞIK"); assert_eq!(big(1_250_000), "1,2 mn"); }
    /// Duran başlangıç iki saniye sonra ölçüden çıkar; yaratık ya da tur değişince ölçü baştan başlar.
    #[test]
    fn hiz_yerden_olculur() {
        let mut p = Pace::default();
        for k in 0..=25 { let t = k as f32 * 0.2; p.add((1, 7), t, (t - 1.0).max(0.0) * 1.2); if k == 4 { assert_eq!(p.get(), None); } }
        assert!((p.get().unwrap() - 1.2).abs() < 0.01);
        p.add((1, 7), 5.2, 0.0);
        assert_eq!(p.get(), None);
        p.add((1, 8), 5.4, 0.0);
        assert_eq!(p.get(), None);
    }
    #[test]
    fn hiz_hep_gecerli() { for s in [0.0, -1.0, f32::NAN, f32::INFINITY] { assert_eq!(speed(s), None); } assert_eq!((speed(0.25), speed(1e9)), (Some(0.25), Some(32.0))); }
}
