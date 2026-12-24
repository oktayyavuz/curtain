// Video bitince ne olacağı: yineleme düğmesi ve "Video bitince" ayarı.

use crate::siralama::dizi_anahtari;

/// Yineleme: 0 kapalı, 1 bu video, 2 klasör (MPRIS'teki None, Track, Playlist)
pub const KAPALI: i32 = 0;
pub const VIDEO: i32 = 1;
pub const KLASOR: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sonra {
    Git(usize),
    /// Son bölüm de bitti: bölümler görünsün
    Klasore,
    /// Son karede bekler
    Dur,
}

/// Düğmeye basılmadıysa yineleme ayara göre başlar
pub fn varsayilan_dongu(bolumlu: bool, yerel: bool, tek: &str, bolum: &str) -> i32 {
    // biten canlı yayın baştan açılmasın diye adresler kendiliğinden yinelenmez
    let bastan = if bolumlu { bolum == "bastan" } else { tek == "bastan" && yerel };
    if bastan { VIDEO } else { KAPALI }
}

/// Düğmeye basınca sıradaki durum; tek videoda klasör seçeneği yok
pub fn sonraki_dongu(simdi: i32, n: usize) -> i32 {
    (simdi + 1) % if n > 1 { 3 } else { 2 }
}

/// `sonraki`: ardından oynayacak bölüm, varsa
pub fn karar(i: usize, n: usize, sonraki: Option<usize>, dongu: i32, bolumlu: bool, bolum: &str) -> Sonra {
    match dongu {
        VIDEO => Sonra::Git(i),
        KLASOR => Sonra::Git(if i + 1 < n { i + 1 } else { 0 }),
        _ if bolumlu && bolum == "siradaki" => sonraki.map_or(Sonra::Klasore, Sonra::Git),
        _ => Sonra::Dur,
    }
}

/// Yinelenen video başa döndü mü (mpv bunu ayrıca haber vermez)
pub fn basa_sardi(onceki: f64, simdi: f64, sure: f64) -> bool {
    sure > 0.0 && onceki >= sure - (sure * 0.5).min(3.0) && simdi < sure * 0.5 && simdi < onceki
}

/// Adı "Dizi 3", "S01E04" gibi kısa bir sayı taşıyan dosya bölüm olabilir; tarihli telefon videosu olamaz
fn numarali(adres: &str) -> bool {
    let ad = adres.rsplit('/').next().unwrap_or(adres);
    let sayi: String = ad.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    (1..=4).contains(&sayi.len())
}

/// Tek dosya olarak açılan videonun klasörde öteki bölümleri var mı
pub fn dizide_mi(liste: &[String], i: usize) -> bool {
    liste.get(i).is_some_and(|a| liste.iter().enumerate().any(|(j, b)| i != j && ayni_dizi(a, b)))
}

pub fn ayni_dizi(a: &str, b: &str) -> bool {
    numarali(a) && numarali(b) && dizi_anahtari(a) == dizi_anahtari(b)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ayardan_gelen_yineleme() {
        assert_eq!(varsayilan_dongu(false, true, "bastan", "siradaki"), VIDEO);
        assert_eq!(varsayilan_dongu(false, true, "dur", "siradaki"), KAPALI);
        assert_eq!(varsayilan_dongu(false, false, "bastan", "siradaki"), KAPALI);
        assert_eq!(varsayilan_dongu(true, true, "bastan", "siradaki"), KAPALI);
        assert_eq!(varsayilan_dongu(true, true, "dur", "bastan"), VIDEO);
    }

    #[test]
    fn dugme_sirasi() {
        assert_eq!([0, 1, 2].map(|d| sonraki_dongu(d, 5)), [1, 2, 0]);
        assert_eq!([0, 1, 2].map(|d| sonraki_dongu(d, 1)), [1, 0, 1]);
    }

    #[test]
    fn bitince() {
        // klasörde: sıradaki, son bölümden sonra klasör
        assert_eq!(karar(0, 3, Some(1), KAPALI, true, "siradaki"), Sonra::Git(1));
        assert_eq!(karar(2, 3, None, KAPALI, true, "siradaki"), Sonra::Klasore);
        assert_eq!(karar(0, 3, Some(1), KAPALI, true, "dur"), Sonra::Dur);
        // "bastan" ayarı düğmeyle kapatılmış
        assert_eq!(karar(0, 3, Some(1), KAPALI, true, "bastan"), Sonra::Dur);
        // tek video
        assert_eq!(karar(0, 1, None, KAPALI, false, "siradaki"), Sonra::Dur);
        assert_eq!(karar(1, 3, Some(2), KAPALI, false, "siradaki"), Sonra::Dur);
        // klasörü yinele: sondan başa
        assert_eq!(karar(1, 3, Some(2), KLASOR, true, "dur"), Sonra::Git(2));
        assert_eq!(karar(2, 3, None, KLASOR, true, "dur"), Sonra::Git(0));
        assert_eq!(karar(0, 1, None, KLASOR, false, "dur"), Sonra::Git(0));
        assert_eq!(karar(1, 3, Some(2), VIDEO, true, "siradaki"), Sonra::Git(1));
    }

    #[test]
    fn basa_donus() {
        assert!(basa_sardi(99.6, 0.1, 100.0));
        assert!(basa_sardi(0.9, 0.0, 1.0));
        // ortadan başa sarmak bitirmek değildir
        assert!(!basa_sardi(60.0, 0.0, 100.0));
        assert!(!basa_sardi(99.0, 99.4, 100.0));
        assert!(!basa_sardi(99.0, 80.0, 100.0));
        assert!(!basa_sardi(5.0, 0.0, 0.0));
    }

    #[test]
    fn bolum_ya_da_tek() {
        let l = |v: &[&str]| v.iter().map(|a| format!("/v/{a}")).collect::<Vec<_>>();
        assert!(dizide_mi(&l(&["Dizi S01E01.mkv", "Dizi S01E02.mkv"]), 0));
        assert!(dizide_mi(&l(&["1. Çöl.mkv", "2. Kıyı.mkv"]), 1));
        assert!(!dizide_mi(&l(&["Dalga.mkv", "Kum.mkv"]), 0));
        assert!(!dizide_mi(&l(&["Dalga.mkv", "Dizi 1.mkv", "Dizi 2.mkv"]), 0));
        assert!(!dizide_mi(&l(&["VID_20240101_120000.mp4", "VID_20240102_120000.mp4"]), 0));
        assert!(!dizide_mi(&l(&["Dalga.mkv"]), 0));
    }
}
