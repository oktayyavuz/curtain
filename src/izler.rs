// Ses ve altyazı izleri: mpv listelerini okuma, açılışta seçilecek izler, ekrandaki adlar.

use crate::dizi::{Dizi, ayni_dil};

#[derive(Debug, Clone, Default)]
pub struct IzBilgisi {
    pub id: i64,
    pub tur: String,
    pub dil: String,
    pub ad: String,
    pub kod: String,
    pub kanal: i64,
    pub secili: bool,
    /// İkinci altyazı olarak seçili
    pub ikinci: bool,
    /// Kanal düzeni: "stereo", "5.1(side)"…
    pub duzen: String,
    /// ffmpeg akış numarası
    pub akis: Option<i64>,
    pub dis: Option<String>,
    pub kapak: bool,
    pub zorunlu: bool,
}

impl IzBilgisi {
    /// Resim olarak gelen altyazı (PGS, VobSub): biçimlenemez, ikinci altyazı olunca asılın üstüne biner
    pub fn resim(&self) -> bool {
        matches!(self.kod.as_str(), "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub")
    }
}

pub fn izleri_coz(json: &str) -> Vec<IzBilgisi> {
    let v: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    v.iter()
        .map(|z| {
            let m = |a: &str| z[a].as_str().unwrap_or_default().to_string();
            IzBilgisi {
                id: z["id"].as_i64().unwrap_or(0),
                tur: m("type"),
                dil: m("lang"),
                ad: m("title"),
                kod: m("codec"),
                kanal: z["demux-channel-count"].as_i64().unwrap_or(0),
                secili: z["selected"].as_bool().unwrap_or(false) && z["main-selection"].as_i64().unwrap_or(0) == 0,
                ikinci: z["selected"].as_bool().unwrap_or(false) && z["main-selection"].as_i64() == Some(1),
                duzen: m("demux-channels"),
                akis: z["ff-index"].as_i64(),
                dis: z["external"].as_bool().unwrap_or(false).then(|| m("external-filename")),
                kapak: z["albumart"].as_bool().unwrap_or(false) || z["image"].as_bool().unwrap_or(false),
                zorunlu: z["forced"].as_bool().unwrap_or(false),
            }
        })
        .collect()
}

pub fn bolumleri_oku(json: &str) -> Vec<(f64, String)> {
    let v: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    v.iter()
        .enumerate()
        .map(|(i, b)| {
            let ad = b["title"].as_str().filter(|a| !a.is_empty()).map_or_else(|| format!("{}. bölüm", i + 1), String::from);
            (b["time"].as_f64().unwrap_or(0.0), ad)
        })
        .collect()
}

/// Dosya açılınca seçilecek izler (mpv kimlikleri)
#[derive(Debug, Default, PartialEq)]
pub struct Karar {
    /// None: kapalı
    pub altyazi: Option<String>,
    pub ikinci: Option<String>,
    /// None: mpv'nin seçimi kalsın
    pub ses: Option<String>,
}

/// Önce bu dosyada seçilen, sonra dizi klasöründe seçilen, sonra tercih dili
pub fn karar(izler: &[IzBilgisi], kayitli_alt: Option<&str>, kayitli_ses: Option<&str>, dizi: &Dizi, tercih: &str) -> Karar {
    let ses: Vec<&IzBilgisi> = izler.iter().filter(|z| z.tur == "audio").collect();
    let alt: Vec<&IzBilgisi> = izler.iter().filter(|z| z.tur == "sub").collect();
    let ses_secimi = kayitli_ses
        .and_then(|k| ses.iter().find(|z| z.id.to_string() == k).copied())
        .or_else(|| dizi.ses.as_ref().and_then(|t| t.bul(ses.iter().copied())));
    let calan = ses_secimi.or_else(|| ses.iter().find(|z| z.secili).copied()).or(ses.first().copied());
    let altyazi = altyazi_karari(&alt, kayitli_alt, dizi, tercih, calan);
    let ikinci = dizi.ikinci.as_ref().and_then(|t| t.bul(alt.iter().copied().filter(|z| !z.resim()))).filter(|z| altyazi.is_none_or(|a| a.id != z.id));
    let kimlik = |z: &IzBilgisi| z.id.to_string();
    Karar { altyazi: altyazi.map(kimlik), ikinci: ikinci.map(kimlik), ses: ses_secimi.map(kimlik) }
}

