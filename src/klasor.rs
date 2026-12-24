// Klasör görünümü: hangi bölümden sürülecek, ne kadarı izlendi.

use crate::gecmis::{Kayit, devam_noktasi};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Oneri {
    /// Hiç izlenmemiş
    Bastan,
    /// Yarım kalan bölüm
    Kaldigin,
    /// Son izlenen bitmiş, sıradaki
    Siradaki,
    /// Hepsi bitmiş
    Bitti,
}

/// Öne konacak bölüm: en son izlenen; o bittiyse ondan sonraki ilk izlenmemiş. Açılamayan dosya öne konmaz
pub fn oneri(kayitlar: &[Option<&Kayit>], bozuk: impl Fn(usize) -> bool) -> (usize, Oneri) {
    let bitmis = |i: usize| kayitlar[i].is_some_and(|k| k.bitti);
    let n = kayitlar.len();
    let son = (0..n).filter(|i| kayitlar[*i].is_some_and(|k| k.zaman > 0 || k.bitti)).max_by_key(|i| (kayitlar[*i].map_or(0, |k| k.zaman), *i));
    let Some(son) = son else { return ((0..n).find(|i| !bozuk(*i)).unwrap_or(0), Oneri::Bastan) };
    if !bitmis(son) {
        let yarim = kayitlar[son].is_some_and(|k| devam_noktasi(k).is_some());
        return (son, if yarim { Oneri::Kaldigin } else { Oneri::Siradaki });
    }
    match (son + 1..n).chain(0..son).find(|i| !bitmis(*i) && !bozuk(*i)) {
        Some(i) => (i, if kayitlar[i].is_some_and(|k| devam_noktasi(k).is_some()) { Oneri::Kaldigin } else { Oneri::Siradaki }),
        None => (0, Oneri::Bitti),
    }
}

/// "12 bölüm, 3 izlendi"
pub fn ozet(n: usize, izlenen: usize) -> String {
    match izlenen {
        0 => format!("{n} video"),
        i if i == n => format!("{n} video, hepsi izlendi"),
        i => format!("{n} video, {i} izlendi"),
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn k(zaman: u64, konum: f64, bitti: bool) -> Kayit {
        Kayit { zaman, konum, sure: 1000.0, bitti, ..Default::default() }
    }

    fn sor(v: &[Option<Kayit>]) -> (usize, Oneri) {
        oneri(&v.iter().map(Option::as_ref).collect::<Vec<_>>(), |_| false)
    }

    #[test]
    fn acilamayan_one_konmaz() {
        let bitti = k(5, 999.0, true);
        assert_eq!(oneri(&[None, None, None], |i| i < 2), (2, Oneri::Bastan));
        assert_eq!(oneri(&[None, None], |_| true), (0, Oneri::Bastan));
        assert_eq!(oneri(&[Some(&bitti), None, None], |i| i == 1), (2, Oneri::Siradaki));
        assert_eq!(oneri(&[Some(&bitti), None], |i| i == 1), (0, Oneri::Bitti));
    }

    #[test]
    fn kalinan_bolum() {
        assert_eq!(sor(&[None, None]), (0, Oneri::Bastan));
        assert_eq!(sor(&[Some(k(5, 999.0, true)), Some(k(9, 400.0, false)), None]), (1, Oneri::Kaldigin));
        assert_eq!(sor(&[Some(k(5, 999.0, true)), None, None]), (1, Oneri::Siradaki));
        // son izlenen bitti, sonrakiler de izlenmiş: başa dönüp ilk izlenmemiş
        assert_eq!(sor(&[None, Some(k(9, 999.0, true)), Some(k(5, 999.0, true))]), (0, Oneri::Siradaki));
        assert_eq!(sor(&[Some(k(1, 999.0, true)), Some(k(2, 999.0, true))]), (0, Oneri::Bitti));
        // açılıp hemen kapatılan bölüm "kaldığın yer" sayılmaz ama öne konur
        assert_eq!(sor(&[None, Some(k(3, 2.0, false))]), (1, Oneri::Siradaki));
        // elle işaretlenenlerin zamanı yok: son işaretliden sonraki
        assert_eq!(sor(&[Some(k(0, 0.0, true)), Some(k(0, 0.0, true)), None]), (2, Oneri::Siradaki));
        // işareti kaldırılan, hiç izlenmemiş gibidir
        assert_eq!(sor(&[Some(k(0, 0.0, false)), None]), (0, Oneri::Bastan));
    }

    #[test]
    fn ozetler() {
        assert_eq!(ozet(3, 0), "3 video");
        assert_eq!(ozet(3, 1), "3 video, 1 izlendi");
        assert_eq!(ozet(3, 3), "3 video, hepsi izlendi");
    }
}
