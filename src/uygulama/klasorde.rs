// Klasör görünümü: açılan klasördeki bölümler, küçük görselleri ve izlenme durumları.

use super::*;
use crate::klasor::{Oneri, oneri, ozet};
use slint::Model;

pub(super) struct AcikKlasor {
    pub yol: String,
    pub dosyalar: Vec<String>,
    /// Görseli istenen bölümler: aynı bölüm iki kez istenmesin
    istenen: HashSet<usize>,
    gorseller: HashMap<usize, Image>,
    sureler: HashMap<usize, f64>,
    kartlar: Rc<VecModel<SonKart>>,
}

impl Uygulama {
    pub(super) fn klasoru_ac(&self, yol: &str, dosyalar: Vec<String>) {
        self.onizleyici().iste(Istek::BolumleriBirak);
        *self.klasor.borrow_mut() = Some(AcikKlasor {
            yol: yol.to_string(),
            dosyalar,
            istenen: HashSet::new(),
            gorseller: HashMap::new(),
            sureler: HashMap::new(),
            kartlar: Rc::default(),
        });
        self.v(|v| v.set_klasor_secili(-1));
        if self.izleme.borrow().is_some() {
            self.kapat();
        } else {
            self.klasoru_goster();
        }
    }

    /// Kartları geçmişe göre yeniden kurar; klasör açık değilse ana ekran kalır
    pub(super) fn klasoru_goster(&self) {
        let mut k = self.klasor.borrow_mut();
        let Some(k) = k.as_mut() else {
            self.v(|v| v.set_klasor_acik(false));
            return;
        };
        let g = self.gecmis.borrow();
        let kayitlar: Vec<_> = k.dosyalar.iter().map(|d| g.bul(d)).collect();
        let (i, ne) = oneri(&kayitlar, |i| k.sureler.get(&i).is_some_and(|s| *s <= 0.0));
        let izlenen = kayitlar.iter().filter(|k| k.is_some_and(|k| k.bitti)).count();
        let kartlar: Vec<SonKart> = (0..k.dosyalar.len()).map(|i| kart(k, i, kayitlar[i])).collect();
        let ilk = kartlar.get(i).cloned().unwrap_or_default();
        // aynı model güncellenir: açık kartlar ve kaydırma yeri korunur
        if k.kartlar.row_count() == kartlar.len() {
            for (i, x) in kartlar.into_iter().enumerate() {
                if k.kartlar.row_data(i).as_ref() != Some(&x) {
                    k.kartlar.set_row_data(i, x);
                }
            }
        } else {
            k.kartlar.set_vec(kartlar);
        }
        let (etiket, dugme) = match ne {
            Oneri::Bastan => ("İlk bölüm", "Oynat"),
            Oneri::Kaldigin => ("Kaldığın bölüm", "Sürdür"),
            Oneri::Siradaki => ("Sıradaki bölüm", "Oynat"),
            Oneri::Bitti => ("Hepsini izledin", "Yeniden izle"),
        };
        let konum = kayitlar[i].and_then(devam_noktasi).map(|t| t + 2.0);
        let yol = k.dosyalar[i].clone();
        self.v(|v| {
            v.set_klasor(ModelRc::from(k.kartlar.clone()));
            v.set_klasor_ad(s(siralama::dosya_adi(Path::new(k.yol.trim_end_matches('/')))));
            v.set_klasor_ozet(s(ozet(k.dosyalar.len(), izlenen)));
            v.set_klasor_sira(i as i32);
            v.set_klasor_acik(true);
        });
        drop(g);
        self.afisi_goster(&yol, ilk, etiket, dugme, ne == Oneri::Kaldigin, konum);
        self.bolum_gorseli_iste(k, i);
    }

    pub(super) fn klasoru_kapat(&self) {
        if self.klasor.borrow_mut().take().is_some() {
            self.onizleyici().iste(Istek::BolumleriBirak);
        }
        self.v(|v| v.set_klasor_acik(false));
    }

    /// Kart ekrana girdi: görseli henüz yoksa istenir
    pub(super) fn klasorde_gorundu(&self, i: usize) {
        if let Some(k) = self.klasor.borrow_mut().as_mut() {
            self.bolum_gorseli_iste(k, i);
        }
    }

    fn bolum_gorseli_iste(&self, k: &mut AcikKlasor, i: usize) {
        let Some(yol) = k.dosyalar.get(i).cloned() else { return };
        if !k.istenen.insert(i) {
            return;
        }
        let konum = self.gecmis.borrow().bul(&yol).filter(|k| !k.bitti && k.konum > 10.0).map(|k| k.konum);
        let hedef = self.ayar.borrow().gecmis_tut.then(|| kapak_yolu(&yol));
        self.onizleyici().iste(Istek::Bolum { yol, konum, hedef });
    }

