# EVRİM: yürümeyi evrimle öğrenen yaratıklar
*[English](README.md)*

![Evrilmiş bir insan ovada yürüyor](docs/yuruyus.gif)

Aynı anda 128 yaratığın yürümeye çalıştığı 3D bir program. Her birinin ağırlığı, eklemleri ve gücü sınırlı kasları
olan bir bedeni, beyin olarak da spike'larla (kısa elektrik atımlarıyla) çalışan küçük bir sinir ağı var. İlk
beyinler rastgele ve onlara yürümeyi kimse göstermiyor: küçük rastgele değişiklikler deneniyor, iyi olanlar
tutuluyor ve yürüyüş yüzlerce nesilde ortaya çıkıyor. Yukarıdaki insan bu sonuçlardan biri; görüntü oyundan
kaydedildi ve yaklaşık gerçek hızında oynuyor.

![İlk nesil düşüyor, 622. nesil yürüyor](docs/nesiller.gif)
*Üstte yeni bir koşunun 1. nesli, altta yukarıdaki insanı veren koşunun 622. nesli. "Ayakta" sayısı düşmeyenleri
gösterir. Herkes düşünce üstteki görüntü donar. Tişört rengi aileyi belirtir.*

## Çalıştırma

[Rust](https://rustup.rs) 1.97.1 veya yenisi ve AVX destekli bir x86-64 işlemci gerekir. MuJoCo depoyla birlikte gelir.

```bash
git clone https://github.com/SelmanBoray/evrim.git
cd evrim
cargo run --release
```

İlk derleme bütün bağımlılıkları indirip derlediği için uzun sürer; sonraki açılışlar hızlıdır.

| Sistem | Ayrıca gereken | Kısayol |
|---|---|---|
| Linux | C derleyicisi (`gcc`), Vulkan sürücüsü, X11 ya da XWayland | `./evrim.sh` |
| Windows | [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) içinden "Desktop development with C++" bölümü, güncel ekran kartı sürücüsü, [Visual C++ 2015-2022 x64 çalışma kitaplığı](https://aka.ms/vs/17/release/vc_redist.x64.exe) | `EVRIM.bat` |

**Windows sürümünün yalnız tür denetimi yapıldı, hiç çalıştırılmadı.** Program Linux'ta geliştirildi ve denendi.
Kısayollar, program derlenmişse onu açar, derlenmemişse derler; kodu güncelledikten sonra `cargo run --release` kullanın.

Seçenekler `--` işaretinden sonra yazılır: `cargo run --release -- --pencere` tam ekran yerine pencere açar,
`--kalite orta` ya da `--kalite dusuk` görüntü kalitesini düşürür, `--tumlesik` tümleşik ekran kartını yeğler.

Her koşu yeni, rastgele beyinlerle başlar; resimlerdeki evrilmiş insan depoda yoktur. İlerleme `kayitlar/3d/`
klasörüne kaydedilir. Kayıttan sonra kurallar değiştiyse oyun o kaydı `...-eski-1.evrim` adıyla kenara alır ve yeni
bir koşu başlatır.

## Tuşlar

![Beş bedenli menü](docs/menu.jpg)

| Tuş | İşi |
|---|---|
| 1-5 ya da oklar, Enter | menüde: beden seç, başlat ya da sürdür |
| Tab | turbo: kalabalığı çizmeden evrim |
| R | şampiyonu tek başına izle; yine R popülasyona döner |
| D, T | şampiyonu it; engebeli zemine koy |
| B, P | beyin panosu; panelleri gizle |
| Boşluk | duraklat |
| 1-5 | hız ×0,1, ×0,25, ×0,5, ×1, ×2 |
| tık, L | yaratık seç; yeniden lideri izle |
| sürükle, tekerlek | kamerayı döndür, yakınlaştır |
| Q, F11, H | görüntü kalitesi, tam ekran, yardım |
| Esc | menüye dön; menüde çıkış |

## Nasıl çalışır

![Beyin panosu: spike'lar, çip ve kaslar](docs/beyin.jpg)
*Beyin panosu. Solda son 1,8 saniyenin bütün spike'ları, ortada bir çipin hücreleri olarak nöronlar, sağda her kasa
giden komut ve harcadığı tork. Bu şampiyonda 12 ara nöron ("Ara") susuyor.*

**Beden.** Fiziği [MuJoCo](https://mujoco.org) saniyede 240 adımla hesaplar. İnsanın ölçüleri, eklem açıklıkları ve
güç sınırlarının bir bölümü yayımlanmış ölçümlerden alındı; kaynaklar `bodies/insansi.xml` dosyasında yazılı.

**Duyular.** Beyin saniyede altmış kez gövdenin eğimini, dönüşünü, hızını ve yüksekliğini, kasla hareket eden her
eklemin açısını ve yere teması alır. Bunlar spike'a çevrilir: güçlü sinyal daha sık spike demektir.

**Beyin.** Nöronlar Intel'in araştırma çipi Loihi 1'in tamsayı kurallarına uyar: 8 bit ağırlık, 24 bit durum,
nöronlar arasında yalnız 0/1 spike, 2 ms'lik adımlar. Bir tempo nöronu, adımın saati olan 16 nöronluk bir halkayı
sürer; saatin hızını evrim belirler.

**Kaslar.** Motor nöronları altışarlı öbeklerle çalışır. Ateşleme sıklıkları bir hedef açı belirler, kas da eklemi
sınırlı torkla oraya çeker. Gövdeyi döndüren ve yana eğen kaslarda ters yöne çeken iki öbek vardır.

**Evrim.** Beyinden ya da fizikten türev almayan ve kaydedilmiş insan hareketi kullanmayan bir evrim stratejisi.
Koşu 64 rastgele aileyle başlar. Her aile rastgele değişiklikleri zıt çiftler halinde dener ve daha iyi puan alana
doğru kayar; zayıf aileler elenir. Puan ileri hızı ve düzgün adımı ödüllendirir; eğilmeyi, fazla güç harcamayı, ayak
sürümeyi ve yana kaymayı cezalandırır. Yani puan iyi adımın ne olduğunu söyler, nasıl atılacağını söylemez. Şampiyon,
evrimde kullanılmamış koşullardaki bir sınavla seçilir.

## Ne öğrendi

*Bütün sonuçlar bu bölümde durur. Kurallar hâlâ ayarlanıyor, bu yüzden sayılar değişecek.*

Evrilmiş bir insan (tohum 12, 620. nesil):

| Sınav | Sonuç |
|---|---|
| Görülmemiş koşullarda 15 saniyelik 64 deneme | %98'i sonunda ayakta |
| Hız | 1,14 m/s |
| Küçük itmelerle 180 saniye | 32 denemenin 31'inde ayakta |
| 0,6 m/s'lik tek itme | 64 denemenin 45'inde ayakta |
| Adım | saniyede 3,3 (insanda yaklaşık 2) |
| Düzgün yürüyüş bulan ayrı koşular | 6 koşunun 5'i |

Ölçümler Intel işlemcili (14 iş parçacığı kullanıldı), RTX 4070 Laptop ekran kartlı bir dizüstünde yapıldı.

| Beden | Kütle | Kas | Duyu | Nöron | Gen |
|---|---|---|---|---|---|
| İnsan | 73 kg | 21 | 72 | 167 | 1819 |
| Raptor | 50 kg | 13 | 52 | 113 | 1105 |
| Dört ayaklı | 32 kg | 17 | 59 | 137 | 1374 |
| Kanguru | 40 kg | 14 | 58 | 119 | 1266 |
| Tırtıl | 12 kg | 14 | 64 | 155 | 1723 |

Öteki dört beden için yürüyüş sonucu verilmiyor.

## Sınırlar

- Her koşu başarılı olmaz; adımlar da insanınkinden hızlıdır.
- Tek beceri yürümektir. Zıplama, takla, oturma ve ayağa kalkma henüz yok.
- Çip benzetimdir; hiçbir şey gerçek nöromorfik donanımda çalışmadı. Enerji sayıları tahmindir ve
  [Davies ve ark. 2018](https://doi.org/10.1109/MM.2018.112130359) makalesine atfedilen, makaleden doğrulanmamış
  değerlere dayanır.
- Evrim düz zeminde geçer. Engebeli zemin yalnız şampiyonu denemek içindir.

## Kod

| Yol | İçindekiler |
|---|---|
| `crates/core` | fizik, beyin, evrim, kayıtlar ve ekransız sürüm |
| `crates/app` | [Bevy](https://bevy.org) ile yazılmış 3D program |
| `crates/kontrat` | ikisinin ortak tipleri |
| `bodies` | MuJoCo dosyası olarak beş beden |

Ekransız evrim: `cargo run --release -p evrim-core -- evrim --govde insansi --nesil 200 --tohum 1`.
Testler: `cargo test --release -p evrim-core`.

**Önceki 2D sürüm** (Python) [`v1-2d`](https://github.com/SelmanBoray/evrim/tree/v1-2d) etiketinde duruyor.

## Teşekkür ve lisanslar

- [MuJoCo](https://github.com/google-deepmind/mujoco) 4.2.0, Apache-2.0
- [MakeHuman](https://github.com/makehumancommunity/makehuman) ağı, derisi, saçı ve giysileri, CC0 1.0
- [Barlow](https://github.com/jpt/barlow) yazı tipleri, SIL Open Font License 1.1
- [cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT) 2D sürüme, onun üzerinden de bu sürüme esin verdi; kod alınmadı
- Nöron kuralları: Davies ve arkadaşlarının anlattığı Intel Loihi 1; güncelleme sırası Lava ve Brian2Loihi'den

Ayrıntılar ve lisans metinleri: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Projenin kendi kodu için `Cargo.toml`
MIT lisansını yazıyor; lisans dosyası henüz eklenmedi.
