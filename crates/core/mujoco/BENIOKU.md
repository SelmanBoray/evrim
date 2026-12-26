MuJoCo 4.2.0 paylaşımlı kitaplıkları (Apache 2.0), resmi sürüm arşivlerinden değiştirilmeden alındı ve gzip'lendi:
https://github.com/google-deepmind/mujoco/releases/tag/4.2.0 (linux-x86_64.tar.gz, windows-x86_64.zip).
Program bunları içinde taşır; ilk açılışta kullanıcının önbellek klasörüne çıkarır, SHA-256 özetini her açılışta denetler.

Sürüm yükseltirken: kitaplıkları ve src/mj.rs içindeki SHA-256 özetlerini değiştir, sonra başlıklardan alan
konumlarını yeniden üret: `gcc -I<mujoco>/include ofset.c -o /tmp/ofset && /tmp/ofset > ../src/mj_ofset.rs`
