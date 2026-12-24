# Curtain

[English](README.md)

Linux masaüstü için video oynatıcı. Açınca kaldığın video kendi karesiyle karşında durur; bir tıkla sürer.

![Ana ekran](ekran/ana.png)

- Dosya, klasör ve internet adresi açar; pencereye bırakman da yeter.
- Kaldığın yerden sürer. Son izlediklerin ana ekranda durur.
- Klasör açınca bölümleri küçük resimleriyle gösterir: izlediklerin işaretli, kaldığın bölüm önde.
- Video bitince baştan oynar, klasördeyse sıradaki bölüme geçer ("Bölüm 2", "Bölüm 10"dan önce gelir). `L` ile videoyu ya da klasörü tekrara alırsın; ayarlardan ikisini de değiştirebilirsin.
- Videonun yanındaki `.srt`, `.ass`, `.vtt` altyazıları kendisi bulur. Eski Türkçe altyazılarda (windows-1254) harfler bozulmaz.
- İki altyazıyı aynı anda gösterir; renk, boyut, yer, koyu zemin ve gecikme ayarlanır.
- Gece modu ani yüksek sesleri kısar, konuşmayı öne alır. Ses %150'ye kadar çıkar.
- Bir bölümde seçtiğin ses ve altyazı, dizinin öteki bölümlerinde de geçerli olur.
- Seçtiğin aralığı ayrı bir dosyaya kaydeder; asıl videoya dokunmaz.
- Çözmeyi ekran kartına yaptırır, olmazsa işlemciye geçer. Hangisi olduğu bilgi panelinde yazar.
- Süre çubuğunda kare önizlemesi, bölüm işaretleri, aralık tekrarı, hız, kare kare ilerleme, ekran görüntüsü.
- Medya tuşları ve masaüstündeki medya denetimiyle çalışır; video oynarken ekran uyumaz.

![Klasör görünümü](ekran/klasor.png)

![Oynatma ve kare önizlemesi](ekran/oynatma.png)

## Kurulum

Güncel Arch ya da CachyOS'ta derlenmiş paketle:

```sh
curl -L https://github.com/oktayyavuz/curtain/releases/latest/download/curtain-x86_64.tar.gz | tar xz
./curtain/kur.sh
```

`mpv` kurulu olmalı. Kaynaktan derlemek için: `sudo pacman -S --needed rust mpv`. Kesit kaydetmek için ayrıca `ffmpeg`.

```sh
./kur.sh                # derler, ~/.local altına kurar
./kur.sh --varsayilan   # ayrıca videoları Curtain ile açtırır
```

Derleme için 2 GB kadar boş yer gerekir; kurulum bitince geri verilir.

Paket olarak kurmak istersen: `cd paket && makepkg -si`

## Kullanım

```sh
curtain "Bölüm 1.mkv"
curtain ~/Videolar/Dizi          # bölüm listesi
curtain https://ornek.com/a.mp4
```

Kısayolların tamamı için oynatıcıda `?` tuşuna bas. En çok gerekenler:

| Tuş | Ne yapar |
| --- | --- |
| Boşluk, ok tuşları | Duraklat, sar |
| `Ctrl` + ok tuşları | 10 saniye sar |
| `L` | Tekrar: kapalı, bu video, klasör |
| `F` `T` | Tam ekran, küçük pencere |
| `V` `C` | Altyazıyı, ikinci altyazıyı değiştir |
| `Z` `X` | Altyazı gecikmesi; `Shift` ile ses gecikmesi |
| `A` | Gece modu |
| `Ö` `Ç` | Bir kare geri, ileri |
| `Ğ` `Ü` | Yavaşlat, hızlandır |
| `R` | Aralık tekrarı: başı, sonu, bitir |
| `E` | Aralığı dosyaya kaydet |
| `S` | Ekran görüntüsü |

Klasör görünümünde ok tuşları gezer, `Enter` oynatır, `W` izlendi işaretini değiştirir. Videoya tıklamak duraklatır, çift tıklamak tam ekran yapar, tekerlek sesi değiştirir.

![Altyazı ve ses](ekran/altyazi.png)

## Ayarlar

Sürgü simgesinden. Dosyası `~/.config/curtain/ayarlar.toml`:

| Anahtar | Varsayılan | Ne yapar |
| --- | --- | --- |
| `hareketi_azalt` | `false` | Geçişleri kapatır; Plasma'da animasyonlar kapalıysa zaten kapalıdır |
| `tek_pencere` | `true` | Yeni dosya açık pencereye gider |
| `kaldigin_yerden` | `true` | Videoyu kaldığın yerden açar |
| `tek_video_bitince` | `"bastan"` | Tek video bitince baştan oynar; `"dur"`: son karede bekler |
| `bolum_bitince` | `"siradaki"` | Klasördeki bölüm bitince sıradakine geçer; `"bastan"` ya da `"dur"` |
| `gecmis_tut` | `true` | İzlenenleri ve karelerini saklar |
| `donanim_cozme` | `true` | Ekran kartıyla çözer |
| `tercih_dili` | `"tr"` | Önce seçilecek altyazı ve ses dili |
| `gece_modu` | `false` | Sesleri dengeler |
| `altyazi_rengi` | `"beyaz"` | `"krem"`, `"sari"`, `"mavi"` |
| `altyazi_zemini` | `false` | Yazının arkasına koyu kutu |
| `altyazi_zorla` | `false` | Kendi biçimi olan (ASS) altyazılara da senin rengini uygular |
| `kesit_klasoru` | `""` | Kesitler; boşsa Videolar/Curtain |
| `goruntu_klasoru` | `""` | Ekran görüntüleri; boşsa Resimler/Curtain |
| `cizim` | `"opengl"` | `"yazilim"`: işlemciyle çizer. OpenGL açılmazsa buna kendiliğinden geçer |

Geçmiş `~/.local/state/curtain`, videolardan alınan kareler `~/.cache/curtain` altında; bilgisayarından dışarı çıkmaz.

Klasörün son bölümü bitince bölüm listesi açılır. Tek başına açtığın dosyanın yanında aynı dizinin öteki bölümleri varsa o da bölüm sayılır.

1.0'dan güncellerken ayarların ve geçmişin kalır; `siradakine_gec = false` ise `bolum_bitince = "dur"` olur.

## Kaldırma

```sh
./kaldir.sh            # program
./kaldir.sh --hepsi    # ayarlar ve geçmiş de
```

`--varsayilan` ile kurduysan önceki oynatıcın geri gelir.

## Bilinen sınırlar

- Küçük pencerenin üstte kalması KDE Plasma ve X11'de çalışır. Diğer Wayland masaüstlerinde düğmesi görünmez, çünkü orada uygulamalar bunu isteyemiyor.
- İnternet adreslerinde kare önizlemesi ve kesit yok; bitince kendiliğinden baştan başlamazlar, `L` ile tekrara alınır.
- Tekrarda başa dönüş 50 milisaniye kadar sürer.
- Kesite altyazı eklenmez. "Hızlı" kesit en yakın ana kareden başlar; "Tam yerinden" HDR videoda renkleri soldurabilir.
- Klasör görünümü alt klasörlere bakmaz.
- PGS gibi resim altyazıların rengi değişmez, ikinci altyazı olarak seçilemez.
- Video sitelerinin adresleri için `yt-dlp` gerekir.
- DVD ve Blu-ray menüleri yok.

## Lisans

GPL-3.0-or-later. Oynatma [mpv](https://mpv.io), arayüz [Slint](https://slint.dev). Yazı tipi Onest, SIL Open Font License ile.
