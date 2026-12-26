MuJoCo 4.2.0 paylaşımlı kitaplıkları (Apache 2.0), resmi sürüm arşivlerinden değiştirilmeden alındı ve gzip'lendi:
https://github.com/google-deepmind/mujoco/releases/tag/4.2.0 (linux-x86_64.tar.gz, windows-x86_64.zip).
Program bunları içinde taşır ve her açılışta SHA-256 özetini denetler. Linux'ta denetlenen baytlar doğrudan bellekten
yüklenir; Windows'ta `%LOCALAPPDATA%\evrim` altına yazılır ve yüklenene kadar başkasına kapalı tutulur.

Oyuncunun bilgisayarında gerekenler: AVX destekli x86-64 işlemci (2011 sonrası). Windows'ta ayrıca Microsoft Visual
C++ 2015-2022 çalışma kitaplığı (x64): https://aka.ms/vs/17/release/vc_redist.x64.exe. `mujoco.dll` MSVCP140,
MSVCP140_ATOMIC_WAIT, VCRUNTIME140 ve VCRUNTIME140_1'i ister. Bunlar programa katılmadı: dağıtım hakkı Visual
Studio lisansı sahibinedir. Eksikse program Türkçe bir iletiyle bağlantıyı verir ve kapanır.

Sürüm yükseltirken: kitaplıkları ve src/mj.rs içindeki SHA-256 özetlerini değiştir, sonra başlıklardan alan
konumlarını yeniden üret: `gcc -I<mujoco>/include ofset.c -o /tmp/ofset && /tmp/ofset > ../src/mj_ofset.rs`
