// Ana ekranda ve klasör görünümünde önde duran video: büyük karesi, adı, kalan süresi, düğmesi.

use super::*;

#[derive(Default)]
pub(super) struct Onde {
    yol: String,
    /// Büyük kare geldi mi; gelene kadar küçük görsel durur
    kare: Option<Image>,
    /// Son istenen büyük karenin yeri (saniye; -1: kalınan yer yok)
    istenen: Option<f64>,
    /// Küçük görseli eksik olup bir kez istenmiş videolar
    kapaklar: HashSet<String>,
}

impl Uygulama {
    /// Ana ekran: kaldığın video önde, ötekiler altında
    pub fn sonlari_goster(&self) {
        let sonlar: Vec<(String, Kayit)> =
            self.gecmis.borrow().sonlar().into_iter().filter(|(a, _)| adres_mi(a) || Path::new(a).exists()).take(13).collect();
        self.eksik_kapaklari_iste(&sonlar);
        let onde = onde_duran(&sonlar);
        let kart = |(a, k): &(String, Kayit)| SonKart {
            ad: s(gorunen_ad(a)),
            alt: s(if k.bitti {
                "İzlendi".into()
            } else if k.sure > 0.0 {
                sure::kalan(k.sure - k.konum)
            } else {
                sure::yaz(k.konum)
            }),
            oran: if k.bitti { 1.0 } else if k.sure > 0.0 { (k.konum / k.sure) as f32 } else { 0.0 },
            bitti: k.bitti,
            gorsel: kapak_oku(&kapak_yolu(a)).map(Image::from_rgb8).unwrap_or_default(),
            anahtar: s(a),
        };
        let kartlar = sonlar.iter().enumerate().filter(|(i, _)| Some(*i) != onde).map(|(_, x)| kart(x)).collect();
        self.v(|v| {
            v.set_sonlar(model(kartlar));
            v.set_son_var(!sonlar.is_empty());
        });
        if self.klasor.borrow().is_some() {
            return;
        }
        match onde.map(|i| &sonlar[i]) {
            Some(x) => {
                let konum = devam_noktasi(&x.1);
                let (etiket, dugme) = if x.1.bitti { ("Son izlediğin", "Yeniden izle") } else { ("Kaldığın video", "Sürdür") };
                self.afisi_goster(&x.0, kart(x), etiket, dugme, konum.is_some(), konum.map(|t| t + 2.0));
            }
            None => {
                *self.afis.borrow_mut() = Onde::default();
                self.zemini_boya(renk::NOTR);
                self.v(|v| v.set_afis(Afis::default()));
            }
        }
    }

    /// Önbellek temizlenmişse görseller yeniden çekilir
    fn eksik_kapaklari_iste(&self, sonlar: &[(String, Kayit)]) {
        if !self.ayar.borrow().gecmis_tut {
            return;
        }
        for (a, k) in sonlar.iter().rev() {
            let hedef = kapak_yolu(a);
            if adres_mi(a) || hedef.exists() || !self.afis.borrow_mut().kapaklar.insert(a.clone()) {
                continue;
            }
            let t = if k.bitti || k.konum < 10.0 { (k.sure * 0.2).min(120.0) } else { k.konum };
            self.onizleyici().iste(Istek::Kapak { yol: a.clone(), t, hedef });
        }
    }

    pub(super) fn afisi_goster(&self, yol: &str, kart: SonKart, etiket: &str, dugme: &str, yarim: bool, konum: Option<f64>) {
        let ayni = self.afis.borrow().yol == yol;
        if !ayni {
            let kapaklar = std::mem::take(&mut self.afis.borrow_mut().kapaklar);
            *self.afis.borrow_mut() = Onde { yol: yol.into(), kapaklar, ..Default::default() };
        }
        let buyuk = self.afis.borrow().kare.clone();
        let gorsel = buyuk.unwrap_or_else(|| kart.gorsel.clone());
        if !ayni {
            self.zemini_boya(gorsel.to_rgb8().map_or(renk::NOTR, |k| renk::zemin(&k)));
        }
        self.v(|v| {
            v.set_afis(Afis { var: true, etiket: s(etiket), ad: kart.ad, alt: kart.alt, dugme: s(dugme), yarim, oran: kart.oran, gorsel });
        });
        let an = konum.unwrap_or(-1.0);
        if !adres_mi(yol) && self.afis.borrow_mut().istenen.replace(an) != Some(an) {
            let hedef = self.ayar.borrow().gecmis_tut.then(|| sahne_yolu(yol));
            self.onizleyici().iste(Istek::Sahne { yol: yol.into(), konum, hedef });
        }
    }

