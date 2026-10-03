# EVRİM — yürümeyi kendi kendine öğrenen yaratıklar

Genetik algoritma + sinir ağı beyin + gerçek 2B fizik. Kimse bu yaratıklara yürümeyi öğretmez:
96 rastgele beyinle başlarlar, en uzağa gidenler hayatta kalıp çoğalır ve birkaç düzine nesil
sonra yürüyüş, tırıs, koşu kendiliğinden ortaya çıkar.

![Menü](docs/menu.png)
![İzleme ekranı](docs/izleme.png)

*İnsansı şampiyon, 82. nesil — sırayla adım atan, dik yürüyüş (hiçbir yürüme kuralı kodlanmadı):*
![İnsansı yürüyüş](docs/insansi-yuruyus.png)

## Gövdeler

| Gövde | Eklem | Evrimin bulduğu |
|---|---|---|
| İnsansı | 6 | iki bacakla sıralı adım |
| Raptor | 9 | kuyruk havada, yatay gövdeyle koşu |
| Dört Ayaklı | 8 | çapraz bacaklı tırıs |
| Kanguru | 4 | kuyruğu 5. uzuv gibi kullanma (gerçek kanguruların yavaş hareketi) |
| Tırtıl | 5 | dalgalanarak sürünme |

## Nasıl çalışır

- **Fizik:** [pymunk](https://www.pymunk.org/) (Chipmunk2D). Uzuvlar kütleli kapsüller; eklemlerin açı
  sınırları ve tork (kas gücü) limitleri var. Kontrol 60 Hz, fizik 180 Hz.
- **Beyin:** girdi → 20 gizli nöron (tanh) → her eklem için hedef açı. Girdiler: eklem açıları ve
  hızları, gövde eğimi/hızı/yüksekliği, ayak temasları ve frekansı evrimleşen bir iç ritim.
- **Evrim:** 96 birey, turnuva seçimi, 3 elit, nöron bloklu çaprazlama, Gauss mutasyonu.
  Uygunluk = 15 saniyede gidilen mesafe. Gövdesi yere değen ya da çöken "düşer".
- **Soylar:** her kurucu bir soyadı ve renk alır; hangi ailenin popülasyonu ele geçirdiği görünür.
- **Turbo:** nesiller tüm CPU çekirdeklerinde paralel değerlendirilir (saniyede 1–3 nesil).
- Şampiyon tekrarı deterministiktir: kayıtlı rekoru bit düzeyinde yeniden üretir.

## Kurulum

Python 3.12 ile:

```bash
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python -m evrim
```

Windows'ta kurulumdan sonra `EVRIM.bat` ile de açılır. Tam ekran 1920×1080 başlar;
`EVRIM_PENCERE=1` ortam değişkeniyle pencerede başlatılabilir.

Ekransız ölçüm: `python -m evrim.headless insansi 80`

## Kontroller

| Tuş | İşlev |
|---|---|
| SPACE | duraklat |
| TAB | izleme ↔ turbo |
| 1–5 | hız (×1, ×2, ×4, ×8, sınırsız) |
| T | düz / engebeli arazi |
| R | tüm zamanların şampiyonunu tekrar oynat |
| tık / sürükle / tekerlek | yaratık seç / kamera / yakınlaş |
| H | yardım |
| F11 | tam ekran ↔ pencere |
| ESC | menüye dön (otomatik kaydeder) |

İlerleme `kayitlar/` klasörüne kaydedilir; menüde sol tık devam eder, sağ tık sıfırdan başlatır.
