// Ana ekranın zemini öndeki karenin renginden gelir: karenin baskın tonu, çok koyu.

use crate::onizleme::Kare;

/// Karenin tonunda koyu zemin rengi. Renksiz karede nötr kalır
pub fn zemin(k: &Kare) -> [u8; 3] {
    // canlı pikseller sonucu daha çok belirler, siyahlar ve beyazlar neredeyse hiç
    let mut t = [0f64; 3];
    let mut agirlik = 0.0;
    let adim = (k.as_slice().len() / 4000).max(1);
    for p in k.as_slice().iter().step_by(adim) {
        let v = [p.r, p.g, p.b].map(|x| x as f64 / 255.0);
        let (buyuk, kucuk) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
        let a = (buyuk - kucuk) * buyuk + 0.004;
        for i in 0..3 {
            t[i] += v[i] * a;
        }
        agirlik += a;
    }
    if agirlik <= 0.0 {
        return NOTR;
    }
    let t = t.map(|x| x / agirlik);
    let buyuk = t[0].max(t[1]).max(t[2]).max(0.001);
    // ton kalır, doygunluk sınırlanır, parlaklık sabitlenir: yazı her karede okunur
    let orta = (t[0] + t[1] + t[2]) / 3.0;
    let pay = (0.45 * orta / (buyuk - orta).max(0.001)).min(1.0);
    let t = t.map(|x| orta + (x - orta) * pay);
    let isik = 0.2126 * t[0] + 0.7152 * t[1] + 0.0722 * t[2];
    t.map(|x| (x / isik.max(0.001) * ISIK * 255.0).round().clamp(0.0, 60.0) as u8)
}

const ISIK: f64 = 0.078;
pub const NOTR: [u8; 3] = [18, 19, 22];

/// Karenin ortalama parlaklığı (0..255): geçiş karartmasına denk gelen kare seçilmesin
pub fn parlaklik(k: &Kare) -> f64 {
    let adim = (k.as_slice().len() / 4000).max(1);
    let (mut t, mut n) = (0.0, 0.0);
    for p in k.as_slice().iter().step_by(adim) {
        t += 0.2126 * p.r as f64 + 0.7152 * p.g as f64 + 0.0722 * p.b as f64;
        n += 1.0;
    }
    if n > 0.0 { t / n } else { 0.0 }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn duz(r: u8, g: u8, b: u8) -> Kare {
        Kare::clone_from_slice(&[r, g, b].repeat(64), 8, 8)
    }

    #[test]
    fn zemin_koyu_ve_tonunda() {
        let z = zemin(&duz(230, 120, 40));
        assert!(z[0] > z[1] && z[1] > z[2], "{z:?}");
        for k in [duz(255, 0, 0), duz(0, 0, 255), duz(0, 255, 0), duz(255, 255, 255), duz(0, 0, 0), duz(3, 200, 190)] {
            let z = zemin(&k);
            assert!(z.iter().all(|x| *x <= 60), "{z:?}");
        }
        // gri kare renk vermez
        let z = zemin(&duz(128, 128, 128));
        assert!(z[0].abs_diff(z[2]) <= 1);
    }

    #[test]
    fn karanlik_kare() {
        assert!(parlaklik(&duz(4, 4, 4)) < 14.0);
        assert!(parlaklik(&duz(90, 90, 90)) > 80.0);
    }
}
