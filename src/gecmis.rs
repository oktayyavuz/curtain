// İzleme geçmişi: dosya başına kalınan konum ve ana ekrandaki "Son izlenenler".

use crate::ayarlar::guvenli_yaz;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const EN_COK: usize = 1500;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kayit {
    pub konum: f64,
    pub sure: f64,
    /// Son izleme (unix saniye)
    pub zaman: u64,
    pub bitti: bool,
    /// Kullanıcının seçtiği izler: mpv kimliği, "no" ya da dış altyazının yolu
    pub altyazi: Option<String>,
    pub ses: Option<String>,
    /// Bu dosyada ayarlanan gecikmeler (saniye)
    #[serde(skip_serializing_if = "sifir")]
    pub altyazi_gecikme: f64,
    #[serde(skip_serializing_if = "sifir")]
    pub ses_gecikme: f64,
}

fn sifir(d: &f64) -> bool {
    d.abs() < 0.0005
}

/// Kaldığı yerden açılacak saniye; baştan ya da sondan az izlenmişse None
pub fn devam_noktasi(k: &Kayit) -> Option<f64> {
    if k.bitti || k.konum < esik(k.sure) || bitti_mi(k.konum, k.sure) {
        return None;
    }
    // sahneyi hatırlamak için biraz geriden
    Some(k.konum - 2.0).filter(|t| *t >= 1.0)
}

/// Bu kadarı izlenmeden kayıt anlamlı değil
fn esik(sure: f64) -> f64 {
    if sure > 0.0 { (sure * 0.05).min(20.0) } else { 20.0 }
}

/// Jenerikte kapatılan video izlenmiş sayılır
pub fn bitti_mi(konum: f64, sure: f64) -> bool {
    sure > 0.0 && sure - konum < (sure * 0.05).min(90.0)
}

pub fn simdi() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct Gecmis {
    yol: PathBuf,
    kayitlar: HashMap<String, Kayit>,
    kirli: bool,
}

impl Gecmis {
    pub fn oku(yol: PathBuf) -> Self {
        let kayitlar = std::fs::read(&yol)
            .ok()
            .and_then(|b| {
                serde_json::from_slice(&b)
                    .inspect_err(|e| {
                        log::warn!("geçmiş okunamadı: {e}");
                        let _ = std::fs::copy(&yol, yol.with_extension("json.bozuk"));
                    })
                    .ok()
            })
            .unwrap_or_default();
        Self { yol, kayitlar, kirli: false }
    }

    pub fn bul(&self, anahtar: &str) -> Option<&Kayit> {
        self.kayitlar.get(anahtar)
    }

    pub fn isle(&mut self, anahtar: &str, konum: f64, sure: f64, zaman: u64) {
        let k = self.kayitlar.entry(anahtar.to_string()).or_default();
        k.konum = konum;
        k.sure = sure;
        k.zaman = zaman;
        k.bitti = bitti_mi(konum, sure);
        self.kirli = true;
        if self.kayitlar.len() > EN_COK {
            let mut z: Vec<(u64, String)> = self.kayitlar.iter().map(|(a, k)| (k.zaman, a.clone())).collect();
            z.sort();
            for (_, a) in z.into_iter().take(self.kayitlar.len() - EN_COK) {
                self.kayitlar.remove(&a);
            }
        }
    }

    pub fn iz_sec(&mut self, anahtar: &str, altyazi: Option<String>, ses: Option<String>) {
        if let Some(k) = self.kayitlar.get_mut(anahtar) {
            if altyazi.is_some() {
                k.altyazi = altyazi;
            }
            if ses.is_some() {
                k.ses = ses;
            }
            self.kirli = true;
        }
    }

    pub fn gecikme_sec(&mut self, anahtar: &str, altyazi: f64, ses: f64) {
        if let Some(k) = self.kayitlar.get_mut(anahtar) {
            (k.altyazi_gecikme, k.ses_gecikme) = (altyazi, ses);
            self.kirli = true;
        }
    }

    /// Elle "izlendi" ya da "izlenmedi" işareti. Son izleme zamanı değişmez: ana ekrandaki sıra oynamasın
    pub fn isaretle(&mut self, anahtar: &str, bitti: bool) {
        let k = self.kayitlar.entry(anahtar.to_string()).or_default();
        k.bitti = bitti;
        if !bitti {
            k.konum = 0.0;
        }
        self.kirli = true;
    }

    pub fn sil(&mut self, anahtar: &str) {
        self.kirli |= self.kayitlar.remove(anahtar).is_some();
    }

    pub fn temizle(&mut self) {
        self.kirli |= !self.kayitlar.is_empty();
        self.kayitlar.clear();
    }

