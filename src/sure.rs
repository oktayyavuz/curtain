// Süre metinleri: "12.34", "1.02.05", kalan süre ve Türkçe ayrılma eki ("12.34'ten").

/// 754.0 → "12.34", 3725.0 → "1.02.05"
pub fn yaz(sn: f64) -> String {
    let t = if sn.is_finite() && sn > 0.0 { sn as u64 } else { 0 };
    let (s, d, k) = (t / 3600, t / 60 % 60, t % 60);
    if s > 0 { format!("{s}.{d:02}.{k:02}") } else { format!("{d}.{k:02}") }
}

/// "1 sa 12 dk kaldı", "8 dk kaldı", "40 sn kaldı"
pub fn kalan(sn: f64) -> String {
    let t = sn.max(0.0) as u64;
    match (t / 3600, t / 60 % 60) {
        (0, 0) => format!("{t} sn kaldı"),
        (0, d) => format!("{d} dk kaldı"),
        (s, 0) => format!("{s} sa kaldı"),
        (s, d) => format!("{s} sa {d} dk kaldı"),
    }
}

/// "45 dk", "1 sa 40 dk", "50 sn"
pub fn uzunluk(sn: f64) -> String {
    let t = sn.max(0.0).round() as u64;
    match (t / 3600, t / 60 % 60) {
        (0, 0) => format!("{t} sn"),
        (0, d) => format!("{d} dk"),
        (s, 0) => format!("{s} sa"),
        (s, d) => format!("{s} sa {d} dk"),
    }
}

/// Kesit uzunluğu: "8,4 saniye", "2 dk 5 sn"
pub fn saniye(sn: f64) -> String {
    if sn < 60.0 {
        format!("{} saniye", format!("{sn:.1}").trim_end_matches(".0").replace('.', ","))
    } else {
        let t = sn.round() as u64;
        format!("{} dk {} sn", t / 60, t % 60)
    }
}

/// Süre metninin son sayısının okunuşuna göre ayrılma eki: 12.34 (dört) → 'ten, 12.30 (otuz) → 'dan
pub fn ayrilma_eki(sn: f64) -> &'static str {
    let k = if sn.is_finite() && sn > 0.0 { sn as u64 % 60 } else { 0 };
    let son = if k.is_multiple_of(10) { k } else { k % 10 };
    match son {
        1 | 2 | 7 | 8 | 20 | 50 => "den",
        3..=5 => "ten",
        // sıfır, altı, dokuz, on, otuz, kırk
        0 | 6 | 9 | 10 | 30 => "dan",
        40 => "tan",
        _ => "dan",
    }
}

/// "12.34'ten devam ediyor"
pub fn devam_metni(sn: f64) -> String {
    format!("{}'{} devam ediyor", yaz(sn), ayrilma_eki(sn))
}

/// Hız: 1.0 → "1x", 1.25 → "1,25x"
pub fn hiz(h: f64) -> String {
    let s = format!("{h:.2}");
    format!("{}x", s.trim_end_matches('0').trim_end_matches('.').replace('.', ","))
}

/// Dosya boyutu: "1,4 GB"
pub fn boyut(b: u64) -> String {
    let b = b as f64;
    let (d, ad) = if b >= 1e9 { (b / 1e9, "GB") } else if b >= 1e6 { (b / 1e6, "MB") } else { (b / 1e3, "KB") };
    format!("{d:.1} {ad}").replace('.', ",")
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn uzunluklar() {
        assert_eq!(uzunluk(2580.4), "43 dk");
        assert_eq!(uzunluk(6000.0), "1 sa 40 dk");
        assert_eq!(uzunluk(50.0), "50 sn");
        assert_eq!(saniye(8.42), "8,4 saniye");
        assert_eq!(saniye(8.0), "8 saniye");
        assert_eq!(saniye(125.0), "2 dk 5 sn");
    }

    #[test]
    fn sure_bicimi() {
        assert_eq!(yaz(0.0), "0.00");
        assert_eq!(yaz(9.9), "0.09");
        assert_eq!(yaz(754.0), "12.34");
        assert_eq!(yaz(3725.4), "1.02.05");
        assert_eq!(yaz(f64::NAN), "0.00");
        assert_eq!(yaz(-3.0), "0.00");
    }

    #[test]
    fn kalan_sure() {
        assert_eq!(kalan(40.0), "40 sn kaldı");
        assert_eq!(kalan(480.0), "8 dk kaldı");
        assert_eq!(kalan(4320.0), "1 sa 12 dk kaldı");
        assert_eq!(kalan(7200.0), "2 sa kaldı");
    }

    #[test]
    fn ekler() {
        assert_eq!(devam_metni(754.0), "12.34'ten devam ediyor");
        assert_eq!(devam_metni(750.0), "12.30'dan devam ediyor");
        assert_eq!(devam_metni(760.0), "12.40'tan devam ediyor");
        assert_eq!(devam_metni(740.0), "12.20'den devam ediyor");
        assert_eq!(devam_metni(721.0), "12.01'den devam ediyor");
        assert_eq!(devam_metni(726.0), "12.06'dan devam ediyor");
        assert_eq!(devam_metni(720.0), "12.00'dan devam ediyor");
        assert_eq!(devam_metni(770.0), "12.50'den devam ediyor");
        assert_eq!(devam_metni(723.0), "12.03'ten devam ediyor");
    }

    #[test]
    fn hiz_ve_boyut() {
        assert_eq!(hiz(1.0), "1x");
        assert_eq!(hiz(1.25), "1,25x");
        assert_eq!(hiz(0.5), "0,5x");
        assert_eq!(boyut(1_400_000_000), "1,4 GB");
        assert_eq!(boyut(2_500), "2,5 KB");
    }
}
