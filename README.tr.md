# EVRİM: yürümeyi kendi kendine öğrenen yaratıklar
*[English](README.md)*

Kimse bu yaratıklara yürümeyi öğretmez. Her biri rastgele kurulmuş bir sinir ağı beyinle
ve gerçek fizikten bir gövdeyle başlar: kütleli kapsül uzuvlar, açı sınırlı eklemler, gücü
sınırlı kaslar. 15 saniyede en uzağa gidenler beyinlerini sonraki nesle aktarır, gerisi
silinir. Birkaç düzine nesil sonra yürüyüş, tırıs ve sürünme kendiliğinden ortaya çıkar.

Python, genetik algoritma, küçük bir sinir ağı ve [pymunk](https://www.pymunk.org/)
(Chipmunk2D) fizik motoru; makine öğrenmesi kütüphanesi ve elle yazılmış yürüyüş yok.

![15 saniyede 26 metre yürüyen evrimleşmiş insansı](docs/yuruyus.gif)
*Oyunun ekran kaydı, piste kırpılmış: bir insansı koşusunun tüm zamanların şampiyonu
(123. nesilde evrimleşti) R tuşuyla tekrar oynatılıyor; başlangıç çizgisinden 26.3 m'lik
rekor bayrağına kadar. Kodda adım atmayı tarif eden hiçbir şey yok.*

![Bir kanguru koşusunda izleme ekranı](docs/izleme.png)
*İzleme ekranı, bir kanguru koşusunun 35. nesli: bütün popülasyon yan yana koşar; sağ
panelde ilerleme grafiği, seçili yaratığın canlı beyni, liderler ve dönüm noktası kroniği.*

## Çalıştırma

Python 3.12 ile, Windows'ta:

```bash
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python -m evrim
```

Kurulumdan sonra `EVRIM.bat` ile çift tıklayarak açılır. macOS ya da Linux'ta aynı
komutlarda `.venv/bin/python` kullanılır; bağımlılıklar (numpy, pygame-ce, pymunk) çok
platformludur ama proje Windows'ta geliştirilip denendi.

Oyun 1920×1080 mantıksal çözünürlükte tam ekran açılır. `EVRIM_PENCERE=1` ortam
değişkeniyle 1600×900 pencerede başlar; F11 her an geçiş yapar.

Menüde bir gövde seç (sol tık ya da 1–5 kayıtlı koşuya devam eder, sağ tık sıfırdan
başlatır). İlerleme `kayitlar/` klasörüne kaydedilir: izleme modunda her nesilden sonra,
turbo modunda 10 nesilde bir, menüye dönünce ve çıkışta.

**Ekransız**, ölçüm için:

```bash
.venv\Scripts\python -m evrim.headless insansi 80          # gövde, nesil sayısı
.venv\Scripts\python -m evrim.headless dortayakli 50 --rough
```

Gövde anahtarları: `insansi`, `raptor`, `dortayakli`, `kanguru`, `tirtil`. Her nesil için
en iyi ve ortalama mesafeyi, ayakta kalanları ve yaşayan soy sayısını yazar; kayıt dosyası
yazmaz.

## Beş gövde

![Beş gövde planıyla menü](docs/menu.png)
*Menü. Kartlardaki ilerleme satırları yazarın kayıtlı koşularından.*

| Gövde | Eklem | Beyin girdisi | Genom boyu | Gördüğümüz evrim |
|---|---|---|---|---|
| İnsansı | 6 | 22 | 587 | iki bacakla sıralı adım |
| Raptor | 9 | 28 | 770 | kuyruk havada, yatay gövdeyle koşu |
| Dört Ayaklı | 8 | 28 | 749 | çapraz bacaklı tırıs |
| Kanguru | 4 | 18 | 465 | kuyruğu 5. uzuv gibi kullanma (gerçek kanguruların yavaş hareketi gibi) |
| Tırtıl | 5 | 24 | 606 | dalgalanarak sürünme |

Son sütun yazarın koşularında ortaya çıkanlardır, garanti değildir: her koşu farklı
rastgele beyinlerle başlar ve başka (bazen daha tuhaf) bir hareket yolu bulabilir.

## Nasıl çalışır

**Fizik.** Her uzuv kendi kütlesi olan bir kapsüldür (yarıçaplı doğru parçası); ekranda
gördüğün şey çarpışan şeyin kendisidir. Eklemlerin açı sınırları ve tork sınırı (kas gücü;
örneğin insansı kalçasında 220 N·m, tırtıl halkaları arasında 8 N·m) vardır. Beyin 60 Hz,
fizik 180 Hz çalışır (3 alt adım). Her yaratık kendi pymunk uzayındadır; birbirlerine
çarpmazlar ve çarpışma testleri popülasyonla karesel büyümez.

**Beyin.** Tam bağlı bir ağ: girdiler → 20 gizli nöron (tanh) → her eklem için bir çıktı
(tanh). Girdiler: eklem açıları ve açısal hızları, altı gövde değeri (sinüs ve kosinüs
olarak eğim, dönüş hızı, yatay ve dikey hız, yükseklik), her ayağın zemin teması ve
frekansı (0.4–3.0 Hz) kendisi bir gen olan sinüs/kosinüs iç ritmi. Her çıktı bir hedef
açıdır: 0 başlangıç pozu, ±1 eklem sınırları. Bir servo eklemi tork ve hız sınırları
içinde bu hedefe götürür.

**Evrim.**

| | |
|---|---|
| Popülasyon | 96 |
| Seçim | 3'lü turnuva; iki kazanandan daha iyi olan ana ebeveyn |
| Elitizm | en iyi 3 birey değişmeden geçer |
| Çaprazlama | 0.75 olasılıkla, bütün nöronlar üzerinde tekdüze (nöronun gelen ağırlıkları ve eşiği birlikte taşınır) |
| Mutasyon | genlerin %6'sına Gauss gürültüsü (σ = 0.2); %0.3'üne büyük sıçrama (σ = 1.0) |
| Uygunluk | 15 saniyede ileri gidilen mesafe (gövde; tırtılda orta halka) |

Gövdesi yere değen ya da gövdeye özgü bir yüksekliğin altına çöken yaratık "düşer" (bu,
iki ayaklıların sürünmeyi öğrenmesini engeller). Düşen yaratık donar ve o ana kadar gittiği
mesafeyi korur. Tırtıl düşemez.

**Soylar.** 96 kurucunun her biri bir soyadı ve renk alır. Çocuk, daha iyi ebeveyninin
soyadını küçük bir renk kaymasıyla taşır; alttaki çubuk hangi ailenin popülasyonu ele
geçirdiğini gösterir, bazen tek bir aile kalana kadar.

**Turbo.** Her nesli gerçek zamanlı izlemek yavaştır; TAB değerlendirmeyi bir süreç
havuzuna (çekirdek sayısının bir eksiği kadar işçi) taşır ve nesiller çizim olmadan
hesaplanır. Bu arada ekranda bir önceki neslin en iyi 6'sı tekrar oynar, HUD saniyedeki
nesil hızını gösterir.

**Engebeli arazi.** T sonraki nesilleri rastgele dalgalardan kurulan engebeli zemine
geçirir. Arazi nesil numarasıyla tohumlanır; aynı nesildeki bütün yaratıklar aynı zeminde
yarışır. R tüm zamanların şampiyonunun genomunu rekoru kırdığı arazide tekrar oynatır.

## Kontroller

| Tuş | İşlev |
|---|---|
| SPACE | duraklat |
| TAB | izleme ↔ turbo |
| 1–5, + / − | hız (×1, ×2, ×4, ×8, sınırsız) |
| T | düz / engebeli arazi (sonraki nesilden itibaren) |
| R | tüm zamanların şampiyonunu tekrar oynat |
| tık / sürükle / tekerlek | yaratık seç / kamera / yakınlaş |
| C | kamera yeniden lideri takip eder |
| S | hemen kaydet |
| H | yardım |
| F11 | tam ekran ↔ pencere |
| ESC | menüye dön (otomatik kaydeder) |

## Kod turu

`evrim/` içinde yaklaşık 2.300 satır:

| Dosya | İçerik |
|---|---|
| `bodies.py` | beş gövde planı: uzuvlar, kütleler, eklemler, sınırlar, torklar |
| `sim.py` | fizik dünyası, algılayıcılar, servolar, düşme ve uygunluk |
| `brain.py` | genom düzeni ve toplu sinir ağı (numpy) |
| `genetics.py` | genetik algoritma, soylar ve kayıt dosyaları |
| `parallel.py` | turbo modunun süreç havuzu |
| `headless.py` | ekransız evrim |
| `app.py`, `hud.py`, `render.py`, `ui.py` | menü, izleme ekranı, paneller ve çizim |

## Sınırlar

- Yalnız 2B ve uygunluk yalnız mesafe: verimliliği ya da doğal görünümü ödüllendiren bir
  şey yok, evrim işe yarayan tuhaf yürüyüşleri rahatça korur.
- Sonuçlar koşudan koşuya değişir; oyunda sabit tohum yok.
- Otomatik test yok. Windows ve 1080p ekran düşünülerek geliştirildi.
