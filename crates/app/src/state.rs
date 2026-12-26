//! Arayüz durumu ve eylemler: tuş, düğme ve çekim betiği aynı `Act` iletisini yollar.
use bevy::prelude::*;

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step { Input, Sim, Camera, Scene, Hud }

#[derive(Resource)]
pub struct Ui {
    pub menu: bool, pub help: bool, /** paneller görünür mü; beyin görünümü açık mı */ pub panels: bool, pub brain: bool, pub body: usize, pub skill: usize,
    /// None: lideri izle; Some: seçilen yaratık.
    pub picked: Option<usize>, pub focus: Option<usize>, pub speed: f32, pub paused: bool, pub rough: bool, pub ask_fresh: bool,
    /// Kapanış sürüyor: koşu kaydedilene kadar ekran çizilir. `refused`: kayıt yazılamadığı için kapanmadı.
    pub closing: bool, pub refused: bool,
    /// Başlatılırken ekrandaki koşu numarası: sonraki koşu hiç başlamazsa menüye dönülür.
    pub from: u64,
    /// Kısa ileti ve kalan süresi (s).
    pub toast: Option<(String, f32)>,
}
impl Ui { pub fn say(&mut self, t: impl Into<String>, s: f32) { self.toast = Some((t.into(), s)); } }
impl Default for Ui { fn default() -> Self { Self { menu: true, help: false, panels: true, brain: false, body: 0, skill: 0, picked: None, focus: None, speed: 1.0, paused: false, rough: false, ask_fresh: false, closing: false, refused: false, from: 0, toast: None } } }

#[derive(Message, Clone, Debug)]
pub enum Act {
    Body(usize), Skill(usize), Start(bool), AskFresh(bool), Menu, Help, Panels, Brain, Pause, Turbo, Champion, Rough, Speed(f32), Leader, Pick(usize), Poke, Quality, Fullscreen, Quit,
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