    /// Klasörde önde duran bölümün küçük görseli ve süresi sonradan geldi
    pub(super) fn afis_karti_degisti(&self, kart: SonKart) {
        let buyuk = self.afis.borrow().kare.is_some();
        self.v(|v| {
            let mut a = v.get_afis();
            a.alt = kart.alt;
            if !buyuk {
                a.gorsel = kart.gorsel;
            }
            v.set_afis(a);
        });
    }

    pub(super) fn sahne_geldi(&self, yol: &str, kare: Option<Kare>) {
        let Some(kare) = kare else { return };
        if self.afis.borrow().yol != yol {
            return;
        }
        let z = renk::zemin(&kare);
        let g = Image::from_rgb8(kare);
        self.afis.borrow_mut().kare = Some(g.clone());
        self.zemini_boya(z);
        self.v(|v| {
            let mut a = v.get_afis();
            a.gorsel = g;
            v.set_afis(a);
        });
    }

    pub(super) fn zemini_boya(&self, [r, g, b]: [u8; 3]) {
        if let Some(p) = self.pencere.upgrade() {
            p.global::<Tema>().set_zemin(slint::Color::from_rgb_u8(r, g, b));
        }
    }

    pub(super) fn afisten_oynat(&self, bastan: bool) {
        if self.klasor.borrow().is_some() {
            let i = self.v(|v| v.get_klasor_sira()).unwrap_or(0);
            return self.klasorden_oynat(i as usize, bastan);
        }
        let yol = self.afis.borrow().yol.clone();
        if yol.is_empty() {
            return;
        }
        self.bastan_iste.set(bastan);
        self.ac(vec![yol]);
        self.bastan_iste.set(false);
    }
}

/// Önde duracak video: yarım kalanların en yenisi, hepsi bittiyse en son izlenen.
/// İnternet adresinin karesi olmadığından, varsa bilgisayardaki video öne geçer
fn onde_duran(sonlar: &[(String, Kayit)]) -> Option<usize> {
    let yarim = |(_, k): &(String, Kayit)| devam_noktasi(k).is_some();
    let ilk = |f: &dyn Fn(&(String, Kayit)) -> bool| sonlar.iter().position(f);
    ilk(&|x| yarim(x) && !adres_mi(&x.0)).or_else(|| ilk(&yarim)).or_else(|| ilk(&|x| !adres_mi(&x.0))).or_else(|| ilk(&|_| true))
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn onde() {
        let k = |konum: f64, bitti: bool| ("/a".to_string(), Kayit { konum, sure: 1000.0, bitti, ..Default::default() });
        assert_eq!(onde_duran(&[]), None);
        assert_eq!(onde_duran(&[k(1000.0, true), k(400.0, false), k(500.0, false)]), Some(1));
        assert_eq!(onde_duran(&[k(1000.0, true), k(1000.0, true)]), Some(0));
        // adres ancak başka yarım kalan yoksa öne geçer
        let net = ("https://ornek.com/a.mp4".to_string(), k(400.0, false).1);
        assert_eq!(onde_duran(&[net.clone(), k(400.0, false)]), Some(1));
        assert_eq!(onde_duran(&[k(1000.0, true), net.clone()]), Some(1));
        assert_eq!(onde_duran(&[net]), Some(0));
        // açılıp hemen kapatılan öne geçmez
        assert_eq!(onde_duran(&[k(2.0, false), k(400.0, false)]), Some(1));
    }
}
