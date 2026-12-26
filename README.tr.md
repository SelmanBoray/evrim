# EVRİM: yürümeyi kendi kendine öğrenen yaratıklar
*[English](README.md)*

Kimse bu yaratıklara yürümeyi öğretmez. Her biri rastgele kurulmuş bir **atımlı sinir ağı**
(spiking neural network) beyinle ve gerçek fizikten bir gövdeyle başlar: kütleli kapsül
uzuvlar, açı sınırlı eklemler, gücü sınırlı kaslar. Beyin, Intel'in Loihi 1 nöromorfik
çipinin kurallarıyla çalışır: tamsayı nöronlar, 8 bitlik ağırlıklar ve nöronlar arasında
yalnız 0/1 atımlar. **Bu bir benzetimdir; gerçek nöromorfik donanımda hiç
çalıştırılmadı.** Her yaratığın 15 saniyesi vardır. Ebeveynler puana göre seçilir: gidilen
mesafe eksi küçük bir atım bedeli; insansıda nasıl yürüdüğü de puana girer. Seçilmeyen beyinler silinir. Birkaç düzine nesil sonra
yürüme ve sürünme yolları kendiliğinden ortaya çıkar. (Oyunun ekranında atım, İngilizce
adıyla "spike" diye geçer.)

Python, genetik algoritma, numpy ile yazılmış bir çip benzetimi ve
[pymunk](https://www.pymunk.org/) (Chipmunk2D) fizik motoru; makine öğrenmesi
kütüphanesi, gradyan ve elle yazılmış yürüyüş yok.

![Atımları akarken yürüyen evrimleşmiş insan](docs/yuruyus.gif)
*Oyundan gerçek zamanlı kayıt: atımlı beyniyle insansı şampiyon (148. nesil, 15 saniyede 18.4 m, dış
destek yok). Alttaki şerit beynindeki her atımı çıktığı anda gösterir: üstte algılar, altta motor
nöronları. Sağda aynı beyin çip olarak çizilir ve hücreler attıkça parlar.*

![Bir insansı koşusunda izleme ekranı](docs/izleme.png)
*İzleme ekranı, bir insansı koşusunun 241. nesli: bütün popülasyon yan yana koşar. Altta liderin ya
da tıkladığın yaratığın canlı atımları ve ayak temasları; sağda ilerleme grafiği, çip olarak beyni,
liderler ve dönüm noktalarının kroniği.*

## Çalıştırma

Python 3.12 ya da daha yenisi gerekir. Windows'ta:

```bash
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python -m evrim
```

Kurulumdan sonra `EVRIM.bat` ile çift tıklayarak açılır. macOS ya da Linux'ta aynı
komutlarda `.venv/bin/python` kullanılır. Proje Windows'ta başladı; bu sürümün testleri
Linux'ta, Python 3.14 ile çalıştırıldı.

Oyun 1920×1080 mantıksal çözünürlükte tam ekran açılır. `EVRIM_PENCERE=1` ortam
değişkeniyle 1600×900 pencerede başlar; F11 her an geçiş yapar.

Menüde bir gövde seç (sol tık ya da 1–5 kayıtlı koşuya devam eder, sağ tık sıfırdan
başlatır ve kayıtlı koşunun yerine geçer). Fare bir kartın üzerindeyken kayıtlı şampiyonu canlı
atımlarıyla yürür. İlerleme `kayitlar/snn/<gövde>.npz` dosyasına kaydedilir: izleme modunda her
nesilden sonra, turbo modunda 10 nesilde bir, menüye dönünce ve çıkışta.

Şampiyon, koşusunu ancak evrildiği kurallarla yineler. Bu yüzden her kayıt; beyin, fizik, gövde
ve görev kurallarından hesaplanan bir kimlik taşır. Kurallar değiştiyse ya da dosya tam okunamıyorsa
oyun o kaydı sürdürmez: adını `<gövde>-eski-1.npz` yapar, bunu ekranda söyler ve yeni bir koşu başlatır.

**Ekransız**, ölçüm için:

```bash
.venv\Scripts\python -m evrim.headless insansi 80          # gövde, nesil sayısı
.venv\Scripts\python -m evrim.headless dortayakli 50 --rough --tohum 7
```

Gövde anahtarları: `insansi`, `raptor`, `dortayakli`, `kanguru`, `tirtil`. Her nesil için
en iyi ve ortalama mesafeyi, ayakta kalanları, ortalama atım sıklığını, atım bedelini ve
yaşayan soy sayısını; sonunda şampiyonun atım, sinaps işlemi ve enerji hesabını yazar.
Kayıt dosyası yazmaz. `--tohum` koşuyu yinelenebilir kılar, `--isci` süreç sayısını sınırlar.

**Hazır şampiyonlar:** `sampiyonlar/` klasöründe her gövdeden bir şampiyon ve insansının koşusundan,
ilk nesilden sonuncusuna, beş aşama vardır. Aşağıdaki komut onları yeniden koşturur, her birinin
mesafesini son basamağına kadar yinelediğini denetler ve başka programlarda kullanılsın diye
hareketlerini, gövde ölçülerini, tamsayı ağlarını ve beynin sınama verisini `.npz` olarak yazar:

```bash
.venv\Scripts\python -m evrim.export cikti
```

Alanlar [sampiyonlar/README.md](sampiyonlar/README.md) dosyasında (İngilizce) anlatılır.

**Testler:** `.venv\Scripts\python -m unittest`

## Beş gövde

![Beş gövde planıyla menü](docs/menu.png)
*Menü; kayıtlar, `sampiyonlar/` klasöründeki şampiyonların çıktığı koşular. Her kart sıradaki nesli ve
koşunun şampiyonunu ya da rekorunu yazar. Fare insansının üzerinde olduğu için şampiyonu yürüyor,
atımları altta akıyor.*

| Gövde | Eklem | Atım girişi | Nöron | Genom boyu |
|---|---|---|---|---|
| İnsansı | 11 + 3 yaylı | 64 | 40 | 1119 |
| Raptor | 9 | 48 | 38 | 848 |
| Dört Ayaklı | 8 | 46 | 37 | 779 |
| Kanguru | 4 | 28 | 33 | 941 |
| Tırtıl | 5 | 36 | 34 | 1142 |

İnsansı 1.75 m ve 73 kg'dır; uzuv boyları, kütleleri, eklem açıları ve kas güçleri yayımlanmış tipik
insan değerlerine uyar (eserlerin adları `bodies.py` içinde), ancak yayınlarla tek tek
karşılaştırılmadı. Beyni bel, kalça, diz, bilek, omuz ve dirsekleri yönetir; boyun ve ayak
parmakları kassız yaylardır.

Kanguru ve tırtılın sağ-sol eşi yoktur; beyinleri aynalanamaz, genomları bu yüzden daha
uzundur. Her koşu farklı rastgele beyinlerle başlar ve başka (bazen daha tuhaf) bir hareket
yolu bulabilir.

**İnsansı, ölçülen.** Ayrı tohumlarla altı koşu (201-206), 200'er nesil, düz zemin; desteksiz yürüyen
şampiyonlar:

| Tohum | 201 | 202 | 203 | 204 | 205 | 206 |
|---|---|---|---|---|---|---|
| Mesafe (m) | 15.9 | 18.4 | 20.0 | 10.0 | 20.4 | 19.3 |
| Ayakta (s, 15 üzerinden) | 15 | 15 | 15 | 7.4 | 12.1 | 13.4 |

Altısı da bacaklarını sırayla atar ve dizlerini büker; altısından üçü 15 saniyenin tamamında ayakta
kalır. Kollar hâlâ doğal görünmüyor. Depodaki şampiyon 202 tohumununkidir. Sağlam bir yürüyüş değildir;
bkz. [Sınırlar](#sınırlar). İlk nesilleri, giderek azalan bir denge desteği tutar (bkz. Evrim).

**Hayvanlar, ölçülen.** Gövde başına 40 nesil, altı tohum, düz zemin; koşu başına ulaşılan en uzun
mesafenin tohum ortalaması ve standart sapması, metre. "Tanh" projenin eski, atımsız beynidir; aynı
gövde, tohum ve nesil sayısıyla ölçüldü. İnsansı bu tabloda yok: eski, daha yalın bir gövdeyle ve
yalnız mesafe puanıyla ölçülmüştü; o sayılar yukarıdakilerle karşılaştırılamaz.

| Gövde | Atımlı, en iyi | Tanh, en iyi | Atımlı, nesil ort. | Tanh, nesil ort. | Atım | Enerji tahmini |
|---|---|---|---|---|---|---|
| Raptor | **33.4** ± 13.1 | 22.9 ± 3.0 | 15.5 | 4.6 | 20.2 Hz | 2.1 µW |
| Dört Ayaklı | **47.0** ± 5.0 | 30.3 ± 6.8 | 31.3 | 10.0 | 18.7 Hz | 2.0 µW |
| Kanguru | 29.1 ± 6.0 | **35.7** ± 8.7 | 12.0 | 8.2 | 11.7 Hz | 1.6 µW |
| Tırtıl | 12.8 ± 4.8 | 11.3 ± 2.4 | 9.5 | 7.2 | 13.9 Hz | 1.8 µW |

Nesil ortalaması 40. neslin 96 yaratığıdır; atım (gizli ve motor nöronlarının ortalaması)
ve enerji şampiyonlarındır. Dört ayaklıda fark açık. Raptorda ortalama yüksek ama tohumlar
çok dağınık (19-49 m); kanguru ve tırtıldaki farklar bu tohum sayısıyla kesin değil.

`sampiyonlar/` klasöründeki hayvanlar 60 nesillik daha uzun koşulardan, gövde başına iki koşunun
iyisinden gelir: raptor 57.5 m (14.7. saniyede düşer), dört ayaklı 49.6 m, kanguru 33.3 m, tırtıl 11.4 m.

Karşılaştırma yalnız "atım mı, tanh mı" sorusunu ölçmez: atımlı beyin aynalı genom, seyrek
bağlantı ve uyarlanan mutasyon da getirir. Atımlı beynin daha önceki bir ayarında (25 nesil, üç
tohum) ayna kapatılınca dört ayaklı 41.8 m yerine 28.6 m, raptor 19.9 m yerine 17.5 m gitti.

Denetim, tablodaki hayvanlar: algı atımları kesilince ayaklı şampiyonlar 0.2-6 m'de, tırtıl olduğu
yerde kalır; tempo nöronu susturulunca raptor ve kanguru ortalama 1 m, dört ayaklı ve tırtıl 5 m gider.
Depodaki beş şampiyonla, birer koşu: algısız insansı 0.6 saniyede düşer, dört ayaklı yine 16.1 m,
ötekiler 1-6 m gider; tempo nöronu olmadan hiçbiri 1.3 m'yi geçemez. Yani hem algılar hem çip içi ritim
gerçekten kullanılıyor.

## Nasıl çalışır

**Fizik.** Hayvanların her uzvu kendi kütlesi olan bir kapsüldür (yarıçaplı doğru parçası); ekranda
gördüğün şey çarpışan şeydir. İnsansının uzuvları konik kapsüllerdir; giysisi, saçı, burnu ve boynu
yalnız çizilir ve çarpışan şekilden en çok 1-2 cm taşar. Eklemlerin açı sınırları ve tork sınırı (kas
gücü; örneğin tırtıl halkaları arasında 8 N·m) vardır. İnsansının kasları yöne göre değişir (kalça
uyluğu öne 150, arkaya 260 N·m ile çeker), hızlı kısaldıkça zayıflar ve komuta 70 ms gecikmeyle uyar.
Beyin 60 Hz,
fizik 180 Hz çalışır (3 alt adım). Her yaratık kendi pymunk uzayındadır; birbirlerine
çarpmazlar ve çarpışma testleri popülasyonla karesel büyümez.

**Beyin.** Loihi 1'in sızıntılı topla-ve-ateşle nöronu, tamsayı aritmetiğiyle:

```
u ← u·(4096-δu)/4096 + Σ J·atım             akım, işaretli 24 bit
v ← v·(4096-δv)/4096 + u + öngerilim        zar, işaretli 24 bit
v > eşik  →  atım, v = 0, dinlenme
```

Kalan değer sıfıra yuvarlanır, bir tikte çıkan atım hedefe sonraki tikte ulaşır. Ağırlıklar
işaretli 8 bittir; çipin karışık işaretli sinapsındaki gibi mantis = 2w ve yük
J = mantis·2^(6+e), e öbekte ortak. Bir tik 2 ms, kontrol adımı (60 Hz) başına 8-9 tik.
Loihi'de tik süresi değişkendir; 2 ms bizim seçimimizdir.

```
algılar ─kodlayıcı→ atım girişleri ─┬→ 12 ara nöron (yinelemeli) ─┬→ motor nöronları ─çözücü→ hedef açılar
                          tempo → 16'lı halka ────────────────────┘   (eklem başına 1)
```

- *Algılar atım olur.* Eklem açısı ve hızı, gövdenin eğimi, dönüşü, iki yönde hızı ve
  yüksekliği artı ve eksi yön için ayrı girişlere ayrılır; ayrıca zemin temasları vardır.
  Büyüklük atım sıklığıdır (en çok 250 Hz).
- *Ritim çipin içinde doğar.* Beyne sinüs verilmez. Tempo nöronu sabit bir öngerilim
  akımıyla dolup atar; her atımı 16 nöronluk halkada bir jetonu ilerletir. 16 atım bir
  adım döngüsüdür. Öngerilim bir gendir (0.4-4 Hz); algılar tempoya da bağlanıp ritmi
  hızlandırabilir ya da durdurabilir. Halkanın kendi bağlantıları sabittir, halkadan ara ve
  motor nöronlara giden bütün ağırlıklar evrimleşir.
- *Atımlar kas komutu olur.* Motor nöronu dinlenmede 62.5 Hz atar; bu 0 komutu, yani doğuş
  pozudur. Susma -1, iki katı +1, yani eklem sınırlarıdır. Atımlar ~24 ms'lik bir alçak
  geçiren izle açıya çevrilir, servo eklemi tork ve hız sınırı içinde oraya götürür.

Kodlayıcı, çözücü ve servo çipin dışındadır. Öğrenme (STDP), sinaps gecikmesi, dal bölmeleri
ve gürültü kullanılmaz. Beyin 1024 nöronluk tek çekirdeğe sığar; 96 beyinlik popülasyon
çekirdek başına bir beyinle 128 çekirdekli tek çipe sığardı.

**Atım ve enerji hesabı.** Her atım sayılır; ulaştığı her sinaps da atım oraya varınca, yani
çıkışından bir tik sonra sayılır. Enerji kabaca sinaps işlemi başına 23.6 pJ ve nöron güncellemesi başına 81 pJ ile hesaplanır.
Kaynak olarak Davies ve ark. 2018 gösterilir (IEEE Micro,
[doi 10.1109/MM.2018.112130359](https://doi.org/10.1109/MM.2018.112130359)), ama bu
rakamlar makalenin kendisinden doğrulanmadı. Sonuç bir tahmindir: sızıntı akımı, gömülü
işlemciler, kodlayıcı ve giriş/çıkış dahil değildir; her nöron her tikte etkin sayılır.

**Evrim.** Aşağıdaki tablo dört hayvan içindir, insansının farkları altındadır. Genler doğrudan çipin tamsayılarıdır: ağırlıklar ve öngerilimler.

| | |
|---|---|
| Popülasyon | 96 |
| Başlangıç | seyrek rastgele beyinler; beyin başına bir kazanç, sakinden taşkına çeşitlilik verir |
| Ayna | sağ-sol eşi olan gövdelerde genom beynin yarısıdır; öteki yarı aynasıdır ve halkanın yarım devir ilerisini dinler |
| Seçim | puana göre 3'lü turnuva; iki kazanandan daha iyi olan ana ebeveyn |
| Elitizm | en yüksek puanlı 3 birey değişmeden geçer |
| Çaprazlama | 0.75 olasılıkla, bütün nöronlar üzerinde tekdüze (gelen ağırlıklar ve öngerilim birlikte taşınır) |
| Mutasyon | var olan genlerin %3'üne Gauss adımı, %0.3'üne büyük sıçrama; olmayan sinapsların %1'i doğar, olanların %0.5'i budanır; adım büyüklüğü soyla taşınır ve kendisi de evrimleşir |
| Puan | 15 saniyede ileri gidilen mesafe eksi atım bedeli (gizli ve motor nöronlarının ortalama Hz'i başına 0.01 m) |

Atım sıklığı yalnız yaşanan tiklerin ortalamasıdır; düştükten sonraki sessizlik yaratığı
ucuzlatmaz. Düşmek yine de bedeli değiştirebilir: ileride daha çok atacak bir beyin erken düşerse
daha az öder. Ekrandaki metreler bedelsiz mesafedir ve hayvanlarda rekor en uzağa gidenindir; biraz daha kısa
ama daha sessiz bir koşu yine de daha iyi bir ebeveyn olabilir.

**İnsansının görevi mesafe değil, yürümektir.** Hareket, örnek ya da zamanlama verilmez; ama puan
metreden fazlasını ister (`sim.py` içinde `Walk`):

| | |
|---|---|
| Kazanç | dik ve adımla gidilen metre, artı ayakta geçen saniye başına 0.1 m. Gidilen yol, geride kalan ayak bileği 10 cm daha yüksekte olarak ötekini geçip 30 cm öne basınca tam sayılır; azı oranla, adımsız gidilen yolun yalnız onda biri sayılır. 10°'den fazla eğilmek kazancı azaltır, 1.6 m/s'den hızlısı sayılmaz |
| Masraf | bütün eklemlerin zorlanması, omuz ve dirseklerin zorlanması, eklem sınırına yaslanmak |
| Puan | kazanç² / (kazanç + masraf), eksi aynı atım bedeli |
| Şampiyon | en uzağa giden değil, en yüksek puanlı; bu yüzden ekranda "rekor" değil "şampiyon" yazar, yanında gerçekten gittiği metre durur. Desteksiz bir yürüyüş, destekli olanı her zaman geçer |
| Destek | leğeni dik tutmaya yardım eden bir yay. En az 10 yaratığın 3 ve üstü puan aldığı her nesilde yüzde 4 puan azalır, geri gelmez |
| İtmeler | yaşam başına 4 küçük itme (en çok 0.1 m/s), aynı nesilde herkese aynı |
| Seçim | tam destekte 3'lü turnuva, desteksizken 7'liye çıkar; puanın %30'u ebeveynden devralınır |
| Elitizm | 3'ten 8'e çıkar |
| Çaprazlama | 0.75'ten 0.2'ye iner |
| Mutasyon | yukarıdaki değişikliklerin tam destekte yarısı, desteksizken onda biri kalır |
| Adalar | 60. nesle kadar popülasyon, her birinin kendi elitleri olan 4 ayrı gruptur |

Gövdesi yere değen ya da gövdeye özgü bir yüksekliğin altına çöken hayvan "düşer" (bu,
iki ayaklıların sürünmeyi öğrenmesini engeller). İnsansı; başı, göğsü, leğeni ya da önkolu yere
değince, 60°'den fazla eğilince ya da leğeni 0.70 m'nin altına inince düşer. Düşen yaratık donar ve o ana kadar gittiği
mesafeyi korur. Tırtıl düşemez.

**Soylar.** 96 kurucunun her biri bir soyadı ve renk alır. Çocuk, puanı daha yüksek ebeveyninin
soyadını küçük bir renk kaymasıyla taşır; liderlerin altındaki çubuk hangi ailenin popülasyonu ele
geçirdiğini gösterir, bazen tek bir aile kalana kadar.

**Turbo.** Her nesli gerçek zamanlı izlemek yavaştır; TAB değerlendirmeyi bir süreç
havuzuna (çekirdek sayısının bir eksiği kadar işçi) taşır ve nesiller çizim olmadan
hesaplanır. Bu arada ekranda bir önceki neslin en iyi 6'sı tekrar oynar, HUD saniyedeki
nesil hızını gösterir.

**Engebeli arazi.** T sonraki nesilleri rastgele dalgalardan kurulan engebeli zemine
geçirir. Arazi nesil numarasıyla tohumlanır; aynı nesildeki bütün yaratıklar aynı zeminde
yarışır. R tüm zamanların şampiyonunun genomunu şampiyon olduğu arazide tekrar oynatır.

## Kontroller

| Tuş | İşlev |
|---|---|
| SPACE | duraklat |
| TAB | izleme ↔ turbo |
| 1–5, + / − | hız (×1, ×2, ×4, ×8, sınırsız) |
| Y | ağır çekim (×0.25), atımları tek tek izlemek için; yeniden Y ya da 1–5 çıkarır |
| T | düz / engebeli arazi (sonraki nesilden itibaren) |
| R | tüm zamanların şampiyonunu tekrar oynat |
| tık / sürükle / tekerlek | yaratık seç / kamera / yakınlaş |
| C | kamera yeniden lideri takip eder |
| S | hemen kaydet |
| H | yardım |
| F11 | tam ekran ↔ pencere |
| ESC | menüye dön (otomatik kaydeder) |

## Kod turu

`evrim/` içinde:

| Dosya | İçerik |
|---|---|
| `bodies.py` | beş gövde planı: uzuvlar, kütleler, eklemler, sınırlar, torklar |
| `sim.py` | fizik dünyası, algılayıcılar, servolar, düşme ve puanı belirleyen görevler |
| `brain.py` | çip kuralları, genom düzeni, mutasyon ve toplu atımlı ağ (numpy) |
| `genetics.py` | genetik algoritma, soylar ve kayıt dosyaları |
| `rules.py` | kaydı, evrildiği kurallara bağlayan kimlik |
| `parallel.py` | turbo modunun süreç havuzu |
| `headless.py` | ekransız evrim |
| `export.py` | `sampiyonlar/` klasöründekileri denetler, hareketlerini ve beyinlerini dışa aktarır |
| `app.py` | menü, izleme ekranı, turbo modu, şampiyon tekrarı ve tuşlar |
| `chip_tape.py` | her atımın ve ayak temasının kaydı, nöronların adıma kilitlenmesi |
| `chip_raster.py` | spike akışı kartı ve adım kilidi göstergesi |
| `chip_die.py` | çip kartı: nöronlar, teller, sayaçlar |
| `hud.py`, `render.py`, `ui.py` | öteki kartlar, çizim ve ekran ölçeği |

`tests/` çip kurallarını tek tek nöron işleyen yalın bir başvuru koduyla, tekrarların bit bit aynı
olduğunu, evrimi, kayıtları ve ekrandaki atımların benzetimdekiler olduğunu sınar.

## Sınırlar

- Benzetim, gerçek donanım değil: ağ çipin sayı biçimlerine ve denklemlerine uyar ama bir
  çipe derlenip denenmedi.
- Yalnız 2B. Hayvanlarda puan mesafe eksi küçük bir atım bedelidir; doğal görünümü ödüllendiren bir
  şey yok, evrim işe yarayan tuhaf yürüyüşleri rahatça korur. İnsansıdan sırayla adım, dik gövde ve az
  zorlanma istenir, ama kolları yine de tuhaf hareket ediyor.
- Her yaşam tıpatıp aynı duruştan başlar ve insansı şampiyon buna bağımlıdır. Başlangıçta fazladan
  0.02-0.30 m/s hız verilince 15 koşunun yalnız 4'ünde 15 saniye ayakta kaldı; çoğunda 3 saniye içinde
  düştü. Olağan başlangıçla ise altı şampiyondan 8 başka itme dizisine de dayanan tek şampiyondur.
- Adım, ayaklar birbirini geçerken gövdeyi öteki ayağın taşıyıp taşımadığına bakılmadan sayılır; ayak
  değiştirerek sıçramak da adım puanı kazanabilir.
- Sonuçlar koşudan koşuya değişir; oyunda sabit tohum yok (ekransız kipte verilebilir).
- Bir benzetim adımı, eski tanh beyninin kabaca iki katı işlemci zamanı ister (eski
  gövdelerle ölçülen: 1.5-2.5 kat).
- Eski tanh beyinli kayıtlar (`kayitlar/*.npz`) bu sürümde açılmaz; oyun o dosyalara dokunmaz.
- 1080p ekran düşünülerek tasarlandı.

## Teşekkür

[cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT) örnek alındı. Oradan
uyarlanan fikirler: puandaki atım bedeli, soyla taşınan ve kendini uyarlayan mutasyon adımı,
doğuşta beyin başına rastgele kazanç, atımların alçak geçiren bir "kas" izine dönüşmesi ve
sağ-sol aynalı ağırlıklar. Kod alınmadı.
