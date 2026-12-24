// Yandaki altyazı dosyaları: bulma, dil ve harf kodlaması tespiti (eski Türkçe altyazılar windows-1254).

use crate::siralama::{dogal, dosya_adi, uzanti};
use std::path::{Path, PathBuf};

const ALTYAZI: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx", "smi", "mks"];
const IKILI: &[&str] = &["sup", "idx", "mks"];

pub fn altyazi_mi(yol: &Path) -> bool {
    ALTYAZI.contains(&uzanti(yol).as_str())
}

/// Metnin kodlaması: None ise mpv kendi okur (UTF-8, UTF-16, ikili altyazı); Some: iconv adı
pub fn kodlama(bayt: &[u8]) -> Option<&'static str> {
    if bayt.starts_with(&[0xff, 0xfe]) || bayt.starts_with(&[0xfe, 0xff]) || std::str::from_utf8(bayt).is_ok() {
        return None;
    }
    // Okuma sınırı bir UTF-8 harfini ortadan kesmiş olabilir
    if let Err(h) = std::str::from_utf8(bayt)
        && h.error_len().is_none()
    {
        return None;
    }
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(bayt, true);
    let tahmin = d.guess(Some(b"tr"), chardetng::Utf8Detection::Deny);
    let ad = tahmin.name();
    // Kısa ya da az aksanlı metinde Batı Avrupa sanılabilir: ğ ş ı İ Ş Ğ baytları Türkçe metinde sık,
    // 1252'deki karşılıkları (ð þ ý Ý Þ Ð) neredeyse hiç geçmez
    if ad == "windows-1252" && bayt.iter().any(|b| matches!(b, 0xf0 | 0xfe | 0xfd | 0xdd | 0xde | 0xd0)) {
        return Some("windows-1254");
    }
    Some(ad)
}

fn metne_cevir(bayt: &[u8]) -> String {
    let kod = kodlama(bayt).and_then(|a| encoding_rs::Encoding::for_label(a.as_bytes())).unwrap_or(encoding_rs::UTF_8);
    kod.decode(bayt).0.into_owned()
}

/// Metin Türkçe mi: sık geçen Türkçe sözcüklerin payı
fn turkce_mi(metin: &str) -> bool {
    const SIK: &[&str] = &[
        "bir", "ve", "bu", "ne", "için", "değil", "var", "yok", "evet", "hayır", "ama", "çok", "daha", "ben", "sen",
        "biz", "siz", "mi", "mı", "mu", "mü", "gibi", "şey", "şimdi", "neden", "nasıl", "kadar", "bana", "sana",
    ];
    let (mut hepsi, mut sayi) = (0, 0);
    for s in metin.split(|c: char| !c.is_alphabetic()).filter(|s| !s.is_empty()).take(4000) {
        hepsi += 1;
        if SIK.contains(&s.to_lowercase().as_str()) {
            sayi += 1;
        }
    }
    hepsi >= 4 && sayi * 14 >= hepsi
}

#[derive(Debug, Clone, PartialEq)]
pub struct Yandaki {
    pub yol: PathBuf,
    /// mpv'nin sub-codepage değeri
    pub kodlama: Option<&'static str>,
    /// "tr", "en"… (dosya adından ya da metinden)
    pub dil: Option<String>,
}

/// Bir altyazı dosyasını inceler
pub fn incele(yol: &Path) -> Yandaki {
    use std::io::Read;
    let ikili = IKILI.contains(&uzanti(yol).as_str());
    let mut bayt = Vec::new();
    if !ikili && let Ok(d) = std::fs::File::open(yol) {
        let _ = d.take(512 * 1024).read_to_end(&mut bayt);
    }
    let dil = addaki_dil(yol).or_else(|| turkce_mi(&metne_cevir(&bayt)).then(|| "tr".to_string()));
    Yandaki { yol: yol.to_path_buf(), kodlama: if ikili { None } else { kodlama(&bayt) }, dil }
}

/// "Film.tr.srt", "Film_Türkçe.srt" → tr
fn addaki_dil(yol: &Path) -> Option<String> {
    let ad = yol.file_stem()?.to_string_lossy().to_lowercase();
    let mut p = ad.rsplit(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty());
    for _ in 0..2 {
        let s = p.next()?;
        if let Some(d) = kisa_dil(s) {
            return Some(d.to_string());
        }
    }
    None
}

/// Dil kodunu iki harfliye indirir
pub fn kisa_dil(kod: &str) -> Option<&'static str> {
    Some(match kod.to_lowercase().split(['-', '_']).next().unwrap_or("") {
        "tr" | "tur" | "türkçe" | "turkce" | "turkish" => "tr",
        "en" | "eng" | "english" | "ingilizce" => "en",
        "de" | "ger" | "deu" | "german" | "almanca" => "de",
        "fr" | "fre" | "fra" | "french" | "fransızca" => "fr",
        "es" | "spa" | "spanish" => "es",
        "it" | "ita" | "italian" => "it",
        "ja" | "jpn" | "japanese" | "japonca" => "ja",
        "ko" | "kor" | "korean" => "ko",
        "zh" | "chi" | "zho" | "chinese" => "zh",
        "ru" | "rus" | "russian" => "ru",
        "ar" | "ara" | "arabic" => "ar",
        "pt" | "por" | "portuguese" => "pt",
        "nl" | "dut" | "nld" => "nl",
        "az" | "aze" => "az",
        "ku" | "kur" => "ku",
        "el" | "gre" | "ell" => "el",
        "pl" | "pol" => "pl",
        "uk" | "ukr" => "uk",
        "fa" | "per" | "fas" => "fa",
        "hi" | "hin" => "hi",
        _ => return None,
    })
}

