//! MuJoCo 4.2'ye ince bağ: kitaplığı açar, model ve veri belleğini Rust dilimleri olarak gösterir.
//!
//! Paylaşımlı kitaplık programın içindedir (mujoco/*.gz) ve yalnız özeti denetlenmiş baytlar yüklenir: Linux'ta
//! diske hiç yazılmadan bellekten, Windows'ta yükleme bitene dek kimsenin değiştiremeyeceği biçimde açık tutulan
//! dosyadan. Derlemede ağ, C derleyicisi ya da kurulum gerekmez.
use crate::mj_ofset as o;
use sha2::{Digest, Sha256};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, OnceLock};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const LIB: (&str, &str, &[u8]) = ("libmujoco.so.4.2.0", "d55214a5b76432cae05afad400989abff5f0e1bf4d95d3aa4ba156b71ceca9a8", include_bytes!("../mujoco/libmujoco.so.gz"));
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const LIB: (&str, &str, &[u8]) = ("mujoco.dll", "33fddeef0d84783c146b66d1405af27e92a2e7417577eaa9ea9bf9f2c6167ff8", include_bytes!("../mujoco/mujoco.dll.gz"));
#[cfg(not(all(any(target_os = "linux", target_os = "windows"), target_arch = "x86_64")))]
compile_error!("EVRİM yalnız x86_64 Linux ve Windows için MuJoCo taşır");

type P = *mut c_void;
struct Api {
    vfs_default: unsafe extern "C" fn(P),
    vfs_add: unsafe extern "C" fn(P, *const c_char, *const c_void, c_int) -> c_int,
    vfs_delete: unsafe extern "C" fn(P),
    load_xml: unsafe extern "C" fn(*const c_char, P, *mut c_char, c_int) -> P,
    delete_model: unsafe extern "C" fn(P),
    make_data: unsafe extern "C" fn(P) -> P,
    delete_data: unsafe extern "C" fn(P),
    reset_data: unsafe extern "C" fn(P, P),
    step: unsafe extern "C" fn(P, P),
    forward: unsafe extern "C" fn(P, P),
    id2name: unsafe extern "C" fn(P, c_int, c_int) -> *const c_char,
    object_velocity: unsafe extern "C" fn(P, P, c_int, c_int, *mut f64, c_int),
    _lib: libloading::Library, _file: Option<std::fs::File>,
}
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

