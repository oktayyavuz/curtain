// Dizi klasörü başına hatırlanan ses ve altyazı seçimi: bir bölümde seçilen, ötekilerde de uygulanır.

use crate::altyazi::kisa_dil;
use crate::ayarlar::guvenli_yaz;
use crate::izler::IzBilgisi;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

const EN_COK: usize = 300;

/// İz numaraları bölümden bölüme değişir; bu yüzden izin dili ve adı saklanır
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IzTercihi {
    pub kapali: bool,
    pub dil: String,
    pub ad: String,
    /// Videonun içinde değil, yanındaki dosyada
    pub dis: bool,
}

impl IzTercihi {
    pub fn kapali() -> Self {
        Self { kapali: true, ..Default::default() }
    }

    pub fn izden(z: &IzBilgisi) -> Self {
        Self { kapali: false, dil: z.dil.clone(), ad: z.ad.clone(), dis: z.dis.is_some() }
    }

    /// Bu tercihe en çok uyan iz. Dili belli tercih başka dildeki izle eşleşmez.
    pub fn bul<'a>(&self, izler: impl Iterator<Item = &'a IzBilgisi>) -> Option<&'a IzBilgisi> {
        if self.kapali {
            return None;
        }
        izler
            .filter(|z| if self.dil.is_empty() { z.dil.is_empty() && z.ad == self.ad } else { ayni_dil(&z.dil, &self.dil) })
            // eşitlikte ilk iz kazansın diye sıra tersten
            .enumerate()
            .max_by_key(|(i, z)| (2 * (z.ad == self.ad) as i32 + (z.dis.is_some() == self.dis) as i32, std::cmp::Reverse(*i)))
            .map(|(_, z)| z)
    }
}

pub fn ayni_dil(a: &str, b: &str) -> bool {
    match (kisa_dil(a), kisa_dil(b)) {
        (Some(a), Some(b)) => a == b,
        (None, None) => !a.is_empty() && a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dizi {
    pub altyazi: Option<IzTercihi>,
    pub ikinci: Option<IzTercihi>,
    pub ses: Option<IzTercihi>,
    pub zaman: u64,
}

pub struct Diziler {
    yol: PathBuf,
    kayitlar: HashMap<String, Dizi>,
}

impl Diziler {
    pub fn oku(yol: PathBuf) -> Self {
        let kayitlar = std::fs::read(&yol).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { yol, kayitlar }
    }

    pub fn bul(&self, klasor: &str) -> Dizi {
        self.kayitlar.get(klasor).cloned().unwrap_or_default()
    }

    /// Seçim seyrek değişir: hemen yazılır. `sakla` değilse yalnız bu oturumda geçerli
    pub fn degistir(&mut self, klasor: &str, zaman: u64, sakla: bool, f: impl FnOnce(&mut Dizi)) {
        let d = self.kayitlar.entry(klasor.to_string()).or_default();
        f(d);
        d.zaman = zaman;
        while self.kayitlar.len() > EN_COK {
            let Some(eski) = self.kayitlar.iter().min_by_key(|(a, d)| (d.zaman, (*a).clone())).map(|(a, _)| a.clone()) else { break };
            self.kayitlar.remove(&eski);
        }
        if sakla {
            self.yaz();
        }
    }

    pub fn temizle(&mut self) {
        self.kayitlar.clear();
        self.yaz();
    }

    fn yaz(&self) {
        let Ok(veri) = serde_json::to_vec(&self.kayitlar) else { return };
        if let Err(e) = guvenli_yaz(&self.yol, &veri) {
            log::warn!("dizi seçimleri yazılamadı: {e}");
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn z(id: i64, dil: &str, ad: &str, dis: bool) -> IzBilgisi {
        IzBilgisi { id, dil: dil.into(), ad: ad.into(), dis: dis.then(|| "/a.srt".into()), ..Default::default() }
    }

    #[test]
    fn en_uygun_iz() {
        let v = [z(1, "eng", "", false), z(2, "tur", "Zorunlu", false), z(3, "tr", "Tam", false), z(4, "tur", "tr", true)];
        let bul = |t: IzTercihi| t.bul(v.iter()).map(|z| z.id);
        let t = |dil: &str, ad: &str, dis| IzTercihi { dil: dil.into(), ad: ad.into(), dis, kapali: false };
        assert_eq!(bul(t("tur", "Tam", false)), Some(3));
        assert_eq!(bul(t("tur", "tr", true)), Some(4));
        // adı başka: aynı dildeki ilk gömülü iz
        assert_eq!(bul(t("tur", "Başka", false)), Some(2));
        assert_eq!(bul(t("ger", "Tam", false)), None);
        assert_eq!(bul(IzTercihi::kapali()), None);
    }

    #[test]
    fn dilsiz_iz_adiyla() {
        let v = [z(1, "", "Yönetmen", false), z(2, "", "", false)];
        let t = IzTercihi { ad: "Yönetmen".into(), ..Default::default() };
        assert_eq!(t.bul(v.iter()).map(|z| z.id), Some(1));
        assert!(ayni_dil("xyz", "XYZ") && !ayni_dil("", "") && !ayni_dil("tr", "xyz"));
    }

    #[test]
    fn dosyada_kalir() {
        let d = std::env::temp_dir().join(format!("curtain-dizi-{}", std::process::id()));
        let y = d.join("diziler.json");
        let mut k = Diziler::oku(y.clone());
        k.degistir("/dizi", 5, true, |d| d.ses = Some(IzTercihi { dil: "jpn".into(), ..Default::default() }));
        k.degistir("/dizi", 6, true, |d| d.altyazi = Some(IzTercihi::kapali()));
        let o = Diziler::oku(y.clone()).bul("/dizi");
        assert_eq!((o.ses.unwrap().dil, o.altyazi.unwrap().kapali, o.zaman), ("jpn".into(), true, 6));
        for i in 0..EN_COK + 5 {
            k.kayitlar.insert(format!("/{i}"), Dizi { zaman: 100 + i as u64, ..Default::default() });
        }
        k.degistir("/yeni", 9999, true, |_| {});
        assert_eq!(k.kayitlar.len(), EN_COK);
        assert!(k.kayitlar.contains_key("/yeni") && !k.kayitlar.contains_key("/dizi"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
