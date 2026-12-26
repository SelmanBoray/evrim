//! Arayüz durumu ve eylemler: tuş, düğme ve çekim betiği aynı `Act` iletisini yollar.
use bevy::prelude::*;

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step { Input, Sim, Camera, Scene, Hud }

#[derive(Resource)]
pub struct Ui {
    pub menu: bool, pub help: bool, pub panels: bool, pub body: usize, pub skill: usize,
    /// None: lideri izle; Some: seçilen yaratık.
    pub picked: Option<usize>, pub focus: Option<usize>, pub speed: f32, pub paused: bool, pub rough: bool, pub ask_fresh: bool,
}
impl Default for Ui { fn default() -> Self { Self { menu: true, help: false, panels: true, body: 0, skill: 0, picked: None, focus: None, speed: 1.0, paused: false, rough: false, ask_fresh: false } } }

#[derive(Message, Clone, Debug)]
pub enum Act {
    Body(usize), Skill(usize), Start(bool), AskFresh, Menu, Help, Panels, Pause, Turbo, Champion, Rough, Speed(f32), Leader, Pick(usize), Poke, Quality, Fullscreen, Quit,
}

/// Görüntü kalitesi: tümleşik Intel için Düşük.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality { Low, Mid, High }
impl Quality {
    pub fn next(self) -> Self { match self { Self::Low => Self::Mid, Self::Mid => Self::High, Self::High => Self::Low } }
    pub fn title(self) -> &'static str { match self { Self::Low => "düşük", Self::Mid => "orta", Self::High => "yüksek" } }
    /// En ince ağın kullanıldığı uzaklık (m).
    pub fn lod_near(self) -> f32 { match self { Self::Low => 2.2, Self::Mid => 4.0, Self::High => 6.0 } }
}
