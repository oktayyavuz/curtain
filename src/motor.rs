// Videoyu oynatan mpv örneği. Olaylar ayrı bir iş parçacığında okunur, seyreltilip arayüze iletilir.

use libmpv2::events::{Event, PropertyData};
use libmpv2::{Format, Mpv};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum Olay {
    /// Konum, süre vb. (en çok saniyede ~8 kez; duraklatma gibi değişiklikler hemen)
    Durum(Anlik),
    /// Dosya açıldı, izler ve süre belli
    Yuklendi,
    /// Açılış ya da sarma sonrası ilk kare hazır
    Hazir,
    Bitti,
    /// mpv hata kodu
    Hata(i32),
    /// Kullanılan donanım çözücü ("no": yazılım)
    Donanim(String),
    /// İz listesi değişti (dış altyazı eklendi…)
    Izler,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Anlik {
    pub konum: f64,
    pub sure: f64,
    pub duraklatildi: bool,
    /// Önbelleğe alınmış kısmın sonu
    pub tampon: f64,
    /// Ağdan veri bekleniyor
    pub bekliyor: bool,
    pub hiz: f64,
}

pub struct Motor {
    pub mpv: Arc<Mpv>,
}

impl Drop for Motor {
    fn drop(&mut self) {
        // Olay iş parçacığı kapanış haberiyle biter, son tutamacı o bırakır
        let _ = self.mpv.command("quit", &[]);
    }
}

fn komutta_var(ad: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(ad).is_file()))
}

impl Motor {
    pub fn kur(donanim: bool, olay: impl Fn(Olay) + Send + 'static) -> Result<Self, String> {
        let mpv = Mpv::with_initializer(|i| {
            i.set_property("vo", "libmpv")?;
            i.set_property("hwdec", if donanim { "auto-safe" } else { "no" })?;
            // Arayüz iş parçacığı karenin zamanını beklemesin
            i.set_property("video-timing-offset", 0i64)?;
            i.set_property("keep-open", "yes")?;
            i.set_property("idle", "yes")?;
            // Yalnız gerçek ses sistemleri: mpv hiçbirini bulamayınca denediği ötekiler oynatmayı takıyor
            let ao = std::env::var("CURTAIN_SES").unwrap_or_else(|_| "pipewire,pulse,alsa,jack".into());
            i.set_property("ao", ao.as_str())?;
            i.set_property("volume-max", 150i64)?;
            i.set_property("input-default-bindings", false)?;
            i.set_property("input-vo-keyboard", false)?;
            i.set_property("osc", false)?;
            i.set_property("osd-level", 0i64)?;
            i.set_property("terminal", false)?;
            // Yandaki altyazıları kodlamalarını denetleyerek kendimiz ekliyoruz
            i.set_property("sub-auto", "no")?;
            i.set_property("audio-client-name", "Curtain")?;
            i.set_property("demuxer-max-bytes", "96MiB")?;
            i.set_property("demuxer-max-back-bytes", "32MiB")?;
            i.set_property("screenshot-format", "png")?;
            for ad in [
                "load-stats-overlay",
                "load-console",
                "load-commands",
                "load-select",
                "load-positioning",
                "load-context-menu",
                "load-auto-profiles",
            ] {
                let _ = i.set_property(ad, "no");
            }
            // Site adresleri yalnız yt-dlp kuruluysa çözülebilir
            let _ = i.set_property("ytdl", komutta_var("yt-dlp"));
            if let Ok(d) = std::env::var("CURTAIN_MPV_GUNLUK") {
                i.set_property("log-file", d)?;
            }
            Ok(())
        })
        .map_err(|e| format!("mpv başlatılamadı: {e:?}"))?;
        let mpv = Arc::new(mpv);
        for (i, (ad, bicim)) in [
            ("time-pos", Format::Double),
            ("duration", Format::Double),
            ("pause", Format::Flag),
            ("demuxer-cache-time", Format::Double),
            ("paused-for-cache", Format::Flag),
            ("speed", Format::Double),
            ("eof-reached", Format::Flag),
            ("hwdec-current", Format::String),
            ("track-list/count", Format::Int64),
        ]
        .into_iter()
        .enumerate()
        {
            let _ = mpv.observe_property(ad, bicim, i as u64 + 1);
        }
        let m = mpv.clone();
        std::thread::Builder::new()
            .name("mpv-olay".into())
            .spawn(move || olay_dongusu(&m, olay))
            .map_err(|e| e.to_string())?;
        Ok(Self { mpv })
    }

    pub fn ac(&self, yol: &str, baslangic: Option<f64>) {
        self.yaz("start", &baslangic.map_or("none".to_string(), |b| format!("{b:.2}")));
        self.yaz("pause", "no");
        self.komut("loadfile", &[yol, "replace"]);
    }