    pub(super) fn bolum_gorseli_geldi(&self, yol: &str, kare: Option<Kare>, sure: f64) {
        {
            let mut k = self.klasor.borrow_mut();
            let Some(k) = k.as_mut() else { return };
            let Some(i) = k.dosyalar.iter().position(|d| d == yol) else { return };
            if let Some(kare) = kare {
                k.gorseller.insert(i, Image::from_rgb8(kare));
            }
            k.sureler.insert(i, sure);
            let x = kart(k, i, self.gecmis.borrow().bul(yol));
            k.kartlar.set_row_data(i, x.clone());
            if self.v(|v| !v.get_izliyor() && v.get_klasor_sira() == i as i32) == Some(true) {
                self.afis_karti_degisti(x);
            }
        }
        // öne konan açılamıyorsa yerine sıradaki geçsin
        if sure <= 0.0 && self.v(|v| v.get_klasor_acik() && v.get_klasor_sira() >= 0) == Some(true) {
            self.klasoru_goster();
        }
    }

    /// Videodan klasöre dönülünce kapanan bölümün görseli yenisiyle değişsin
    pub(super) fn bolum_gorselini_tazele(&self, yol: &str) {
        if let Some(k) = self.klasor.borrow_mut().as_mut()
            && let Some(i) = k.dosyalar.iter().position(|d| d == yol)
        {
            k.istenen.remove(&i);
        }
    }

    pub(super) fn klasorden_oynat(&self, i: usize, bastan: bool) {
        let Some(dosyalar) = self.klasor.borrow().as_ref().map(|k| k.dosyalar.clone()) else { return };
        // oynatma sırasında arkada görsel çekilmesin; dönünce kalanı istenir
        self.onizleyici().iste(Istek::BolumleriBirak);
        if let Some(k) = self.klasor.borrow_mut().as_mut() {
            k.istenen = k.sureler.keys().copied().collect();
        }
        self.liste_kur(dosyalar, true, i);
        self.oynat(i, bastan);
    }

    pub(super) fn izlendi_cevir(&self, i: usize) {
        let Some(yol) = self.klasor.borrow().as_ref().and_then(|k| k.dosyalar.get(i).cloned()) else { return };
        let bitti = self.gecmis.borrow().bul(&yol).is_some_and(|k| k.bitti);
        self.gecmis.borrow_mut().isaretle(&yol, !bitti);
        if self.ayar.borrow().gecmis_tut {
            self.gecmis.borrow_mut().kaydet(false);
        }
        self.klasoru_goster();
        self.sonlari_goster();
    }

    /// Ok tuşları kartlar arasında gezer, Enter oynatır
    pub(super) fn klasor_tusu(&self, t: &str) -> bool {
        use slint::platform::Key;
        let k = |k: Key| t == SharedString::from(k).as_str();
        let n = self.klasor.borrow().as_ref().map_or(0, |k| k.dosyalar.len()) as i32;
        let Some((secili, sira, sutun)) = self.v(|v| (v.get_klasor_secili(), v.get_klasor_sira(), v.get_klasor_sutun().max(1))) else {
            return false;
        };
        let simdiki = if secili < 0 { sira } else { secili };
        let git = if k(Key::LeftArrow) {
            simdiki - 1
        } else if k(Key::RightArrow) {
            simdiki + 1
        } else if k(Key::UpArrow) {
            simdiki - sutun
        } else if k(Key::DownArrow) {
            // son satır eksikse son karta
            if simdiki / sutun < (n - 1) / sutun { (simdiki + sutun).min(n - 1) } else { simdiki }
        } else if k(Key::Home) {
            0
        } else if k(Key::End) {
            n - 1
        } else if k(Key::Return) || t == " " {
            self.klasorden_oynat(simdiki as usize, false);
            return true;
        } else if t.eq_ignore_ascii_case("w") {
            self.izlendi_cevir(simdiki as usize);
            return true;
        } else {
            return false;
        };
        // ilk basışta yalnız nerede olduğu görünür
        let git = if secili < 0 { simdiki } else if (0..n).contains(&git) { git } else { simdiki };
        self.v(|v| v.set_klasor_secili(git));
        true
    }
}

fn kart(k: &AcikKlasor, i: usize, kayit: Option<&crate::gecmis::Kayit>) -> SonKart {
    let yol = &k.dosyalar[i];
    let sure = kayit.map(|k| k.sure).filter(|s| *s > 0.0).or(k.sureler.get(&i).copied()).unwrap_or(0.0);
    let yarim = kayit.filter(|k| !k.bitti && k.konum > 0.0 && k.sure > 0.0);
    let bitti = kayit.is_some_and(|k| k.bitti);
    SonKart {
        anahtar: s(yol),
        ad: s(gorunen_ad(yol)),
        alt: s(match yarim {
            _ if bitti => "İzlendi".into(),
            Some(k) => sure::kalan(k.sure - k.konum),
            None if sure > 0.0 => sure::uzunluk(sure),
            None if k.sureler.contains_key(&i) => "Önizlenemedi".into(),
            None => String::new(),
        }),
        oran: if bitti { 1.0 } else { yarim.map_or(0.0, |k| (k.konum / k.sure) as f32) },
        bitti,
        gorsel: k.gorseller.get(&i).cloned().unwrap_or_default(),
    }
}