extern "C" fn quiet(_: *const c_char) {}
extern "C" fn fatal(msg: *const c_char) {
    eprintln!("MuJoCo hatası: {}", unsafe { CStr::from_ptr(msg) }.to_string_lossy());
    std::process::abort()
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// Bu makinede fizik çalışır mı? Hata iletisi oyuncuya olduğu gibi gösterilebilir. Program açılırken bir kez
/// sorulur; sorulmazsa ilk kullanımda aynı iletiyle panik olur.
pub fn ready() -> Result<(), String> { API.get_or_init(open).as_ref().map(|_| ()).map_err(Clone::clone) }
fn api() -> &'static Api { API.get_or_init(open).as_ref().unwrap_or_else(|e| panic!("{e}")) }

fn intact(bytes: &[u8]) -> bool { Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() == LIB.1 }
fn unpack() -> Result<Vec<u8>, String> {
    let mut lib = Vec::new();
    flate2::read::GzDecoder::new(LIB.2).read_to_end(&mut lib).map_err(|e| e.to_string())?;
    if intact(&lib) { Ok(lib) } else { Err("gömülü kitaplığın özeti tutmuyor; program dosyası bozuk".into()) }
}
fn dlopen(p: &Path) -> Result<libloading::Library, String> { unsafe { libloading::Library::new(p) }.map_err(|e| format!("{}: {e}", p.display())) }

/// Denetlenen baytların kendisini yükler. İkinci değer, kitaplık yaşadıkça açık kalması gereken dosyadır.
#[cfg(target_os = "linux")]
fn load() -> Result<(libloading::Library, Option<std::fs::File>), String> {
    use std::{io::Write, os::{fd::{AsRawFd, FromRawFd}, unix::fs::DirBuilderExt}};
    unsafe extern "C" { fn memfd_create(name: *const c_char, flags: u32) -> c_int; fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int; }
    let lib = unpack()?;
    let fd = unsafe { memfd_create(c"libmujoco".as_ptr(), 3) };      // 3: CLOEXEC | ALLOW_SEALING
    if fd >= 0 {
        let mut f = unsafe { std::fs::File::from_raw_fd(fd) };
        // 1033: F_ADD_SEALS; 15: içerik ve boy artık değişmez
        if f.write_all(&lib).is_ok() && unsafe { fcntl(fd, 1033, 15 as c_int) } == 0 && let Ok(l) = dlopen(Path::new(&format!("/proc/self/fd/{}", f.as_raw_fd()))) { return Ok((l, Some(f))); }
    }
    // Bellekten yüklemeye izin vermeyen sistem: yalnız bize açık, bu çalışmaya özel yeni bir klasör. Yüklenince silinir.
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let mut why = String::new();
    for base in [var("XDG_RUNTIME_DIR"), var("XDG_CACHE_HOME"), var("HOME").map(|h| h.join(".cache")), Some(std::env::temp_dir())].into_iter().flatten() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = base.join(format!("evrim-mujoco-{}-{now}", std::process::id()));
        if let Err(e) = std::fs::DirBuilder::new().mode(0o700).create(&dir) { why = format!("{}: {e}", dir.display()); continue; }
        let file = dir.join(LIB.0);
        let got = std::fs::write(&file, &lib).map_err(|e| e.to_string()).and_then(|_| dlopen(&file));
        let _ = std::fs::remove_dir_all(&dir);
        match got { Ok(l) => return Ok((l, None)), Err(e) => why = e }
    }
    Err(why)
}
#[cfg(windows)]
fn load() -> Result<(libloading::Library, Option<std::fs::File>), String> {
    use std::os::windows::fs::OpenOptionsExt;
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map_or_else(std::env::temp_dir, Into::into);
    let dir = base.join("evrim").join(format!("mujoco-4.2.0-{}", &LIB.1[..12]));
    let path = dir.join(LIB.0);
    // Başkası okuyabilir ama yazamaz, silemez, adını değiştiremez (1: FILE_SHARE_READ): denetlenen dosya yüklenendir.
    let locked = || -> Option<std::fs::File> {
        let mut f = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).ok()?;
        let mut b = Vec::new();
        f.read_to_end(&mut b).ok()?;
        intact(&b).then_some(f)
    };
    let file = match locked() {
        Some(f) => f,
        None => {
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            // iki süreç aynı anda açılabilir: her biri kendi adına yazar, sonra yerine koyar
            let tmp = dir.join(format!("{}.{}.tmp", LIB.0, std::process::id()));
            let put = std::fs::write(&tmp, unpack()?).and_then(|_| std::fs::rename(&tmp, &path));
            if put.is_err() { let _ = std::fs::remove_file(&tmp); }
            locked().ok_or_else(|| format!("{} yazılamadı{}", path.display(), put.err().map_or(String::new(), |e| format!(": {e}"))))?
        }
    };
    // Eksik çalışma kitaplığını Windows yalnız "modül bulunamadı" diye bildirir; hangisi olduğu tek tek denenir.
    let lib = dlopen(&path).map_err(|e| {
        let gone: Vec<&str> = ["VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "MSVCP140.dll", "MSVCP140_ATOMIC_WAIT.dll"].into_iter().filter(|n| unsafe { libloading::Library::new(n) }.is_err()).collect();
        if gone.is_empty() { e } else { format!("Bilgisayarda güncel Microsoft Visual C++ çalışma kitaplığı yok (eksik: {}).\n\nÜcretsiz kurulum: https://aka.ms/vs/17/release/vc_redist.x64.exe\nKurduktan sonra EVRİM'i yeniden aç.", gone.join(", ")) }
    })?;
    Ok((lib, Some(file)))
}