    /// En son izlenenler, yeniden eskiye
    pub fn sonlar(&self) -> Vec<(String, Kayit)> {
        let mut v: Vec<(String, Kayit)> = self.kayitlar.iter().filter(|(_, k)| k.zaman > 0).map(|(a, k)| (a.clone(), k.clone())).collect();
        v.sort_by(|a, b| b.1.zaman.cmp(&a.1.zaman).then_with(|| a.0.cmp(&b.0)));
        v
    }

    /// `hemen`: dönmeden yazılır (kapanışta); yoksa arkada, arayüzü bekletmeden
    pub fn kaydet(&mut self, hemen: bool) {
        if !std::mem::take(&mut self.kirli) {
            return;
        }
        let Ok(veri) = serde_json::to_vec(&self.kayitlar) else { return };
        let yol = self.yol.clone();
        let yaz = move || {
            if let Err(e) = guvenli_yaz(&yol, &veri) {
                log::warn!("geçmiş yazılamadı: {e}");
            }
        };
        if hemen {
            yaz();
        } else {
            std::thread::spawn(yaz);
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn k(konum: f64, sure: f64) -> Kayit {
        Kayit { konum, sure, ..Default::default() }
    }

    #[test]
    fn devam_kurallari() {
        assert_eq!(devam_noktasi(&k(754.0, 3000.0)), Some(752.0));
        // başında kapatılmış
        assert_eq!(devam_noktasi(&k(8.0, 3000.0)), None);
        // jenerikte kapatılmış
        assert_eq!(devam_noktasi(&k(2950.0, 3000.0)), None);
        // kısa video
        assert_eq!(devam_noktasi(&k(20.0, 60.0)), Some(18.0));
        assert_eq!(devam_noktasi(&k(2.0, 60.0)), None);
        // "0.00'dan devam" denmez
        assert_eq!(devam_noktasi(&k(1.5, 20.0)), None);
        // süresi bilinmeyen yayın
        assert_eq!(devam_noktasi(&k(100.0, 0.0)), Some(98.0));
        assert_eq!(devam_noktasi(&Kayit { bitti: true, ..k(754.0, 3000.0) }), None);
    }

    #[test]
    fn elle_isaret() {
        let mut g = Gecmis::oku("/olmayan/g.json".into());
        g.isle("/a", 500.0, 1000.0, 10);
        g.isaretle("/a", true);
        g.isaretle("/b", true);
        assert!(g.bul("/a").unwrap().bitti && g.bul("/b").unwrap().bitti);
        // hiç açılmamış dosya "Son izlenenler"e girmez
        assert_eq!(g.sonlar().iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["/a"]);
        g.isaretle("/a", false);
        assert_eq!(devam_noktasi(g.bul("/a").unwrap()), None);
        g.gecikme_sec("/a", 0.3, -0.2);
        assert_eq!(g.bul("/a").unwrap().altyazi_gecikme, 0.3);
        // yeniden izlenmeye başlanan, izlenmiş sayılmaz
        g.isaretle("/a", true);
        g.isle("/a", 100.0, 1000.0, 20);
        assert!(!g.bul("/a").unwrap().bitti);
    }

    #[test]
    fn yazma_okuma_ve_sira() {
        let y = std::env::temp_dir().join(format!("curtain-gecmis-{}/g.json", std::process::id()));
        let mut g = Gecmis::oku(y.clone());
        g.isle("/a/Bölüm 1.mkv", 100.0, 1000.0, 10);
        g.isle("/a/Bölüm 2.mkv", 990.0, 1000.0, 20);
        g.iz_sec("/a/Bölüm 1.mkv", Some("2".into()), None);
        g.kaydet(true);
        let g = Gecmis::oku(y.clone());
        let s = g.sonlar();
        assert_eq!(s[0].0, "/a/Bölüm 2.mkv");
        assert!(s[0].1.bitti && !s[1].1.bitti);
        assert_eq!(g.bul("/a/Bölüm 1.mkv").unwrap().altyazi.as_deref(), Some("2"));
        std::fs::remove_dir_all(y.parent().unwrap()).unwrap();
    }

    #[test]
    fn sinir_en_eskiyi_atar() {
        let mut g = Gecmis::oku("/yok/g.json".into());
        for i in 0..EN_COK as u64 + 5 {
            g.isle(&format!("{i}"), 50.0, 100.0, i);
        }
        assert_eq!(g.sonlar().len(), EN_COK);
        assert!(g.bul("4").is_none() && g.bul("5").is_some());
    }

    #[test]
    fn bozuk_dosya() {
        let d = std::env::temp_dir().join(format!("curtain-bozuk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("g.json"), "{yarım").unwrap();
        assert!(Gecmis::oku(d.join("g.json")).sonlar().is_empty());
        assert!(d.join("g.json.bozuk").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
