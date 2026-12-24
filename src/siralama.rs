// Klasördeki videolar: doğal sıra (Bölüm 2 < Bölüm 10), Türkçe harf sırası, uzantı süzgeci.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "m2ts", "mts", "mpg", "mpeg", "wmv", "flv", "ogv", "ogm", "3gp",
    "vob", "divx", "asf", "rmvb", "rm", "mxf", "y4m", "m2v", "f4v",
];

pub fn uzanti(yol: &Path) -> String {
    yol.extension().map(|u| u.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn video_mu(yol: &Path) -> bool {
    VIDEO.contains(&uzanti(yol).as_str())
}

/// Aynı dizinin bölümlerinde ortak olan anahtar: klasör ve adın ilk sayıya kadarki kısmı.
/// Böylece karışık bir klasördeki filmler birbirinin seçimini almaz.
pub fn dizi_anahtari(adres: &str) -> String {
    let (klasor, ad) = adres.rsplit_once('/').unwrap_or(("", adres));
    let govde = ad.rsplit_once('.').map_or(ad, |(g, _)| g);
    let bas: String = kucult(govde).into_iter().take_while(|c| !c.is_ascii_digit()).collect();
    // "Dizi.S01" ile "Dizi S01" aynı dizi
    let sozler: Vec<&str> = bas.split(|c: char| !c.is_alphabetic()).filter(|s| !s.is_empty()).collect();
    format!("{klasor}/{}", sozler.join(" "))
}

/// Türkçe alfabedeki sıra; q, w, x yakın komşularının yanına konur
fn harf(c: char) -> (u32, u32) {
    const SIRA: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";
    match SIRA.chars().position(|h| h == c) {
        Some(i) => (2, i as u32),
        None if c.is_alphabetic() => (3, c as u32),
        // boşluk ve noktalama aynı sayılır: "Dizi.1.mkv" ile "Dizi 1.mkv" yan yana gelir
        None => (0, 0),
    }
}

fn kucult(s: &str) -> Vec<char> {
    let mut v = Vec::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'I' => v.push('ı'),
            'İ' => v.push('i'),
            // macOS'tan gelen ayrık yazımda harfin üstündeki işaretler
            '\u{0300}'..='\u{036f}' => match (v.last().copied(), c) {
                (Some('g'), '\u{0306}') => *v.last_mut().unwrap() = 'ğ',
                (Some('s'), '\u{0327}') => *v.last_mut().unwrap() = 'ş',
                (Some('c'), '\u{0327}') => *v.last_mut().unwrap() = 'ç',
                (Some('o'), '\u{0308}') => *v.last_mut().unwrap() = 'ö',
                (Some('u'), '\u{0308}') => *v.last_mut().unwrap() = 'ü',
                (Some('ı'), '\u{0307}') => *v.last_mut().unwrap() = 'i',
                _ => {}
            },
            c => v.extend(c.to_lowercase()),
        }
    }
    v
}

/// Sayı parçaları sayı değeriyle, kalanı Türkçe alfabeye göre karşılaştırılır
pub fn dogal(a: &str, b: &str) -> Ordering {
    let (x, y) = (kucult(a), kucult(b));
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let sayi = |v: &[char], bas: usize| {
                let son = v[bas..].iter().position(|c| !c.is_ascii_digit()).map_or(v.len(), |n| bas + n);
                let ilk = v[bas..son].iter().position(|c| *c != '0').map_or(son, |n| bas + n);
                (ilk, son)
            };
            let ((ai, as_), (bi, bs)) = (sayi(&x, i), sayi(&y, j));
            // baştaki sıfırlar atıldıktan sonra uzun olan büyüktür (taşma derdi yok)
            let s = (as_ - ai).cmp(&(bs - bi)).then_with(|| x[ai..as_].cmp(&y[bi..bs]));
            if s != Ordering::Equal {
                return s;
            }
            (i, j) = (as_, bs);
            continue;
        }
        let sinif = |c: char| if c.is_ascii_digit() { (1, 0) } else { harf(c) };
        match sinif(x[i]).cmp(&sinif(y[j])) {
            Ordering::Equal => {}
            s => return s,
        }
        i += 1;
        j += 1;
    }
    (x.len() - i).cmp(&(y.len() - j)).then_with(|| a.cmp(b))
}

pub fn dosya_adi(yol: &Path) -> String {
    yol.file_name().map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| yol.to_string_lossy().into_owned())
}