fn altyazi_karari<'a>(alt: &[&'a IzBilgisi], kayitli: Option<&str>, dizi: &Dizi, tercih: &str, calan: Option<&IzBilgisi>) -> Option<&'a IzBilgisi> {
    if let Some(k) = kayitli {
        if k == "no" {
            return None;
        }
        if let Some(z) = alt.iter().find(|z| z.dis.as_deref() == Some(k) || (z.dis.is_none() && z.id.to_string() == k)) {
            return Some(z);
        }
    }
    if let Some(t) = &dizi.altyazi {
        if t.kapali {
            return None;
        }
        if let Some(z) = t.bul(alt.iter().copied()) {
            return Some(z);
        }
    }
    let dil = |z: &IzBilgisi| ayni_dil(&z.dil, tercih);
    // Yandaki dosyayı oraya kullanıcı koymuş: önce tercih dilindeki, sonra dili bilinmeyen
    alt.iter()
        .find(|z| z.dis.is_some() && dil(z))
        .or_else(|| alt.iter().find(|z| z.dis.is_some() && z.dil.is_empty()))
        .or_else(|| {
            // ses zaten o dildeyse gömülü tam altyazı açılmaz, yalnız "zorunlu" olan
            let ayni = calan.is_some_and(dil);
            alt.iter().find(|z| dil(z) && z.zorunlu == ayni).or_else(|| alt.iter().find(|z| !ayni && dil(z)))
        })
        .copied()
}

/// İkinci altyazı açılınca ilk seçilecek: asıldan başka dildeki, yoksa başka herhangi biri
pub fn ikinci_onerisi(izler: &[IzBilgisi]) -> Option<&IzBilgisi> {
    let asil = izler.iter().find(|z| z.tur == "sub" && z.secili);
    let alt = || izler.iter().filter(|z| z.tur == "sub" && !z.secili && !z.resim());
    alt().find(|z| asil.is_none_or(|a| !ayni_dil(&a.dil, &z.dil))).or_else(|| alt().next())
}

pub fn kanal_adi(n: i64) -> String {
    match n {
        0 => String::new(),
        1 => "mono".into(),
        2 => "stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} kanal"),
    }
}