fn open() -> Result<Api, String> {
    // Taşınan iki kitaplık da AVX komutlarıyla derlenmiştir; olmayan işlemcide program açıklamasız çökerdi.
    if !std::arch::is_x86_feature_detected!("avx") { return Err("Bu bilgisayarın işlemcisi AVX komutlarını desteklemiyor. EVRİM'in fizik motoru (MuJoCo) 2011'den sonra çıkmış, AVX destekli bir işlemci ister.".into()); }
    let (lib, file) = load().map_err(|e| format!("Fizik motoru (MuJoCo) açılamadı.\n{e}"))?;
    unsafe {
        macro_rules! f { ($n:literal) => { *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| e.to_string())? } }
        let version: unsafe extern "C" fn() -> c_int = f!("mj_version");
        if version() != o::VERSION { return Err(format!("beklenmeyen sürüm {}", version())); }
        let warn: *mut extern "C" fn(*const c_char) = f!("mju_user_warning");
        *warn = quiet;                      // yoksa çalışma klasörüne MUJOCO_LOG.TXT yazar
        let err: *mut extern "C" fn(*const c_char) = f!("mju_user_error");
        *err = fatal;
        Ok(Api {
            vfs_default: f!("mj_defaultVFS"), vfs_add: f!("mj_addBufferVFS"), vfs_delete: f!("mj_deleteVFS"),
            load_xml: f!("mj_loadXML"), delete_model: f!("mj_deleteModel"),
            make_data: f!("mj_makeData"), delete_data: f!("mj_deleteData"), reset_data: f!("mj_resetData"),
            step: f!("mj_step"), forward: f!("mj_forward"), id2name: f!("mj_id2name"), object_velocity: f!("mj_objectVelocity"),
            _lib: lib, _file: file,
        })
    }
}

pub const OBJ_BODY: i32 = 1;
pub const OBJ_JOINT: i32 = 3;
pub const OBJ_GEOM: i32 = 5;
pub const OBJ_SITE: i32 = 6;
pub const OBJ_ACTUATOR: i32 = 19;
pub const OBJ_SENSOR: i32 = 20;

unsafe fn at<T: Copy>(p: P, off: usize) -> T { unsafe { *(p.cast::<u8>().add(off).cast::<T>()) } }
unsafe fn arr<'a, T>(p: P, off: usize, n: usize) -> &'a [T] {
    unsafe { let q: *const T = at(p, off); if n == 0 || q.is_null() { &[] } else { std::slice::from_raw_parts(q, n) } }
}

/// Modelin boyları. Dizi uzunlukları bunlardan hesaplanır; `Model` üzerinden yalnız okunur.
pub struct Dims {
    pub nq: usize, pub nv: usize, pub nu: usize, pub nbody: usize, pub njnt: usize, pub ngeom: usize, pub nsite: usize, pub nkey: usize, pub nsensor: usize, pub nsensordata: usize,
}
/// Derlenmiş model. Yüklendikten sonra değişmez, iş parçacıkları ortak kullanır.
pub struct Model { p: P, n: Dims }
impl std::ops::Deref for Model { type Target = Dims; fn deref(&self) -> &Dims { &self.n } }
unsafe impl Send for Model {}
unsafe impl Sync for Model {}
impl Drop for Model { fn drop(&mut self) { unsafe { (api().delete_model)(self.p) } } }

macro_rules! model_arrays { ($($name:ident: $t:ty, $off:ident, $n:ident * $k:expr;)*) => { $(pub fn $name(&self) -> &[$t] { unsafe { arr(self.p, o::$off, self.$n * $k) } })* } }