/// Ekranda gösterilecek dil adı
pub fn dil_adi(kod: &str) -> String {
    match kisa_dil(kod) {
        Some("tr") => "Türkçe",
        Some("en") => "İngilizce",
        Some("de") => "Almanca",
        Some("fr") => "Fransızca",
        Some("es") => "İspanyolca",
        Some("it") => "İtalyanca",
        Some("ja") => "Japonca",
        Some("ko") => "Korece",
        Some("zh") => "Çince",
        Some("ru") => "Rusça",
        Some("ar") => "Arapça",
        Some("pt") => "Portekizce",
        Some("nl") => "Felemenkçe",
        Some("az") => "Azerbaycanca",
        Some("ku") => "Kürtçe",
        Some("el") => "Yunanca",
        Some("pl") => "Lehçe",
        Some("uk") => "Ukraynaca",
        Some("fa") => "Farsça",
        Some("hi") => "Hintçe",
        _ => return kod.to_string(),
    }
    .to_string()
}

/// Videonun yanındaki (ve Altyazı / Subs klasörlerindeki) altyazılar; videonun adıyla başlayanlar
pub fn yandakiler(video: &Path) -> Vec<Yandaki> {
    let (Some(klasor), Some(govde)) = (video.parent(), video.file_stem()) else { return Vec::new() };
    let govde = govde.to_string_lossy().to_lowercase();
    let mut klasorler = vec![klasor.to_path_buf()];
    if let Ok(g) = std::fs::read_dir(klasor) {
        klasorler.extend(g.flatten().map(|g| g.path()).filter(|y| {
            matches!(dosya_adi(y).to_lowercase().as_str(), "altyazı" | "altyazi" | "altyazılar" | "subs" | "sub" | "subtitles")
                && y.is_dir()
        }));
    }
    let mut v: Vec<PathBuf> = klasorler
        .iter()
        .filter_map(|k| std::fs::read_dir(k).ok())
        .flat_map(|g| g.flatten().map(|g| g.path()))
        .filter(|y| altyazi_mi(y) && eslesir(&govde, y))
        .collect();
    // .idx + .sub çiftinde yalnız .idx açılır
    let idxler: Vec<PathBuf> = v.iter().filter(|y| uzanti(y) == "idx").map(|y| y.with_extension("sub")).collect();
    v.retain(|y| !idxler.contains(y));
    v.sort_by(|a, b| dogal(&dosya_adi(a), &dosya_adi(b)));
    v.truncate(24);
    v.iter().map(|y| incele(y)).collect()
}

/// "film" ↔ "film.srt", "film.tr.srt"; "bölüm 1" ile "bölüm 10.srt" eşleşmez
fn eslesir(govde: &str, altyazi: &Path) -> bool {
    let Some(a) = altyazi.file_stem().map(|a| a.to_string_lossy().to_lowercase()) else { return false };
    a.strip_prefix(govde).is_some_and(|k| k.chars().next().is_none_or(|c| !c.is_alphanumeric()))
}

#[cfg(test)]
mod testler {
    use super::*;

    const TR: &str = "Şimdi gitmemiz gerekiyor, değil mi?\nHayır, ışığı söndürme. Çok güzel bir akşam için geldik.\nİyi geceler, Ağabey.";

    #[test]
    fn windows_1254() {
        let (b, _, kayip) = encoding_rs::WINDOWS_1254.encode(TR);
        assert!(!kayip);
        assert_eq!(kodlama(&b), Some("windows-1254"));
        assert_eq!(metne_cevir(&b), TR);
    }

    #[test]
    fn kisa_1254() {
        for m in ["Işık söndü.", "Hoş geldin", "Ağaç", "İyi akşamlar"] {
            let (b, ..) = encoding_rs::WINDOWS_1254.encode(m);
            assert_eq!(kodlama(&b), Some("windows-1254"), "{m}");
        }
    }

    #[test]
    fn utf8_dokunulmaz() {
        assert_eq!(kodlama(TR.as_bytes()), None);
        assert_eq!(kodlama(b"Hello there"), None);
        // harfin ortasında kesilmiş
        assert_eq!(kodlama(&"şş".as_bytes()[..3]), None);
        assert_eq!(kodlama(&[0xff, 0xfe, b'a', 0]), None);
    }

    #[test]
    fn baska_kodlama() {
        let (b, ..) = encoding_rs::WINDOWS_1251.encode("Привет, как дела? Сегодня очень хорошая погода, правда?");
        assert_eq!(kodlama(&b), Some("windows-1251"));
    }

    #[test]
    fn dil_tespiti() {
        assert!(turkce_mi(TR));
        assert!(!turkce_mi("We have to go now, right? No, do not turn off the light. It is a beautiful evening."));
        assert_eq!(addaki_dil(Path::new("/a/Film.2024.tr.srt")).as_deref(), Some("tr"));
        assert_eq!(addaki_dil(Path::new("/a/Film_Turkish_forced.srt")).as_deref(), Some("tr"));
        assert_eq!(addaki_dil(Path::new("/a/Film.eng.srt")).as_deref(), Some("en"));
        assert_eq!(addaki_dil(Path::new("/a/Film 2024.srt")), None);
        assert_eq!(dil_adi("jpn"), "Japonca");
        assert_eq!(dil_adi("en-US"), "İngilizce");
        assert_eq!(dil_adi("xx"), "xx");
    }

    #[test]
    fn eslesme() {
        assert!(eslesir("bölüm 1", Path::new("/a/Bölüm 1.srt")));
        assert!(eslesir("bölüm 1", Path::new("/a/Bölüm 1.tr.ass")));
        assert!(!eslesir("bölüm 1", Path::new("/a/Bölüm 10.srt")));
        assert!(!eslesir("bölüm 1", Path::new("/a/Bölüm 2.srt")));
    }
}
