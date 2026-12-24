// ~/.config/curtain/ayarlar.toml: okunurken eksik alanlar varsayılanla doldurulur, bozuksa kenara alınır.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ayarlar {
    pub hareketi_azalt: bool,
    /// Sonraki dosyalar açık pencerede açılır
    pub tek_pencere: bool,
    pub kaldigin_yerden: bool,
    /// Tek video bitince: "bastan" ya da "dur"
    pub tek_video_bitince: String,
    /// Klasördeki bölüm bitince: "siradaki", "bastan" ya da "dur"
    pub bolum_bitince: String,
    /// 1.0'daki ayar; okunur, bolum_bitince'ye çevrilir
    #[serde(skip_serializing)]
    siradakine_gec: Option<bool>,
    pub gecmis_tut: bool,
    pub donanim_cozme: bool,
    /// Ses ve altyazıda önce seçilen dil
    pub tercih_dili: String,
    /// Ok tuşlarının saniyesi
    pub atlama: u32,
    /// En çok 150
    pub ses: f64,
    pub altyazi_boyutu: f64,
    /// 100 en alt, 0 en üst
    pub altyazi_konumu: i64,
    /// "beyaz", "krem", "sari", "mavi"
    pub altyazi_rengi: String,
    /// Yazının arkasında koyu kutu
    pub altyazi_zemini: bool,
    /// Kendi biçimi olan altyazılar da (ASS) buradaki renk ve yerle gösterilir
    pub altyazi_zorla: bool,
    /// Ani yüksek sesler kısılır, konuşma öne çıkar
    pub gece_modu: bool,
    /// Süre çubuğunun sağında kalan süre
    pub kalan_goster: bool,
    /// Boşsa Resimler/Curtain
    pub goruntu_klasoru: String,
    /// Boşsa Videolar/Curtain
    pub kesit_klasoru: String,
    /// "opengl" ya da "yazilim"
    pub cizim: String,
}

impl Default for Ayarlar {
    fn default() -> Self {
        Self {
            hareketi_azalt: false,
            tek_pencere: true,
            kaldigin_yerden: true,
            tek_video_bitince: "bastan".into(),
            bolum_bitince: "siradaki".into(),
            siradakine_gec: None,
            gecmis_tut: true,
            donanim_cozme: true,
            tercih_dili: "tr".into(),
            atlama: 5,
            ses: 100.0,
            altyazi_boyutu: 1.0,
            altyazi_konumu: 100,
            altyazi_rengi: "beyaz".into(),
            altyazi_zemini: false,
            altyazi_zorla: false,
            gece_modu: false,
            kalan_goster: false,
            goruntu_klasoru: String::new(),
            kesit_klasoru: String::new(),
            cizim: "opengl".into(),
        }
    }
}

impl Ayarlar {
    fn duzelt(mut self) -> Self {
        self.ses = if self.ses.is_finite() { self.ses.clamp(0.0, 150.0) } else { 100.0 };
        self.altyazi_boyutu = if self.altyazi_boyutu.is_finite() { self.altyazi_boyutu.clamp(0.5, 2.5) } else { 1.0 };
        self.altyazi_konumu = self.altyazi_konumu.clamp(0, 100);
        self.atlama = self.atlama.clamp(1, 60);
        if self.siradakine_gec.take() == Some(false) {
            self.bolum_bitince = "dur".into();
        }
        if !["bastan", "dur"].contains(&self.tek_video_bitince.as_str()) {
            self.tek_video_bitince = "bastan".into();
        }
        if !["siradaki", "bastan", "dur"].contains(&self.bolum_bitince.as_str()) {
            self.bolum_bitince = "siradaki".into();
        }
        self
    }

    pub fn oku(yol: &Path) -> Self {
        let Ok(metin) = std::fs::read_to_string(yol) else { return Self::default() };
        match toml::from_str::<Self>(&metin) {
            Ok(a) => a.duzelt(),
            Err(e) => {
                log::warn!("ayarlar okunamadı, varsayılanlar kullanılıyor: {e}");
                let _ = std::fs::copy(yol, yol.with_extension("toml.bozuk"));
                Self::default()
            }
        }
    }