impl Model {
    /// files: sanal dosyalar (ad, içerik); ilki ana dosyadır.
    pub fn load(files: &[(&str, &str)]) -> Result<Model, String> {
        let a = api();
        unsafe {
            let mut vfs = [0u64; 4];                 // mjVFS tek işaretçidir; pay bırakıldı
            let v: P = vfs.as_mut_ptr().cast();
            (a.vfs_default)(v);
            for (name, text) in files {
                let c = CString::new(*name).unwrap();
                if (a.vfs_add)(v, c.as_ptr(), text.as_ptr().cast(), text.len() as c_int) != 0 {
                    (a.vfs_delete)(v);
                    return Err(format!("{name} belleğe eklenemedi"));
                }
            }
            let mut err = [0 as c_char; 1024];
            let main = CString::new(files[0].0).unwrap();
            let p = (a.load_xml)(main.as_ptr(), v, err.as_mut_ptr(), 1024);
            (a.vfs_delete)(v);
            if p.is_null() { return Err(CStr::from_ptr(err.as_ptr()).to_string_lossy().into_owned()); }
            let n = |off| at::<i64>(p, off) as usize;
            Ok(Model { p, n: Dims { nq: n(o::M_nq), nv: n(o::M_nv), nu: n(o::M_nu), nbody: n(o::M_nbody), njnt: n(o::M_njnt), ngeom: n(o::M_ngeom), nsite: n(o::M_nsite), nkey: n(o::M_nkey), nsensor: n(o::M_nsensor), nsensordata: n(o::M_nsensordata) } })
        }
    }
    model_arrays! {
        qpos0: f64, M_qpos0, nq * 1;
        body_parent: i32, M_body_parentid, nbody * 1; body_weld: i32, M_body_weldid, nbody * 1;
        body_pos: f64, M_body_pos, nbody * 3; body_quat: f64, M_body_quat, nbody * 4; body_mass: f64, M_body_mass, nbody * 1; body_inertia: f64, M_body_inertia, nbody * 3;
        jnt_type: i32, M_jnt_type, njnt * 1; jnt_qadr: i32, M_jnt_qposadr, njnt * 1; jnt_dadr: i32, M_jnt_dofadr, njnt * 1;
        jnt_body: i32, M_jnt_bodyid, njnt * 1; jnt_limited: u8, M_jnt_limited, njnt * 1; jnt_range: f64, M_jnt_range, njnt * 2; jnt_axis: f64, M_jnt_axis, njnt * 3;
        geom_type: i32, M_geom_type, ngeom * 1; geom_contype: i32, M_geom_contype, ngeom * 1; geom_conaffinity: i32, M_geom_conaffinity, ngeom * 1;
        geom_body: i32, M_geom_bodyid, ngeom * 1; geom_size: f64, M_geom_size, ngeom * 3; geom_pos: f64, M_geom_pos, ngeom * 3; geom_quat: f64, M_geom_quat, ngeom * 4;
        geom_group: i32, M_geom_group, ngeom * 1; site_body: i32, M_site_bodyid, nsite * 1; site_pos: f64, M_site_pos, nsite * 3;
        act_trntype: i32, M_actuator_trntype, nu * 1; act_trnid: i32, M_actuator_trnid, nu * 2; act_ctrlrange: f64, M_actuator_ctrlrange, nu * 2;
        act_forcelimited: u8, M_actuator_forcelimited, nu * 1; act_forcerange: f64, M_actuator_forcerange, nu * 2;
        act_gain: f64, M_actuator_gainprm, nu * 10; act_bias: f64, M_actuator_biasprm, nu * 10; act_gear: f64, M_actuator_gear, nu * 6;
        sensor_type: i32, M_sensor_type, nsensor * 1; sensor_obj: i32, M_sensor_objid, nsensor * 1; sensor_adr: i32, M_sensor_adr, nsensor * 1;
    }
    pub fn name(&self, obj: i32, id: usize) -> &str {
        unsafe { let s = (api().id2name)(self.p, obj, id as c_int); if s.is_null() { "" } else { CStr::from_ptr(s).to_str().unwrap_or("") } }
    }
    /// Anahtar pozun (qpos, ctrl) değerleri.
    pub fn key(&self, k: usize) -> (&[f64], &[f64]) {
        unsafe { (&arr(self.p, o::M_key_qpos, self.nkey * self.nq)[k * self.nq..][..self.nq], &arr(self.p, o::M_key_ctrl, self.nkey * self.nu)[k * self.nu..][..self.nu]) }
    }
    /// <custom><text> öğesinin değeri; yoksa None.
    pub fn text(&self, name: &str) -> Option<String> {
        unsafe {
            let n = at::<i64>(self.p, o::M_ntext) as usize;
            let i = (0..n).find(|i| self.name(22, *i) == name)?;      // 22: mjOBJ_TEXT
            let q: *const c_char = at(self.p, o::M_text_data);
            Some(CStr::from_ptr(q.add(arr::<i32>(self.p, o::M_text_adr, n)[i] as usize)).to_string_lossy().into_owned())
        }
    }
    pub fn timestep(&self) -> f64 { unsafe { at(self.p, o::M_timestep) } }
    /// Yalnız model paylaşılmadan önce çağrılır.
    pub fn set_timestep(&mut self, dt: f64) { unsafe { *self.p.cast::<u8>().add(o::M_timestep).cast::<f64>() = dt; } }
}