    pub fn sar(&self, saniye: f64, kesin: bool) {
        self.komut("seek", &[&format!("{saniye:.3}"), if kesin { "absolute+exact" } else { "absolute+keyframes" }]);
    }

    pub fn yaz(&self, ad: &str, deger: &str) {
        if let Err(e) = self.mpv.set_property(ad, deger) {
            log::debug!("{ad}={deger} ayarlanamadı: {e:?}");
        }
    }

    pub fn oku(&self, ad: &str) -> Option<String> {
        self.mpv.get_property::<String>(ad).ok()
    }

    pub fn sayi(&self, ad: &str) -> Option<f64> {
        self.mpv.get_property::<f64>(ad).ok()
    }

    pub fn komut(&self, ad: &str, arg: &[&str]) -> bool {
        self.mpv.command(ad, arg).inspect_err(|e| log::debug!("{ad} başarısız: {e:?}")).is_ok()
    }
}

fn olay_dongusu(mpv: &Mpv, olay: impl Fn(Olay)) {
    let mut a = Anlik { hiz: 1.0, ..Default::default() };
    let mut gonderilen = a;
    let mut son = Instant::now();
    let mut kirli = false;
    loop {
        // Bekleyen değişiklik yoksa mpv haber verene kadar uyunur: boşta hiç uyanmaz
        let bekleme = if kirli { 0.05 } else { -1.0 };
        match mpv.wait_event(bekleme) {
            Some(Ok(Event::PropertyChange { name, change, .. })) => {
                let d = if let PropertyData::Double(v) = change { Some(v) } else { None };
                let b = if let PropertyData::Flag(v) = change { v } else { false };
                kirli = true;
                match name {
                    "time-pos" => a.konum = d.unwrap_or(a.konum),
                    "duration" => a.sure = d.unwrap_or(0.0),
                    "pause" => a.duraklatildi = b,
                    "demuxer-cache-time" => a.tampon = d.unwrap_or(0.0),
                    "paused-for-cache" => a.bekliyor = b,
                    "speed" => a.hiz = d.unwrap_or(1.0),
                    // keep-open açıkken dosya bitince EndFile gelmez, son karede durur
                    "eof-reached" if b => {
                        olay(Olay::Durum(a));
                        olay(Olay::Bitti);
                    }
                    "hwdec-current" => {
                        if let PropertyData::Str(s) = change {
                            olay(Olay::Donanim(s.to_string()));
                        }
                        kirli = false;
                    }
                    "track-list/count" => {
                        olay(Olay::Izler);
                        kirli = false;
                    }
                    _ => {}
                }
            }
            Some(Ok(Event::StartFile)) => {
                a = Anlik { hiz: a.hiz, duraklatildi: a.duraklatildi, ..Default::default() };
            }
            Some(Ok(Event::FileLoaded)) => {
                a.sure = mpv.get_property("duration").unwrap_or(0.0);
                olay(Olay::Durum(a));
                olay(Olay::Yuklendi);
            }
            Some(Ok(Event::PlaybackRestart)) => {
                a.konum = mpv.get_property("time-pos").unwrap_or(a.konum);
                olay(Olay::Durum(a));
                olay(Olay::Hazir);
            }
            // EndFile hata koduyla gelirse libmpv2 Err döndürür
            Some(Err(libmpv2::Error::Raw(kod))) => olay(Olay::Hata(kod)),
            Some(Err(e)) => {
                log::warn!("mpv: {e:?}");
                olay(Olay::Hata(0));
            }
            Some(Ok(Event::Shutdown)) => break,
            _ => {}
        }
        let acil = a.duraklatildi != gonderilen.duraklatildi
            || a.bekliyor != gonderilen.bekliyor
            || a.hiz != gonderilen.hiz
            || (a.sure - gonderilen.sure).abs() > 0.5;
        if kirli && (acil || son.elapsed() >= Duration::from_millis(120)) {
            if a != gonderilen {
                olay(Olay::Durum(a));
            }
            gonderilen = a;
            son = Instant::now();
            kirli = false;
        }
    }
}

/// mpv hata kodunun kullanıcıya söylenecek karşılığı
pub fn hata_metni(kod: i32) -> &'static str {
    match kod {
        -13 => "Dosya okunamadı. Bozuk, yarım inmiş ya da erişim iznin yok.",
        -16 => "İçinde oynatılacak görüntü ya da ses bulunamadı.",
        -17 => "Bu bir video değil ya da dosya bozuk; biçimi tanınmadı.",
        -14 | -15 => "Ses ya da görüntü çıkışı açılamadı.",
        _ => "Dosya bozuk olabilir ya da biçimi desteklenmiyor.",
    }
}