pub fn kod_adi(k: &str) -> String {
    match k {
        "h264" => "H.264".into(),
        "hevc" => "H.265 (HEVC)".into(),
        "av1" => "AV1".into(),
        "vp9" => "VP9".into(),
        "vp8" => "VP8".into(),
        "mpeg4" => "MPEG-4".into(),
        "mpeg2video" => "MPEG-2".into(),
        "subrip" => "SRT".into(),
        "ass" | "ssa" => "ASS".into(),
        "webvtt" => "VTT".into(),
        "hdmv_pgs_subtitle" => "PGS".into(),
        "dvd_subtitle" => "VobSub".into(),
        "mov_text" => "MP4 metni".into(),
        "eac3" => "E-AC-3".into(),
        "ac3" => "AC-3".into(),
        "dts" => "DTS".into(),
        k => k.to_uppercase(),
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::dizi::IzTercihi;

    fn z(id: i64, tur: &str, dil: &str, dis: Option<&str>, secili: bool) -> IzBilgisi {
        IzBilgisi { id, tur: tur.into(), dil: dil.into(), dis: dis.map(String::from), secili, ..Default::default() }
    }

    fn alt(v: &[IzBilgisi], kayitli: Option<&str>, tercih: &str) -> Option<String> {
        karar(v, kayitli, None, &Dizi::default(), tercih).altyazi
    }

    #[test]
    fn turkce_altyazi_once() {
        let v = [z(1, "audio", "jpn", None, true), z(1, "sub", "eng", None, false), z(2, "sub", "tur", None, false)];
        assert_eq!(alt(&v, None, "tr").as_deref(), Some("2"));
        assert_eq!(alt(&v, None, "en").as_deref(), Some("1"));
        assert_eq!(alt(&v, None, ""), None);
    }

    #[test]
    fn yandaki_dosya_gomuluden_once() {
        let v = [z(1, "sub", "tur", None, false), z(2, "sub", "tr", Some("/a.srt"), false)];
        assert_eq!(alt(&v, None, "tr").as_deref(), Some("2"));
        assert_eq!(alt(&v, Some("1"), "tr").as_deref(), Some("1"));
        assert_eq!(alt(&v, Some("/a.srt"), "tr").as_deref(), Some("2"));
        assert_eq!(alt(&v, Some("no"), "tr"), None);
    }

    #[test]
    fn turkce_dublajda_altyazi_kapali() {
        let v = [z(1, "audio", "tur", None, true), z(1, "sub", "tur", None, false)];
        assert_eq!(alt(&v, None, "tr"), None);
        // dizide elle açıldıysa öteki bölümlerde de açık
        let d = Dizi { altyazi: Some(IzTercihi::izden(&v[1])), ..Default::default() };
        assert_eq!(karar(&v, None, None, &d, "tr").altyazi.as_deref(), Some("1"));
    }

    #[test]
    fn dizide_secilenler() {
        let v = [z(1, "audio", "tur", None, true), z(2, "audio", "jpn", None, false), z(1, "sub", "tur", None, false), z(2, "sub", "eng", None, false)];
        let d = Dizi { ses: Some(IzTercihi::izden(&v[1])), ikinci: Some(IzTercihi::izden(&v[3])), ..Default::default() };
        let k = |a: &str, i: Option<&str>| Karar { altyazi: Some(a.into()), ikinci: i.map(String::from), ses: Some("2".into()) };
        assert_eq!(karar(&v, None, None, &d, "tr"), k("1", Some("2")));
        // aynı iz iki yerde birden gösterilmez
        assert_eq!(karar(&v, Some("2"), None, &d, "tr"), k("2", None));
        let kapali = Dizi { altyazi: Some(IzTercihi::kapali()), ..Default::default() };
        assert_eq!(karar(&v, None, None, &kapali, "tr"), Karar::default());
        // bu dosyada seçilen diziden önce gelir
        assert_eq!(karar(&v, Some("1"), Some("1"), &kapali, "tr").altyazi.as_deref(), Some("1"));
    }

    #[test]
    fn ikinci_baska_dilden() {
        let v = [z(1, "sub", "tur", None, true), z(2, "sub", "tur", None, false), z(3, "sub", "eng", None, false)];
        assert_eq!(ikinci_onerisi(&v).map(|z| z.id), Some(3));
        assert_eq!(ikinci_onerisi(&v[..2]).map(|z| z.id), Some(2));
        assert!(ikinci_onerisi(&v[..1]).is_none());
    }

    #[test]
    fn mpv_listeleri() {
        let v = izleri_coz(
            r#"[{"id":1,"type":"video","codec":"h264","ff-index":0},{"id":2,"type":"sub","lang":"tur","external":true,"external-filename":"/a.srt","selected":true,"main-selection":1},{"id":1,"type":"audio","selected":true,"main-selection":0,"demux-channels":"5.1(side)"}]"#,
        );
        assert_eq!((v.len(), v[1].dis.as_deref(), v[1].secili, v[1].ikinci), (3, Some("/a.srt"), false, true));
        assert_eq!((v[2].secili, v[2].duzen.as_str(), v[0].akis), (true, "5.1(side)", Some(0)));
        assert_eq!(bolumleri_oku(r#"[{"title":"","time":0},{"title":"Liman","time":12.5}]"#), [(0.0, "1. bölüm".into()), (12.5, "Liman".into())]);
        assert!(izleri_coz("").is_empty());
    }
}
