//! Simülasyon (evrim-core) ile ekran (evrim-app) arasındaki ortak tipler. Mantık yok.
//! Birimler SI. Dünya eksenleri: x ileri, y sol, z yukarı. Kuaternion sırası w, x, y, z.
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose { pub pos: [f32; 3], pub quat: [f32; 4] }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sphere { r: f32 },
    /// Yerel z boyunca; `half` iki küre merkezi arasının yarısı.
    Capsule { r: f32, half: f32 },
    Ellipsoid { radii: [f32; 3] },
    Box { half: [f32; 3] },
    Cylinder { r: f32, half: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Left, Right, Middle }

/// Fizikteki bir katı cisim. `rest`: bütün eklemler sıfır açıdayken cismin DÜNYA pozu (ebeveynine göre değil);
/// `shapes`: temas ve görünüş şekillerinin hepsi, dosyadaki sırayla, cismin kendi eksenlerinde.
#[derive(Clone, Debug)]
pub struct Part { pub name: String, pub parent: Option<usize>, pub side: Side, pub rest: Pose, pub mass: f32, pub shapes: Vec<(Shape, Pose)> }

/// Kaslı bir serbestlik derecesi; yaylı (kassız) eklemler listede yoktur. `neurons`: kası süren motor nöronu
/// (spike satırında girişlerden sonraki dizin) öbeğinin ilki, öbekte art arda
/// `BodyInfo::pool` nöron vardır; orta hat kaslarında ikinci öbek ters yöne çeker.
#[derive(Clone, Debug)]
pub struct Joint { pub name: String, pub title: String, pub side: Side, pub part: usize, pub range: [f32; 2], pub torque: f32, pub neurons: (usize, Option<usize>) }

#[derive(Clone, Debug)]
pub struct Skill { pub key: String, pub title: String, pub blurb: String, pub unit: String }

/// Nöron öbeği (duyu, halka, ara, motor ...): spike dizisinde art arda duran aralık.
#[derive(Clone, Debug)]
pub struct Group { pub title: String, pub start: usize, pub len: usize }

#[derive(Clone, Debug)]
pub struct BodyInfo {
    pub key: String, pub title: String, pub blurb: String,
    pub parts: Vec<Part>, pub joints: Vec<Joint>, pub contacts: Vec<String>, pub skills: Vec<Skill>,
    /// Bir spike satırı = girişler, sonra nöronlar. `inputs` giriş sayısı, `neurons` nöron sayısı.
    pub inputs: usize, pub neurons: usize, pub groups: Vec<Group>, pub tick_ms: f32,
    /// Bir kası aynı yöne birlikte süren motor nöronu sayısı.
    pub pool: usize,
}

/// `hue`: aile rengi, renk çemberinde 0..1 (derece değil).
#[derive(Clone, Copy, Debug, Default)]
pub struct Creature { pub id: u64, pub family: u32, pub hue: f32, pub alive: bool, pub value: f32, pub score: f32 }

/// Seçili yaratığın beyni. Ekranda görünen her spike buradan gelir, uydurulmaz.
#[derive(Clone, Debug, Default)]
pub struct Focus {
    pub creature: usize,
    /// Önceki kareden bu yana geçen tikler, sırayla; her tik (inputs + neurons) baytlık 0/1. Sonuncusu karenin anıdır.
    /// `first_tick` motorun ömrü boyunca artar, nesil değişince sıfırlanmaz.
    pub first_tick: u64, pub ticks: Vec<Vec<u8>>,
    /// Zar gerilimi / eşik, nöron başına.
    pub membrane: Vec<f32>,
    /// Motor komutu -1..1 ve o anki kas torku oranı 0..1, eklem başına.
    pub command: Vec<f32>, pub effort: Vec<f32>,
    pub contacts: Vec<bool>,
    pub spikes: u64, pub synops: u64, pub energy_uj: f32, pub rate_hz: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Idle, Watch, Turbo, Champion }

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub run: u64, pub mode: Mode, pub body: usize, pub skill: usize, pub generation: u32,
    pub time: f32, pub duration: f32, pub paused: bool,
    /// Simüle edilen toplam süre (s): motorun ömrü boyunca artar, duraklayınca durur. Ekran ara kareleri bununla kurar.
    pub clock: f64,
    pub creatures: Vec<Creature>,
    /// creatures.len() * parts.len(), yaratık yaratık. Herkes y = 0 çevresinde koşar; kulvarlara ekran dağıtır.
    pub poses: Vec<Pose>,
    pub focus: Option<Focus>,
    pub gens_per_s: f32, pub support: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GenStats { pub generation: u32, pub best: f32, pub mean: f32, pub alive: u32, pub rate_hz: f32, pub families: u32 }

#[derive(Clone, Debug)]
pub struct Champion { pub id: u64, pub generation: u32, pub value: f32, pub unsupported: bool }

#[derive(Clone, Debug, Default)]
pub struct Progress { pub stats: Vec<GenStats>, pub champion: Option<Champion>, pub notes: Vec<(u32, String)> }

/// Zemin: z(x, y). Düz zeminde `heights` boştur.
#[derive(Clone, Debug, Default)]
pub struct Ground { pub origin: [f32; 2], pub step: f32, pub nx: usize, pub ny: usize, pub heights: Vec<f32>, pub blocks: Vec<(Pose, [f32; 3])> }

#[derive(Clone, Debug)]
pub enum Command {
    /// fresh: kaydı yedekle, sıfırdan başla.
    Start { body: usize, skill: usize, fresh: bool },
    Stop, Pause(bool), Speed(f32), Turbo(bool), PlayChampion(bool), Focus(usize),
    /// Bozuk zemin: yalnız şampiyon tekrarını etkiler, evrim düz zeminde sürer.
    Rough(bool),
    /// Yaratığa hız darbesi (m/s): kullanıcı dürtmesi. Yalnız şampiyon tekrarında geçerlidir.
    Poke { creature: usize, dv: [f32; 3] },
}

/// Simülasyon kendi iş parçacıklarında koşar; bu çağrıların hiçbiri beklemez.
pub trait Engine: Send {
    fn bodies(&self) -> Arc<Vec<BodyInfo>>;
    /// Kayıtlı koşu varsa özeti (menü kartı için).
    fn saved(&self, body: usize, skill: usize) -> Option<Progress>;
    fn send(&mut self, c: Command);
    /// Son çağrıdan beri yeni kare varsa döner. Aradaki kareler atlansa da spike tikleri kaybolmaz.
    fn poll(&mut self) -> Option<Arc<Snapshot>>;
    fn progress(&self) -> Arc<Progress>;
    fn ground(&self) -> Arc<Ground>;
    /// Oyuncunun bilmesi gereken sorun (kayıt yazılamıyor, koşu başka pencerede açık); geçince None olur.
    fn trouble(&self) -> Option<Arc<str>> { None }
    /// Kapanışı ister: koşu kaydedilir. Sonucu `closed` söyler; o gelene kadar ekran çizmeyi sürdürür.
    fn quit(&mut self) {}
    /// None: sürüyor. Some(true): her şey kayıtlı. Some(false): kaydedilemedi, koşu bellekte duruyor.
    fn closed(&self) -> Option<bool> { Some(true) }
}