    pub fn yaz(&self, yol: &Path) {
        match toml::to_string_pretty(self) {
            Ok(m) => {
                if let Err(e) = guvenli_yaz(yol, m.as_bytes()) {
                    log::warn!("ayarlar yazılamadı: {e}");
                }
            }
            Err(e) => log::warn!("ayarlar yazılamadı: {e}"),
        }
    }
}

/// Önce geçici dosyaya yazar, sonra yerine koyar: yarıda kesilirse eskisi durur
pub fn guvenli_yaz(yol: &Path, veri: &[u8]) -> std::io::Result<()> {
    static SIRA: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _sira = SIRA.lock();
    let klasor = yol.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(klasor)?;
    let gecici = yol.with_extension(format!("yeni{}", std::process::id()));
    let mut d = std::fs::File::create(&gecici)?;
    d.write_all(veri)?;
    d.sync_data()?;
    std::fs::rename(&gecici, yol)
}

pub fn ayar_yolu() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("curtain/ayarlar.toml")
}

pub fn durum_dizini() -> PathBuf {
    dirs::state_dir().or_else(dirs::data_local_dir).unwrap_or_else(|| PathBuf::from(".")).join("curtain")
}

pub fn onbellek_dizini() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("curtain")
}

/// KDE'de "Hareket hızı: anında" ya da GNOME'da hareketler kapalıysa
pub fn sistem_hareketi_az() -> bool {
    let kde = dirs::config_dir()
        .and_then(|d| std::fs::read_to_string(d.join("kdeglobals")).ok())
        .is_some_and(|m| kde_hareketsiz(&m));
    kde || std::env::var("GTK_ENABLE_ANIMATIONS").is_ok_and(|v| v == "0")
}

fn kde_hareketsiz(kdeglobals: &str) -> bool {
    let mut kde = false;
    for s in kdeglobals.lines().map(str::trim) {
        if s.starts_with('[') {
            kde = s == "[KDE]";
        } else if kde
            && let Some(d) = s.strip_prefix("AnimationDurationFactor=")
        {
            return d.trim().parse::<f64>().is_ok_and(|v| v <= 0.0);
        }
    }
    false
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn eksik_ve_sinir_disi() {
        let d = std::env::temp_dir().join(format!("curtain-ayar-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let y = d.join("ayarlar.toml");
        std::fs::write(&y, "ses = 400.0\ntek_pencere = false\nbilinmeyen = 3\n").unwrap();
        let a = Ayarlar::oku(&y);
        assert_eq!((a.ses, a.tek_pencere, a.donanim_cozme), (150.0, false, true));
        a.yaz(&y);
        assert_eq!(Ayarlar::oku(&y), a);
        std::fs::write(&y, "ses = = 4").unwrap();
        assert_eq!(Ayarlar::oku(&y), Ayarlar::default());
        assert!(d.join("ayarlar.toml.bozuk").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 1.0'dan yükselten kullanıcının ayarları
    #[test]
    fn eski_ayar_dosyasi() {
        let d = std::env::temp_dir().join(format!("curtain-eski-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let y = d.join("ayarlar.toml");
        std::fs::write(&y, "perde = true\nsiradakine_gec = false\nses = 80.0\naltyazi_rengi = \"sari\"\n").unwrap();
        let a = Ayarlar::oku(&y);
        assert_eq!((a.ses, a.altyazi_rengi.as_str(), a.bolum_bitince.as_str(), a.tek_video_bitince.as_str()), (80.0, "sari", "dur", "bastan"));
        a.yaz(&y);
        assert!(!std::fs::read_to_string(&y).unwrap().contains("siradakine_gec"));
        assert_eq!(Ayarlar::oku(&y), a);
        std::fs::write(&y, "siradakine_gec = true\nbolum_bitince = \"olmaz\"\n").unwrap();
        assert_eq!(Ayarlar::oku(&y), Ayarlar::default());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn kde_ayari() {
        assert!(kde_hareketsiz("[General]\nx=1\n[KDE]\nAnimationDurationFactor=0\n"));
        assert!(!kde_hareketsiz("[KDE]\nAnimationDurationFactor=0.5\n"));
        assert!(!kde_hareketsiz("[Baska]\nAnimationDurationFactor=0\n"));
    }
}