/// Ekranda görünen ad (uzantısız)
pub fn gorunen_ad(yol: &Path) -> String {
    yol.file_stem().map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| dosya_adi(yol))
}

/// Klasördeki videolar (alt klasörlere girmeden, gizli dosyalar hariç), doğal sırayla
pub fn klasordekiler(klasor: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(klasor)?
        .flatten()
        .filter(|g| !g.file_name().to_string_lossy().starts_with('.'))
        .map(|g| g.path())
        .filter(|y| video_mu(y) && !y.is_dir())
        .collect();
    v.sort_by(|a, b| dogal(&gorunen_ad(a), &gorunen_ad(b)).then_with(|| a.cmp(b)));
    Ok(v)
}

#[cfg(test)]
mod testler {
    use super::*;

    fn sirala(v: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = v.iter().map(|s| s.to_string()).collect();
        v.sort_by(|a, b| dogal(a, b));
        v
    }

    #[test]
    fn dizi_anahtarlari() {
        let a = dizi_anahtari;
        assert_eq!(a("/d/Bölüm 1.mkv"), a("/d/Bölüm 12.mp4"));
        assert_eq!(a("/d/[Grup] Dizi - 01 [1080p].mkv"), a("/d/[Grup] Dizi - 02 [720p].mkv"));
        assert_eq!(a("/d/Dizi.S01E01.Pilot.mkv"), a("/d/Dizi S02E05.mkv"));
        assert_eq!(a("/d/01 - Açılış.mkv"), a("/d/02 - Liman.mkv"));
        // karışık klasörde filmler ayrı
        assert_ne!(a("/d/Matrix 1999.mkv"), a("/d/Alien 1979.mkv"));
        assert_ne!(a("/d/Bölüm 1.mkv"), a("/e/Bölüm 1.mkv"));
        assert_eq!(a("https://a.b/dizi/bolum1.mp4"), "https://a.b/dizi/bolum");
    }

    #[test]
    fn sayilar_degerine_gore() {
        assert_eq!(sirala(&["Bölüm 10", "Bölüm 2", "Bölüm 1"]), ["Bölüm 1", "Bölüm 2", "Bölüm 10"]);
        assert_eq!(sirala(&["S01E10", "S01E9", "S02E01"]), ["S01E9", "S01E10", "S02E01"]);
        assert_eq!(sirala(&["x 010", "x 9"]), ["x 9", "x 010"]);
        // u64'e sığmayan sayılar
        assert_eq!(dogal("a99999999999999999999999", "a100000000000000000000000"), Ordering::Less);
    }

    #[test]
    fn turkce_harfler() {
        assert_eq!(sirala(&["Şeker", "Su", "Zeytin", "Çay", "Ceviz", "Dut"]), ["Ceviz", "Çay", "Dut", "Su", "Şeker", "Zeytin"]);
        assert_eq!(sirala(&["İzmir", "Isparta", "Iğdır"]), ["Iğdır", "Isparta", "İzmir"]);
        assert_eq!(dogal("BÖLÜM 2", "bölüm 10"), Ordering::Less);
        // ayrık yazım (ş = s + sedilla)
        assert_eq!(dogal("s\u{0327}eker", "tuz"), Ordering::Less);
        assert_eq!(dogal("su", "s\u{0327}eker"), Ordering::Less);
    }

    #[test]
    fn noktalama_bosluk_gibi() {
        assert_eq!(sirala(&["Dizi.10.mkv", "Dizi 2.mkv", "Dizi_1.mkv"]), ["Dizi_1.mkv", "Dizi 2.mkv", "Dizi.10.mkv"]);
        assert_eq!(dogal("Film", "Film 2"), Ordering::Less);
    }

    #[test]
    fn klasor_okuma() {
        let d = std::env::temp_dir().join(format!("curtain-sira-{}", std::process::id()));
        std::fs::create_dir_all(d.join("alt.mkv")).unwrap();
        for a in ["Bölüm 10.mkv", "Bölüm 2.MP4", "not.txt", ".gizli.mkv", "Bölüm 1.webm"] {
            std::fs::write(d.join(a), b"").unwrap();
        }
        let v: Vec<String> = klasordekiler(&d).unwrap().iter().map(|y| dosya_adi(y)).collect();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(v, ["Bölüm 1.webm", "Bölüm 2.MP4", "Bölüm 10.mkv"]);
    }
}