#[derive(Clone, Copy, Debug)]
pub struct Contact { pub geom: [i32; 2], pub dist: f64, pub pos: [f64; 3], pub active: bool }

/// Bir yaratığın fizik durumu. Tek iş parçacığı kullanır.
pub struct Data { p: P, /** belleğin ayrıldığı model; değişmez */ m: Arc<Model> }
unsafe impl Send for Data {}
impl Drop for Data { fn drop(&mut self) { unsafe { (api().delete_data)(self.p) } } }

macro_rules! data_arrays { ($($name:ident $mut:ident: $off:ident, $n:ident * $k:expr;)*) => { $(
    pub fn $name(&self) -> &[f64] { unsafe { arr(self.p, o::$off, self.m.$n * $k) } }
    pub fn $mut(&mut self) -> &mut [f64] { unsafe { let (q, n) = (at::<*mut f64>(self.p, o::$off), self.m.$n * $k); if n == 0 || q.is_null() { &mut [] } else { std::slice::from_raw_parts_mut(q, n) } } })* } }

impl Data {
    pub fn new(m: &Arc<Model>) -> Data {
        let p = unsafe { (api().make_data)(m.p) };
        assert!(!p.is_null(), "MuJoCo veri belleği ayrılamadı");
        Data { p, m: m.clone() }
    }
    pub fn reset(&mut self) { unsafe { (api().reset_data)(self.m.p, self.p) } }
    pub fn step(&mut self) { unsafe { (api().step)(self.m.p, self.p) } }
    pub fn forward(&mut self) { unsafe { (api().forward)(self.m.p, self.p) } }
    data_arrays! {
        qpos qpos_mut: D_qpos, nq * 1; qvel qvel_mut: D_qvel, nv * 1; ctrl ctrl_mut: D_ctrl, nu * 1;
        xfrc xfrc_mut: D_xfrc_applied, nbody * 6; xpos xpos_mut: D_xpos, nbody * 3; xquat xquat_mut: D_xquat, nbody * 4;
        geom_xpos geom_xpos_mut: D_geom_xpos, ngeom * 3; site_xpos site_xpos_mut: D_site_xpos, nsite * 3;
        subtree_com subtree_com_mut: D_subtree_com, nbody * 3; act_force act_force_mut: D_actuator_force, nu * 1; sensors sensors_mut: D_sensordata, nsensordata * 1;
    }
    pub fn ncon(&self) -> usize { unsafe { at::<i32>(self.p, o::D_ncon) as usize } }
    pub fn contact(&self, i: usize) -> Contact {
        assert!(i < self.ncon(), "temas {i} yok, {} temas var", self.ncon());
        unsafe {
            let c = at::<*mut u8>(self.p, o::D_contact).add(i * o::CONTACT_SIZE) as P;
            Contact { geom: at(c, o::C_geom), dist: at(c, o::C_dist), pos: at(c, o::C_pos), active: at::<i32>(c, o::C_efc_address) >= 0 }
        }
    }
    /// Cismin dünya eksenlerinde hızı: (açısal, doğrusal), cisim çerçevesinin merkezinde.
    pub fn body_velocity(&self, body: usize) -> ([f64; 3], [f64; 3]) {
        assert!(body < self.m.nbody, "cisim {body} yok");
        let mut r = [0.0; 6];
        unsafe { (api().object_velocity)(self.m.p, self.p, 2, body as c_int, r.as_mut_ptr(), 0) }   // 2: mjOBJ_XBODY
        ([r[0], r[1], r[2]], [r[3], r[4], r[5]])
    }
    /// Durum bozuldu mu (MuJoCo ıraksayınca uyarı sayar ve kendini sıfırlar)?
    pub fn diverged(&self) -> bool { !self.qpos().iter().chain(self.qvel()).all(|x| x.is_finite() && x.abs() < 1e4) || self.bad_warnings() > 0 }
    fn bad_warnings(&self) -> i32 {
        // mjtWarning: 3 qpos, 4 qvel, 5 qacc, 6 ctrl (her biri iki int)
        unsafe { (3..7).map(|k| at::<i32>(self.p, o::D_warning + k * 8 + 4)).sum() }
    }
}
