// A-B arasını yeni bir dosyaya kaydetme.

use super::*;
use crate::kesit::{self, Sonuc};

impl Uygulama {
    fn kesit_klasoru(&self) -> PathBuf {
        let k = self.ayar.borrow().kesit_klasoru.clone();
        if k.is_empty() {
            dirs::video_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir).join("Curtain")
        } else {
            PathBuf::from(k)
        }
    }

    /// Düğme yalnız iki ucu seçilmiş yerel videoda ve ffmpeg varken görünür
    pub(super) fn kesiti_yansit(&self) {
        let var = kesit::ffmpeg_var()
            && self.kesim.borrow().is_none()
            && self.izleme.borrow().as_ref().is_some_and(|i| i.yerel && !i.goruntu_yok && matches!(i.aralik, (Some(_), Some(_))));
        self.v(|v| v.set_kesit_var(var));
    }

    pub(super) fn kesit_sor(&self) {
        if !kesit::ffmpeg_var() {
            return self.osd("Kesit kaydetmek için ffmpeg gerekli");
        }
        if self.kesim.borrow().is_some() {
            return self.osd("Önceki kesit hazırlanıyor");
        }
        let Some((yerel, aralik)) = self.izleme.borrow().as_ref().map(|i| (i.yerel && !i.goruntu_yok, i.aralik)) else { return };
        if !yerel {
            return self.osd("Yalnız bilgisayardaki videodan kesit alınır");
        }
        let (Some(a), Some(b)) = aralik else {
            return self.osd("Önce R ile aralığın başını ve sonunu seç");
        };
        let klasor = self.kesit_klasoru();
        self.v(|v| {
            v.set_kesit_aralik(s(format!("{} – {}   {}", sure::yaz(a), sure::yaz(b), sure::saniye(b - a))));
            v.set_kesit_yer(s(ev_kisalt(&klasor)));
            v.set_panel(Panel::Yok);
            v.set_kutu(Kutu::Kesit);
        });
    }

    pub(super) fn kesit_baslat(&self, hizli: bool) {
        let klasor = self.kesit_klasoru();
        let (istek, ad) = {
            let i = self.izleme.borrow();
            let Some(i) = i.as_ref() else { return };
            let (Some(bas), Some(son)) = i.aralik else { return };
            let akis = |tur: &str| i.izler.iter().find(|z| z.tur == tur && z.secili && z.dis.is_none()).and_then(|z| z.akis);
            let ad: String = gorunen_ad(&i.adres).chars().map(|c| if c == '/' { '-' } else { c }).take(120).collect();
            (
                kesit::Istek { giris: PathBuf::from(&i.adres), bas, son, goruntu: akis("video"), ses: akis("audio"), hizli },
                format!("{ad} {}", sure::yaz(bas)),
            )
        };
        self.kutu_kapat();
        let k = kesit::baslat(istek, klasor, ad, |o| gonder(Komut::KesitIlerledi(o)), |s| gonder(Komut::KesitBitti(s)));
        *self.kesim.borrow_mut() = Some(k);
        self.v(|v| {
            v.set_kesit_oran(0.0);
            v.set_kesiliyor(true);
        });
        self.kesiti_yansit();
    }

    pub(super) fn kesit_ilerledi(&self, oran: f64) {
        self.v(|v| v.set_kesit_oran(oran as f32));
    }

    pub(super) fn kesit_bitti(&self, sonuc: Sonuc) {
        self.kesim.borrow_mut().take();
        self.v(|v| v.set_kesiliyor(false));
        self.kesiti_yansit();
        match sonuc {
            Sonuc::Tamam(y) => {
                log::info!("kesit: {}", y.display());
                self.osd_uzun(&format!("Kesit kaydedildi: {}", ev_kisalt(&y)));
            }
            Sonuc::Durduruldu => self.osd("Kesit iptal edildi"),
            Sonuc::Hata(e) => {
                log::warn!("kesit kaydedilemedi: {e}");
                self.osd_uzun(if e.contains("No space left") { "Kesit kaydedilemedi: diskte yer yok" } else { "Kesit kaydedilemedi" });
            }
        }
    }

    pub(super) fn kesit_durdur(&self) {
        if let Some(k) = self.kesim.borrow().as_ref() {
            k.durdur();
        }
    }
}

/// Ev klasörü "~" ile gösterilir
fn ev_kisalt(y: &Path) -> String {
    match dirs::home_dir().and_then(|e| y.strip_prefix(e).ok().map(Path::to_path_buf)) {
        Some(k) => format!("~/{}", k.display()),
        None => y.display().to_string(),
    }
}
