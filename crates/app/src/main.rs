//! EVRİM ekranı. Simülasyon `evrim_kontrat::Engine` arkasındadır; motor yalnız `engine()` içinde seçilir.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod brain; mod camera; mod capture; mod herd; mod hud; mod looks; mod sim; mod skin; mod state; mod world;
#[cfg(feature = "demo")] mod demo;

use bevy::{app::ScheduleRunnerPlugin, ecs::schedule::SingleThreadedExecutor, diagnostic::FrameTimeDiagnosticsPlugin, prelude::*, render::{RenderPlugin, diagnostic::RenderDiagnosticsPlugin, settings::{PowerPreference, WgpuSettings}}, window::{ExitCondition, PresentMode, WindowMode}, winit::WinitPlugin};
use state::*;
use std::time::Duration;

/// Motorun bağlandığı tek yer.
#[cfg(feature = "demo")]
fn engine() -> Box<dyn evrim_kontrat::Engine> { warn!("SAHTE MOTOR: hareket ve spike'lar uydurmadır (demo özelliği)."); Box::new(demo::Demo::new()) }
#[cfg(not(feature = "demo"))]
fn engine() -> Box<dyn evrim_kontrat::Engine> { Box::new(evrim_core::Simulation::new()) }

#[cfg(feature = "demo")]
fn physics() -> Result<(), String> { Ok(()) }
#[cfg(not(feature = "demo"))]
fn physics() -> Result<(), String> { evrim_core::mj::ready() }

/// Oyun açılamıyorsa nedenini söyler. Windows'ta program konsolsuzdur, ileti kutusu açılır.
fn complain(t: &str) {
    eprintln!("EVRİM açılamadı: {t}");
    #[cfg(windows)] {
        #[link(name = "user32")]
        unsafe extern "system" { fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32; }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(t).as_ptr(), wide("EVRİM açılamadı").as_ptr(), 0x10); }      // 0x10: hata simgesi
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let shot = opt("--cekim");
    let size = opt("--boyut").and_then(|s| { let (a, b) = s.split_once('x')?; Some(UVec2::new(a.parse().ok()?, b.parse().ok()?)) }).unwrap_or(UVec2::new(1920, 1080));
    let quality = match opt("--kalite").as_deref() { Some("dusuk") => Quality::Low, Some("orta") => Quality::Mid, _ => Quality::High };
    let windowed = args.iter().any(|a| a == "--pencere");
    let free = args.iter().any(|a| a == "--serbest");
    let power = if args.iter().any(|a| a == "--tumlesik") { PowerPreference::LowPower } else { PowerPreference::HighPerformance };

    let mut app = App::new();
    let mut plugins = DefaultPlugins.build().set(RenderPlugin { render_creation: WgpuSettings { power_preference: power, ..default() }.into(), ..default() });
    // Simülasyon iş parçacıkları için yer bırak.
    plugins = plugins.set(TaskPoolPlugin { task_pool_options: bevy::app::TaskPoolOptions { max_total_threads: 6, ..default() } });
    if shot.is_some() {
        plugins = plugins.set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() }).disable::<WinitPlugin>();
    } else {
        plugins = plugins.set(WindowPlugin { primary_window: Some(Window {
            title: "EVRİM".into(), present_mode: if free { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
            mode: if windowed { WindowMode::Windowed } else { WindowMode::BorderlessFullscreen(MonitorSelection::Current) }, resolution: (1600, 900).into(), ..default()
        // pencereyi `hud::leave` kapatır: önce koşu kaydedilir
        }), close_when_requested: false, ..default() });
    }
    if let Err(e) = physics() { complain(&e); std::process::exit(1); }
    app.add_plugins(plugins);
    if shot.is_some() { app.add_plugins((ScheduleRunnerPlugin::run_loop(if free { Duration::ZERO } else { Duration::from_secs_f64(1.0 / 60.0) }), RenderDiagnosticsPlugin)); }
    app.add_plugins(FrameTimeDiagnosticsPlugin::default());
    if shot.is_some() { app.init_resource::<capture::MainTime>().add_systems(First, capture::main_begin).add_systems(Last, capture::main_end); }
    let sim = sim::Sim::new(engine());
    if let Some(dir) = &shot {
        let script = opt("--betik").unwrap_or_else(|| "bekle 3; cek menu; basla insansi; bekle 5; cek izleme".into());
        let img = capture::target(&mut app.world_mut().resource_mut::<Assets<Image>>(), size);
        app.insert_resource(capture::Script::new(dir, &script, sim.bodies.iter().map(|b| b.key.clone()).collect(), size)).insert_resource(camera::Offscreen(Some(img)));
    }
    app.insert_resource(ClearColor(Color::srgb_u8(0x8F, 0xB0, 0xB4))).insert_resource(sim).insert_resource(quality)
        .init_resource::<Ui>().init_resource::<camera::Rig>().init_resource::<camera::Offscreen>().add_message::<Act>()
        .configure_sets(Update, (Step::Input, Step::Sim, Step::Camera, Step::Scene, Step::Hud).chain())
        .add_plugins((herd::HerdPlugin, world::WorldPlugin, hud::HudPlugin))
        .add_systems(PostStartup, camera::setup).add_systems(Last, sim::close)
        .add_systems(Update, ((capture::run.run_if(resource_exists::<capture::Script>), hud::keys, hud::act, hud::leave).chain().in_set(Step::Input), (sim::poll, camera::focus).chain().in_set(Step::Sim), (camera::drive, camera::quality).chain().in_set(Step::Camera)))
    ;
    // Ana döngüdeki yüzlerce küçük sistemi iş parçacıklarına dağıtmak, dağıtılan işten pahalı; tek sırada koşarlar.
    app.edit_schedule(First, tek).edit_schedule(PreUpdate, tek).edit_schedule(Update, tek).edit_schedule(PostUpdate, tek).edit_schedule(Last, tek);
    app.run();
}
fn tek(s: &mut Schedule) { s.set_executor(SingleThreadedExecutor::new()); }
