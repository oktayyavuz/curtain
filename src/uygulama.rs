// Uygulamanın durumu ve bütün işler: açma, oynatma, geçmiş, izler, ayarlar.
// Yalnız arayüz iş parçacığında çalışır; başka iş parçacıkları `gonder` ile komut yollar.

use crate::altyazi;
use crate::ayarlar::{self, Ayarlar};
use crate::bitince::{self, Sonra};
use crate::cizim;
use crate::dbus::{self, Medya, MedyaDurumu, Secim};
use crate::gecmis::{Gecmis, Kayit, bitti_mi, devam_noktasi, simdi};
use crate::motor::{Anlik, Motor, Olay, hata_metni};
use crate::dizi::{Dizi, Diziler, IzTercihi};
use crate::izler::{self, IzBilgisi, bolumleri_oku, izleri_coz, kanal_adi, kod_adi};
use crate::kesit;
use crate::onizleme::{self, Istek, Kare, Onizleme, kapak_oku, kapak_yolu, sahne_yolu};
use crate::renk;
use crate::siralama;
use crate::suzgec;
use crate::sure;
use crate::wayland;
use crate::yazilim;
use crate::{Afis, Iz, Kutu, ListeOge, Nokta, Panel, Pencere, Satir, SonKart, Tema, Veri};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

mod afiste;
mod kesme;
mod klasorde;

#[derive(Debug, Clone)]
pub enum Komut {
    Ac(Vec<String>),
    AltyaziEkle(Vec<String>),
    /// Pencereyi öne getir (varsa etkinleştirme belirteciyle)
    OneGetir(Option<String>),
    Duraklat(Option<bool>),
    Sonraki,
    Onceki,
    Atla(f64),
    Sar(f64),
    Ses(f64),
    Hiz(f64),
    Dongu(Option<i32>),
    TamEkran(Option<bool>),
    Kapat,
    Cik,
    Bilgi(String),
    KesitIlerledi(f64),
    KesitBitti(kesit::Sonuc),
}

thread_local! {
    static UYG: RefCell<Option<Rc<Uygulama>>> = const { RefCell::new(None) };
}

fn ile(f: impl FnOnce(&Uygulama)) {
    if let Some(u) = UYG.with(|u| u.borrow().clone()) {
        f(&u);
    }
}

/// Herhangi bir iş parçacığından komut
pub fn gonder(k: Komut) {
    let _ = slint::invoke_from_event_loop(move || ile(|u| u.komut(k)));
}

/// Açık olan video
#[derive(Default)]
struct Izleme {
    /// Dosya yolu ya da adres; geçmişteki anahtarı da bu
    adres: String,
    yerel: bool,
    /// İlk kare geldi
    hazir: bool,
    devam: Option<f64>,
    anlik: Anlik,
    izler: Vec<IzBilgisi>,
    bolumler: Vec<(f64, String)>,
    donanim: String,
    son_kayit: Option<Instant>,
    goruntu_yok: bool,
    /// A-B yinelemesinin uçları (saniye)
    aralik: (Option<f64>, Option<f64>),
    /// Kaç kez başa döndü: ilkinden sonra geçmişe yazılmaz, video "izlendi" kalır
    tur: u32,
    /// Son konum bu videodan mı okundu; dosya değişirken önceki videonunki gelebilir
    konum_guvenli: bool,
    /// Bitti, son karede bekliyor
    sonda: bool,
}

pub struct Uygulama {
    pencere: slint::Weak<Pencere>,
    ayar: RefCell<Ayarlar>,
    gecmis: RefCell<Gecmis>,
    motor: RefCell<Option<Rc<Motor>>>,
    yazilim: RefCell<Option<yazilim::Cizici>>,
    /// Çizim bağlamı kurulunca açılacak dosya
    bekleyen: RefCell<Option<(String, Option<f64>)>>,
    /// Motor bir sonraki çizimde bırakılacak
    bosalt: Cell<bool>,
    izleme: RefCell<Option<Izleme>>,
    liste: RefCell<Vec<String>>,
    sira: Cell<usize>,
    /// Yineleme düğmesiyle seçilen; None: ayardaki gibi. Yeni bir şey açılınca unutulur
    dongu_elle: Cell<Option<i32>>,
    /// Sıradaki açılış kalınan yerden değil baştan
    bastan_iste: Cell<bool>,
    /// Liste klasör ya da seçilmiş dosyalar olarak açıldı
    klasorlu: Cell<bool>,
    /// Bölümler birbirini izler ("Sıradakine geç" geçerli)
    bolumlu: Cell<bool>,
    sessiz: Cell<bool>,
    /// Ana ekranda ya da klasörde önde duran video
    afis: RefCell<afiste::Onde>,
    surukleniyor: Cell<bool>,
    uzerinde: Cell<bool>,
    teker: Cell<f32>,
    son_tik: Cell<Option<Instant>>,
    son_cift: Cell<Option<Instant>>,
    /// Dizi başına elle seçilen ses ve altyazı
    diziler: RefCell<Diziler>,
    klasor: RefCell<Option<klasorde::AcikKlasor>>,
    kesim: RefCell<Option<kesit::Kesim>>,
    /// mpv'ye verilmiş ses süzgeci
    suzgec: RefCell<String>,
    /// Geriye kare: mpv her adımı sarma ile yapar, bitmeden geleni yutar. Basışlar burada bekler
    geri_bekleyen: Cell<u32>,
    geri_suruyor: Cell<bool>,
    z_geri: Timer,
    onizleme: RefCell<Option<Onizleme>>,
    kareler: RefCell<HashMap<i64, Image>>,
    onizleme_kova: Cell<i64>,
    medya: Medya,
    medya_sira: Cell<u64>,
    wayland_kuruldu: Cell<bool>,
    uyku: Cell<bool>,
    z_gizle: Timer,
    z_osd: Timer,
    z_devam: Timer,
    z_tik: Timer,
    z_hazirlik: Timer,
    z_bosalt: Timer,
    z_bilgi: Timer,
    z_ayar: Timer,
}

const KOVA: f64 = 200.0;

fn s(x: impl AsRef<str>) -> SharedString {
    x.as_ref().into()
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn adres_mi(a: &str) -> bool {
    a.split_once("://").is_some_and(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
}

/// Komut satırı, D-Bus ya da sürüklemeden gelen metni dosya yoluna (ya da olduğu gibi adrese) çevirir
pub fn adres_coz(a: &str, dizin: Option<&Path>) -> String {
    let a = a.trim();
    if a.starts_with("file:") {
        return url::Url::parse(a).ok().and_then(|u| u.to_file_path().ok()).map_or(a.into(), |y| y.to_string_lossy().into_owned());
    }
    if adres_mi(a) {
        return a.to_string();
    }
    let y = match dizin {
        Some(d) => d.join(a),
        None => PathBuf::from(a),
    };
    // Geçmiş yola göre tutulur: `curtain .` ile Dolphin aynı yolu vermeli. `..` bağların ötesine geçebilir, diske sorulur
    let y = if y.components().any(|p| p == std::path::Component::ParentDir) { y.canonicalize().unwrap_or(y) } else { y };
    y.components().collect::<PathBuf>().to_string_lossy().into_owned()
}

fn gorunen_ad(adres: &str) -> String {
    if adres_mi(adres) {
        let u = url::Url::parse(adres).ok();
        let son = u.as_ref().and_then(|u| u.path_segments()?.rfind(|p| !p.is_empty()).map(String::from));
        return son.or_else(|| u.and_then(|u| u.host_str().map(String::from))).unwrap_or_else(|| adres.to_string());
    }
    siralama::gorunen_ad(Path::new(adres))
}

impl Uygulama {
    pub fn kur(p: &Pencere) -> Rc<Self> {
        let ayar = Ayarlar::oku(&ayarlar::ayar_yolu());
        let gecmis = Gecmis::oku(ayarlar::durum_dizini().join("gecmis.json"));
        let u = Rc::new(Self {
            pencere: p.as_weak(),
            ayar: RefCell::new(ayar),
            gecmis: RefCell::new(gecmis),
            motor: RefCell::default(),
            yazilim: RefCell::default(),
            bekleyen: RefCell::default(),
            bosalt: Cell::default(),
            izleme: RefCell::default(),
            liste: RefCell::default(),
            sira: Cell::default(),
            dongu_elle: Cell::default(),
            bastan_iste: Cell::default(),
            klasorlu: Cell::default(),
            bolumlu: Cell::default(),
            sessiz: Cell::default(),
            afis: RefCell::default(),
            surukleniyor: Cell::default(),
            uzerinde: Cell::default(),
            teker: Cell::default(),
            son_tik: Cell::default(),
            son_cift: Cell::default(),
            diziler: RefCell::new(Diziler::oku(ayarlar::durum_dizini().join("diziler.json"))),
            klasor: RefCell::default(),
            kesim: RefCell::default(),
            suzgec: RefCell::default(),
            geri_bekleyen: Cell::default(),
            geri_suruyor: Cell::default(),
            z_geri: Timer::default(),
            onizleme: RefCell::default(),
            kareler: RefCell::default(),
            onizleme_kova: Cell::new(-1),
            medya: Medya::baslat(),
            medya_sira: Cell::default(),
            wayland_kuruldu: Cell::default(),
            uyku: Cell::default(),
            z_gizle: Timer::default(),
            z_osd: Timer::default(),
            z_devam: Timer::default(),
            z_tik: Timer::default(),
            z_hazirlik: Timer::default(),
            z_bosalt: Timer::default(),
            z_bilgi: Timer::default(),
            z_ayar: Timer::default(),
        });
        UYG.with(|x| *x.borrow_mut() = Some(u.clone()));
        u.baglantilar(p);
        u.ayarlari_yansit();
        u
    }

    fn v<R>(&self, f: impl FnOnce(Veri) -> R) -> Option<R> {
        self.pencere.upgrade().map(|p| f(p.global::<Veri>()))
    }

    fn motor(&self) -> Option<Rc<Motor>> {
        self.motor.borrow().clone()
    }

    fn hareketsiz(&self) -> bool {
        self.ayar.borrow().hareketi_azalt || ayarlar::sistem_hareketi_az()
    }

    // ── Açma ──

    pub fn ac(&self, adresler: Vec<String>) {
        let v: Vec<String> = adresler.iter().map(|a| adres_coz(a, None)).filter(|a| !a.is_empty()).collect();
        // Yalnız altyazı bırakıldıysa açık videoya eklenir
        if self.izleme.borrow().is_some() && !v.is_empty() && v.iter().all(|a| altyazi::altyazi_mi(Path::new(a))) {
            return self.altyazi_ekle(v);
        }
        self.kutu_kapat();
        let v: Vec<String> = v.into_iter().filter(|a| !altyazi::altyazi_mi(Path::new(a))).collect();
        let [tek] = v.as_slice() else {
            let mut liste = Vec::new();
            for a in v {
                let y = Path::new(&a);
                if !adres_mi(&a) && y.is_dir() {
                    liste.extend(siralama::klasordekiler(y).unwrap_or_default().iter().map(|y| y.to_string_lossy().into_owned()));
                } else {
                    liste.push(a);
                }
            }
            if !liste.is_empty() {
                self.klasoru_kapat();
                self.liste_kur(liste, true, 0);
                self.oynat(0, false);
            }
            return;
        };
        let yol = Path::new(tek);
        if adres_mi(tek) {
            self.klasoru_kapat();
            self.liste_kur(vec![tek.clone()], false, 0);
            return self.oynat(0, false);
        }
        if yol.is_dir() {
            let dosyalar: Vec<String> = match siralama::klasordekiler(yol) {
                Ok(d) => d.iter().map(|y| y.to_string_lossy().into_owned()).collect(),
                Err(e) => return self.hata("Klasör açılamadı", okuma_hatasi(&e), tek, false),
            };
            if dosyalar.is_empty() {
                return self.hata("Bu klasörde video yok", "Alt klasörlere bakılmaz; videoların olduğu klasörü seç.", tek, false);
            }
            if dosyalar.len() > 1 {
                return self.klasoru_ac(tek, dosyalar);
            }
            self.klasoru_kapat();
            self.liste_kur(dosyalar, false, 0);
            return self.oynat(0, false);
        }
        self.klasoru_kapat();
        let mut liste: Vec<String> = yol
            .parent()
            .and_then(|k| siralama::klasordekiler(k).ok())
            .unwrap_or_default()
            .iter()
            .map(|y| y.to_string_lossy().into_owned())
            .collect();
        let i = liste.iter().position(|a| a == tek).unwrap_or_else(|| {
            liste = vec![tek.clone()];
            0
        });
        self.liste_kur(liste, false, i);
        self.oynat(i, false);
    }

    /// Yeni açılan liste. `klasorlu` değilse `i` tek dosya olarak açılmıştır; yanındakiler dizinin bölümleriyse yine izlenir
    fn liste_kur(&self, liste: Vec<String>, klasorlu: bool, i: usize) {
        let klasorlu = klasorlu && liste.len() > 1;
        self.dongu_elle.set(None);
        self.klasorlu.set(klasorlu);
        self.bolumlu.set(klasorlu || bitince::dizide_mi(&liste, i));
        *self.liste.borrow_mut() = liste;
    }

    /// Bu bittiğinde kendiliğinden oynayacak bölüm
    fn siradaki(&self) -> Option<usize> {
        let (i, l) = (self.sira.get() + 1, self.liste.borrow());
        (i < l.len() && (self.klasorlu.get() || bitince::ayni_dizi(&l[i - 1], &l[i]))).then_some(i)
    }

    fn oynat(&self, i: usize, bastan: bool) {
        let Some(adres) = self.liste.borrow().get(i).cloned() else { return };
        let bastan = self.bastan_iste.take() || bastan;
        self.kaydet(false);
        self.sira.set(i);
        let yerel = !adres_mi(&adres);
        if yerel && let Err(e) = std::fs::metadata(&adres).and_then(|_| std::fs::File::open(&adres)) {
            let baslik = if e.kind() == std::io::ErrorKind::NotFound { "Dosya bulunamadı" } else { "Dosya açılamadı" };
            return self.hata(baslik, okuma_hatasi(&e), &adres, i + 1 < self.liste.borrow().len());
        }
        self.kutu_kapat();
        self.z_bosalt.stop();
        self.bosalt.set(false);
        let devam = (!bastan && self.ayar.borrow().kaldigin_yerden)
            .then(|| self.gecmis.borrow().bul(&adres).and_then(devam_noktasi))
            .flatten();
        *self.izleme.borrow_mut() = Some(Izleme { adres: adres.clone(), yerel, devam, ..Default::default() });
        self.kareler.borrow_mut().clear();
        self.geri_bekleyen.set(0);
        self.geri_suruyor.set(false);
        self.kesiti_yansit();
        self.onizleme_kova.set(-1);
        self.medya_sira.set(self.medya_sira.get() + 1);
        let n = self.liste.borrow().len();
        let izliyordu = self.v(|v| {
            let izliyordu = v.get_izliyor();
            v.set_baslik(s(gorunen_ad(&adres)));
            v.set_alt_baslik(if n > 1 { s(format!("{} / {n}", i + 1)) } else { s("") });
            v.set_oran(0.0);
            v.set_tampon(0.0);
            v.set_sure_var(false);
            v.set_konum_metni(s("0.00"));
            v.set_sure_metni(s("0.00"));
            v.set_bekliyor(false);
            v.set_duraklatildi(false);
            v.set_onizleme_var(false);
            v.set_devam_acik(false);
            v.set_sonda(false);
            v.set_goruntu_yok(false);
            v.set_ab_a(-1.0);
            v.set_ab_b(-1.0);
            v.set_bolumler(model(vec![]));
            v.set_onceki_var(i > 0);
            v.set_sonraki_var(i + 1 < n);
            izliyordu
        });
        self.listeyi_goster();
        self.dongu_uygula();
        self.sahneyi_ac(izliyordu.unwrap_or(false));
        self.kontrolleri_goster();
        self.yukle(adres, devam);
        self.medya_bildir();
    }

    /// Motoru gerekirse kurup dosyayı yükler. Çizim bağlamı yoksa ilk çizime kadar bekletilir.
    fn yukle(&self, adres: String, devam: Option<f64>) {
        if self.motor.borrow().is_none() {
            let donanim = self.ayar.borrow().donanim_cozme;
            let olay = |o| {
                let _ = slint::invoke_from_event_loop(move || ile(|u| u.olay(o)));
            };
            match Motor::kur(donanim, olay) {
                Ok(m) => *self.motor.borrow_mut() = Some(Rc::new(m)),
                Err(e) => return self.hata("Oynatıcı başlatılamadı", &e, &adres, false),
            }
            self.suzgec.borrow_mut().clear();
            let ses = self.ayar.borrow().ses;
            self.ses_uygula(ses);
            self.altyazi_gorunumu();
            self.dongu_uygula();
        }
        *self.bekleyen.borrow_mut() = Some((adres, devam));
        if crate::yazilim_cizimi() && self.yazilim.borrow().is_none() {
            let m = self.motor().expect("kuruldu");
            let kare = || {
                let _ = slint::invoke_from_event_loop(|| ile(|u| u.yazilim_kare()));
            };
            match yazilim::Cizici::kur(&m.mpv, kare) {
                Ok(c) => *self.yazilim.borrow_mut() = Some(c),
                Err(e) => log::error!("{e}"),
            }
        }
        if crate::yazilim_cizimi() || cizim::hazir() || cizim::kurulamadi() {
            self.bekleyeni_yukle();
        } else if let Some(p) = self.pencere.upgrade() {
            p.window().request_redraw();
        }
    }

    fn bekleyeni_yukle(&self) {
        let Some((adres, devam)) = self.bekleyen.borrow_mut().take() else { return };
        let Some(m) = self.motor() else { return };
        let dil = self.ayar.borrow().tercih_dili.clone();
        let diller = match dil.as_str() {
            "tr" => "tr,tur".to_string(),
            "en" => "en,eng".to_string(),
            d => d.to_string(),
        };
        for (ad, d) in [("alang", diller.as_str()), ("slang", &diller), ("aid", "auto"), ("vid", "auto"), ("sid", "no"), ("secondary-sid", "no")] {
            m.yaz(ad, d);
        }
        let (alt, ses) = self.gecmis.borrow().bul(&adres).map_or((0.0, 0.0), |k| (k.altyazi_gecikme, k.ses_gecikme));
        m.yaz("sub-delay", &format!("{alt:.3}"));
        m.yaz("audio-delay", &format!("{ses:.3}"));
        for ad in ["ab-loop-a", "ab-loop-b"] {
            m.yaz(ad, "no");
        }
        // Kanal düzeni belli olana kadar her sese uyan süzgeç
        self.zincir_kur("");
        m.ac(&adres, devam);
        // açıkça sürdürülür: mpv dosya sonunda kendini duraklatır
        m.yaz("pause", "no");
        self.gecikmeleri_goster();
        self.altyazi_yeri();
    }

    // ── Sahne değişimi ──

    /// Ana ekrandan videoya: ilk kare gelene kadar siyah, gelince belirir. Bölüm değişirken eski kare kalır
    fn sahneyi_ac(&self, izliyordu: bool) {
        if !izliyordu {
            self.v(|v| {
                v.set_ortu(true);
                v.set_izliyor(true);
            });
        }
        // yalnız yavaş açılan (ağ, uyuyan disk) videoda görünür
        self.z_hazirlik.start(TimerMode::SingleShot, Duration::from_millis(900), || {
            ile(|u| {
                let bekliyor = u.izleme.borrow().as_ref().is_some_and(|i| !i.hazir);
                u.v(|v| v.set_hazirlaniyor(bekliyor));
            })
        });
    }

    fn ilk_kare_geldi(&self) {
        self.z_hazirlik.stop();
        self.v(|v| {
            v.set_hazirlaniyor(false);
            v.set_ortu(false);
        });
        if let Some(m) = self.motor() {
            // yineleme kalınan yerden değil baştan başlasın
            m.yaz("start", "none");
        }
        self.devam_bildir();
    }

    /// Videodan ana ekrana ya da klasöre
    pub fn kapat(&self) {
        if self.izleme.borrow().is_none() {
            // klasör görünümünden ana ekrana
            self.klasoru_kapat();
            return self.sonlari_goster();
        }
        if self.v(|v| v.get_mini()).unwrap_or(false) {
            self.mini_degistir();
        }
        self.kaydet(true);
        self.kapak_iste();
        if let Some(i) = self.izleme.borrow_mut().take() {
            self.bolum_gorselini_tazele(&i.adres);
        }
        *self.bekleyen.borrow_mut() = None;
        if let Some(m) = self.motor() {
            m.komut("stop", &[]);
        }
        self.uykuyu_ayarla(false);
        self.medya_bildir();
        self.z_bilgi.stop();
        self.z_hazirlik.stop();
        self.z_devam.stop();
        self.imlec(true);
        self.v(|v| {
            v.set_panel(Panel::Yok);
            v.set_devam_acik(false);
            v.set_osd_acik(false);
            v.set_hazirlaniyor(false);
            v.set_bekliyor(false);
            v.set_izliyor(false);
            v.set_yazilim_kare(Image::default());
            v.set_odak_sayaci(v.get_odak_sayaci() + 1);
        });
        self.sonlari_goster();
        self.klasoru_goster();
        self.bosaltmayi_kur();
    }

    /// Ana ekranda bir süre kalınınca mpv kapatılır: çözücü, önbellek ve ekran kartı belleği geri verilir
    fn bosaltmayi_kur(&self) {
        self.z_bosalt.start(TimerMode::SingleShot, Duration::from_secs(8), || {
            ile(|u| {
                if u.izleme.borrow().is_some() || u.motor.borrow().is_none() {
                    return;
                }
                if cizim::hazir() {
                    // çizim bağlamı ancak OpenGL bağlamı etkinken bırakılabilir
                    u.bosalt.set(true);
                    if let Some(p) = u.pencere.upgrade() {
                        p.window().request_redraw();
                    }
                } else {
                    u.yazilim.borrow_mut().take();
                    u.motor.borrow_mut().take();
                }
            })
        });
    }

    // ── Çizim ──

    pub fn ciz(&self, yukle: &dyn Fn(&std::ffi::CStr) -> *const std::ffi::c_void) {
        let Some(p) = self.pencere.upgrade() else { return };
        if !self.wayland_kuruldu.replace(true) {
            Timer::single_shot(Duration::ZERO, || ile(|u| u.pencere_hazir()));
        }
        if self.bosalt.take() {
            cizim::cizerken_birak(yukle);
            Timer::single_shot(Duration::ZERO, || {
                ile(|u| {
                    if u.izleme.borrow().is_none() {
                        u.motor.borrow_mut().take();
                        Timer::single_shot(Duration::from_secs(2), crate::bellegi_geri_ver);
                    }
                })
            });
            return;
        }
        let Some(m) = self.motor() else { return };
        let ilk = !cizim::hazir();
        let b = p.window().size();
        let ekran = || ekran_tutamaci(p.window());
        cizim::ciz(yukle, &m, ekran, self.goruntu_eni(&p), b.height as i32, p.global::<Veri>().get_izliyor(), &self.pencere);
        if ilk {
            Timer::single_shot(Duration::ZERO, || {
                ile(|u| {
                    if cizim::kurulamadi() {
                        let mut arg = vec!["--yeni".to_string()];
                        if u.v(|v| v.get_tam_ekran()).unwrap_or(false) {
                            arg.push("--tam-ekran".into());
                        }
                        arg.push("--".into());
                        arg.extend(u.izleme.borrow().as_ref().map(|i| i.adres.clone()));
                        crate::yazilimla_yeniden(arg);
                    }
                    u.bekleyeni_yukle();
                })
            });
        }
    }

    /// Açık yan panel videonun üstünü örtmez, yanında durur
    fn goruntu_eni(&self, p: &Pencere) -> i32 {
        let panel = (p.get_panel_en() * p.window().scale_factor()).round() as i32;
        (p.window().size().width as i32 - panel).max(16)
    }

    fn yazilim_kare(&self) {
        let Some(p) = self.pencere.upgrade() else { return };
        let c = self.yazilim.borrow();
        let Some(c) = c.as_ref() else { return };
        if !c.yeni_kare() {
            return;
        }
        let mut b = p.window().size();
        b.width = self.goruntu_eni(&p) as u32;
        // işlemci yetişsin diye büyük pencerede küçük çizilip büyütülür
        let w = b.width.clamp(16, 1280);
        let h = (b.height as u64 * w as u64 / b.width.max(1) as u64).max(16) as u32;
        if let Some(k) = c.ciz(w, h) {
            p.global::<Veri>().set_yazilim_kare(Image::from_rgb8(k));
        }
    }

    /// İlk çizimden sonra: pencere artık var
    fn pencere_hazir(&self) {
        let Some(p) = self.pencere.upgrade() else { return };
        let sonuc = p.window().with_winit_window(|w| {
            wayland::kur(w, |b| {
                let _ = slint::invoke_from_event_loop(move || ile(|u| u.birakma(b)));
            })
        });
        if let Some(Err(e)) = sonuc {
            log::warn!("sürükle-bırak kurulamadı: {e}");
        }
        p.window().on_winit_window_event(|_, olay| {
            use slint::winit_030::winit::event::WindowEvent as E;
            let b = match olay {
                E::HoveredFile(_) => Some(wayland::Birakma::Uzerinde),
                E::HoveredFileCancelled => Some(wayland::Birakma::Ayrildi),
                E::DroppedFile(y) => Some(wayland::Birakma::Birakildi(vec![y.to_string_lossy().into_owned()])),
                _ => None,
            };
            if let Some(b) = b {
                let _ = slint::invoke_from_event_loop(move || ile(|u| u.birakma(b)));
            }
            slint::winit_030::EventResult::Propagate
        });
        if matches!(ekran_tutamaci(p.window()), cizim::Ekran::X11(_)) {
            self.v(|v| v.set_ustte_var(true));
        } else {
            let z = self.pencere.clone();
            std::thread::spawn(move || {
                let var = dbus::kwin_var();
                let _ = z.upgrade_in_event_loop(move |p| p.global::<Veri>().set_ustte_var(var));
            });
        }
    }

    fn birakma(&self, b: wayland::Birakma) {
        use wayland::Birakma::*;
        self.v(|v| v.set_birakma_uzerinde(matches!(b, Uzerinde)));
        if let Birakildi(d) = b
            && !d.is_empty()
        {
            self.ac(d);
        }
    }

    // ── mpv olayları ──

    fn olay(&self, o: Olay) {
        if self.izleme.borrow().is_none() || self.bekleyen.borrow().is_some() {
            return;
        }
        match o {
            Olay::Durum(a) => self.durum(a),
            Olay::Yuklendi => self.yuklendi(),
            Olay::Hazir => {
                let ilk = self.izleme.borrow_mut().as_mut().is_some_and(|i| !std::mem::replace(&mut i.hazir, true));
                if ilk {
                    self.ilk_kare_geldi();
                    let kapak_yok = self.izleme.borrow().as_ref().is_some_and(|i| !kapak_yolu(&i.adres).exists());
                    if kapak_yok {
                        self.kapak_iste();
                    }
                    let sesli = self.izleme.borrow().as_ref().is_some_and(|i| i.izler.iter().any(|z| z.tur == "audio"));
                    if sesli && self.motor().is_some_and(|m| m.oku("current-ao").is_none_or(|a| a.is_empty())) {
                        self.osd_uzun("Ses çıkışı açılamadı, sessiz oynuyor");
                    }
                }
                self.ses_zinciri();
                self.geri_bitti();
                let konum = self.izleme.borrow().as_ref().map_or(0.0, |i| i.anlik.konum);
                self.medya.sarildi(konum);
            }
            Olay::Bitti => self.bitti(),
            Olay::Hata(kod) => {
                let adres = self.izleme.borrow().as_ref().map(|i| i.adres.clone()).unwrap_or_default();
                let sonraki = self.sira.get() + 1 < self.liste.borrow().len();
                let metin = if adres_mi(&adres) && kod == -13 {
                    "Adrese ulaşılamadı. Bağlantını ve adresi denetle; site videoları için yt-dlp kurulu olmalı."
                } else {
                    hata_metni(kod)
                };
                self.hata("Bu video oynatılamadı", metin, &adres, sonraki);
            }
            Olay::Donanim(d) => {
                if let Some(i) = self.izleme.borrow_mut().as_mut() {
                    log::info!("çözücü: {}", if d == "no" || d.is_empty() { "yazılım" } else { &d });
                    i.donanim = d;
                }
            }
            Olay::Izler => self.izleri_oku(),
        }
    }

    fn durum(&self, a: Anlik) {
        let (onceki, kaydet) = {
            let mut i = self.izleme.borrow_mut();
            let Some(i) = i.as_mut() else { return };
            let onceki = std::mem::replace(&mut i.anlik, a);
            let guvenli = std::mem::replace(&mut i.konum_guvenli, i.hazir);
            if guvenli && i.aralik.1.is_none() && bitince::basa_sardi(onceki.konum, a.konum, a.sure) {
                i.tur += 1;
                if i.tur == 1 && self.ayar.borrow().gecmis_tut {
                    self.gecmis.borrow_mut().isle(&i.adres, a.sure, a.sure, simdi());
                    self.gecmis.borrow_mut().kaydet(false);
                }
            }
            let kaydet = i.hazir && i.tur == 0 && !a.duraklatildi && i.son_kayit.is_none_or(|z| z.elapsed() > Duration::from_secs(15));
            (onceki, kaydet)
        };
        self.medya.konum(a.konum);
        self.konumu_goster(false);
        self.v(|v| {
            v.set_duraklatildi(a.duraklatildi);
            v.set_bekliyor(a.bekliyor);
            v.set_hiz(a.hiz as f32);
            v.set_hiz_metni(s(sure::hiz(a.hiz)));
        });
        if onceki.duraklatildi != a.duraklatildi || onceki.sure != a.sure || onceki.hiz != a.hiz {
            self.medya_bildir();
            self.uykuyu_ayarla(!a.duraklatildi);
            if a.duraklatildi {
                self.kaydet(false);
            }
        }
        if kaydet {
            self.kaydet(false);
        }
    }

    /// Kontroller görünmezken yazılmaz: arayüz boşuna yeniden çizilmesin
    fn konumu_goster(&self, zorla: bool) {
        let Some(a) = self.izleme.borrow().as_ref().map(|i| i.anlik) else { return };
        let kalan = self.ayar.borrow().kalan_goster;
        let surukleniyor = self.surukleniyor.get();
        self.v(|v| {
            if !(zorla || v.get_kontroller() || v.get_panel() != Panel::Yok) {
                return;
            }
            v.set_sure_var(a.sure > 0.0);
            if !surukleniyor {
                v.set_oran(if a.sure > 0.0 { (a.konum / a.sure).clamp(0.0, 1.0) as f32 } else { 0.0 });
                v.set_konum_metni(s(sure::yaz(a.konum)));
            }
            v.set_tampon(if a.sure > 0.0 { (a.tampon / a.sure).clamp(0.0, 1.0) as f32 } else { 0.0 });
            v.set_sure_metni(if a.sure <= 0.0 {
                s("Canlı")
            } else if kalan {
                s(format!("-{}", sure::yaz(a.sure - a.konum)))
            } else {
                s(sure::yaz(a.sure))
            });
        });
    }

    fn yuklendi(&self) {
        let Some(m) = self.motor() else { return };
        let (adres, yerel) = match self.izleme.borrow().as_ref() {
            Some(i) => (i.adres.clone(), i.yerel),
            None => return,
        };
        if yerel {
            let govde = siralama::gorunen_ad(Path::new(&adres)).chars().count();
            for y in altyazi::yandakiler(Path::new(&adres)) {
                let ad: String = siralama::gorunen_ad(&y.yol).chars().skip(govde).collect();
                self.altyazi_yukle(&m, &y, ad.trim_matches(|c: char| !c.is_alphanumeric()), false);
            }
        } else if let Some(b) = m.oku("media-title") {
            self.v(|v| v.set_baslik(s(b)));
        }
        let bolumler = bolumleri_oku(&m.oku("chapter-list").unwrap_or_default());
        self.izleri_oku();
        self.izleri_sec(&m);
        self.ses_zinciri();
        let mut i = self.izleme.borrow_mut();
        let Some(i) = i.as_mut() else { return };
        let sure = i.anlik.sure;
        i.goruntu_yok = !i.izler.iter().any(|z| z.tur == "video" && !z.kapak);
        i.bolumler = bolumler;
        let noktalar = i.bolumler.iter().filter(|_| sure > 0.0).map(|(t, a)| Nokta { oran: (t / sure) as f32, ad: s(a) }).collect();
        let yok = i.goruntu_yok;
        self.v(|v| {
            v.set_bolumler(model(noktalar));
            v.set_goruntu_yok(yok);
        });
    }

    fn bitti(&self) {
        if !self.izleme.borrow().as_ref().is_some_and(|i| i.hazir) {
            return;
        }
        // son kare sürenin biraz gerisinde kalabilir; sona gelen video izlenmiştir
        if let Some(i) = self.izleme.borrow_mut().as_mut() {
            i.anlik.konum = i.anlik.konum.max(i.anlik.sure);
        }
        self.kaydet(false);
        let (i, n) = (self.sira.get(), self.liste.borrow().len());
        let bolum = self.ayar.borrow().bolum_bitince.clone();
        match bitince::karar(i, n, self.siradaki(), self.dongu(), self.bolumlu.get(), &bolum) {
            Sonra::Git(j) if j == i => self.bastan_oynat(),
            Sonra::Git(j) => {
                self.oynat(j, false);
                // klasörün ikinci turu: izlenmiş bölüm izlenmiş kalır
                if self.dongu() == bitince::KLASOR
                    && let Some(i) = self.izleme.borrow_mut().as_mut()
                    && self.gecmis.borrow().bul(&i.adres).is_some_and(|k| k.bitti)
                {
                    i.tur = 1;
                }
                let ad = self.liste.borrow().get(j).map(|a| gorunen_ad(a)).unwrap_or_default();
                self.osd(&format!("Sıradaki: {ad}"));
            }
            Sonra::Klasore => self.bolumler_bitti(),
            Sonra::Dur => {
                if let Some(i) = self.izleme.borrow_mut().as_mut() {
                    i.sonda = true;
                }
                self.v(|v| v.set_sonda(true));
                self.kontrolleri_goster();
                self.konumu_goster(true);
            }
        }
    }

    fn bastan_oynat(&self) {
        if let Some(i) = self.izleme.borrow_mut().as_mut() {
            i.tur += 1;
        }
        self.sar(0.0, true);
        if let Some(m) = self.motor() {
            m.yaz("pause", "no");
        }
    }

    /// Son bölüm de bitti: klasör görünümü açılır, dosyadan başlanmış olsa bile
    fn bolumler_bitti(&self) {
        if self.v(|v| v.get_tam_ekran()).unwrap_or(false) {
            self.tam_ekran(Some(false));
        }
        let liste = self.liste.borrow().clone();
        let klasor = liste.first().filter(|a| !adres_mi(a)).and_then(|a| Path::new(a).parent()).map(|k| k.to_string_lossy().into_owned());
        match klasor {
            Some(k) if self.klasor.borrow().is_none() && liste.iter().all(|a| Path::new(a).parent() == Some(Path::new(&k))) => self.klasoru_ac(&k, liste),
            _ => self.kapat(),
        }
    }

    fn hata(&self, baslik: &str, metin: &str, ayrinti: &str, sonraki: bool) {
        log::warn!("{baslik}: {metin}");
        *self.izleme.borrow_mut() = None;
        *self.bekleyen.borrow_mut() = None;
        self.z_hazirlik.stop();
        self.uykuyu_ayarla(false);
        self.imlec(true);
        if let Some(m) = self.motor() {
            m.komut("stop", &[]);
            self.bosaltmayi_kur();
        }
        if self.v(|v| v.get_mini()).unwrap_or(false) {
            self.mini_degistir();
        }
        self.medya_bildir();
        self.sonlari_goster();
        self.klasoru_goster();
        self.v(|v| {
            v.set_izliyor(false);
            v.set_hazirlaniyor(false);
            v.set_panel(Panel::Yok);
            v.set_bekliyor(false);
            v.set_hata_baslik(s(baslik));
            v.set_hata_metin(s(metin));
            v.set_hata_ayrinti(s(if adres_mi(ayrinti) { ayrinti.into() } else { siralama::dosya_adi(Path::new(ayrinti)) }));
            v.set_hata_sonraki(sonraki);
            v.set_kutu(Kutu::Hata);
        });
    }

    // ── Geçmiş ──

    /// `son`: video kapanıyor, dosyaya hemen yazılsın
    fn kaydet(&self, son: bool) {
        if !self.ayar.borrow().gecmis_tut {
            return;
        }
        {
            let mut i = self.izleme.borrow_mut();
            let Some(i) = i.as_mut() else { return };
            if !i.hazir || i.anlik.konum < 1.0 {
                return;
            }
            i.son_kayit = Some(Instant::now());
            // başa dönmüş video izlenmiştir; ikinci turdaki yer "kaldığın yer" sayılmaz
            let konum = if i.tur > 0 { i.anlik.sure } else { i.anlik.konum };
            self.gecmis.borrow_mut().isle(&i.adres, konum, i.anlik.sure, simdi());
        }
        self.gecmis.borrow_mut().kaydet(son);
    }

    fn kapak_iste(&self) {
        if !self.ayar.borrow().gecmis_tut {
            return;
        }
        let i = self.izleme.borrow();
        let Some(i) = i.as_ref().filter(|i| i.yerel && !i.goruntu_yok && i.hazir) else { return };
        let a = i.anlik;
        // baştaki siyah kareler ve jenerik yerine videonun içinden
        let t = if a.konum > 10.0 && !bitti_mi(a.konum, a.sure) { a.konum } else { (a.sure * 0.2).min(120.0) };
        self.onizleyici().iste(Istek::Kapak { yol: i.adres.clone(), t, hedef: kapak_yolu(&i.adres) });
    }

    fn onizleyici(&self) -> Onizleme {
        self.onizleme
            .borrow_mut()
            .get_or_insert_with(|| {
                Onizleme::baslat(|sonuc| {
                    let _ = slint::invoke_from_event_loop(move || {
                        ile(|u| match sonuc {
                            onizleme::Sonuc::Kare { yol, kova, kare } => u.onizleme_geldi(&yol, kova, kare),
                            onizleme::Sonuc::Bolum { yol, kare, sure } => u.bolum_gorseli_geldi(&yol, kare, sure),
                            onizleme::Sonuc::Kapak if u.izleme.borrow().is_none() => u.sonlari_goster(),
                            onizleme::Sonuc::Kapak => {}
                            onizleme::Sonuc::Sahne { yol, kare } => u.sahne_geldi(&yol, kare),
                        })
                    });
                })
            })
            .clone()
    }

    fn listeyi_goster(&self) {
        let g = self.gecmis.borrow();
        let l = self.liste.borrow();
        let v: Vec<ListeOge> = l
            .iter()
            .map(|a| {
                let k = g.bul(a);
                let (oran, bitti) = k.map_or((0.0, false), |k| (if k.sure > 0.0 { (k.konum / k.sure) as f32 } else { 0.0 }, k.bitti));
                let alt = match k {
                    Some(k) if k.bitti => "İzlendi".into(),
                    Some(k) if k.sure > 0.0 => sure::kalan(k.sure - k.konum),
                    _ => String::new(),
                };
                ListeOge { ad: s(gorunen_ad(a)), alt: s(alt), oran, bitti }
            })
            .collect();
        let i = self.sira.get() as i32;
        self.v(|x| {
            x.set_liste(model(v));
            x.set_sira(i);
        });
    }

    fn devam_bildir(&self) {
        let Some(t) = self.izleme.borrow_mut().as_mut().and_then(|i| i.devam.take()) else { return };
        self.v(|v| {
            v.set_devam(s(sure::devam_metni(t)));
            v.set_devam_acik(true);
        });
        self.z_devam.start(TimerMode::SingleShot, Duration::from_secs(7), || {
            ile(|u| {
                u.v(|v| v.set_devam_acik(false));
            })
        });
    }

    // ── Önizleme ──

    fn onizle(&self, oran: f32) {
        let i = self.izleme.borrow();
        let Some(i) = i.as_ref() else { return };
        let sure = i.anlik.sure;
        if sure <= 0.0 {
            return;
        }
        let t = oran as f64 * sure;
        let bolum = i.bolumler.iter().rev().find(|(b, _)| *b <= t).map(|(_, a)| a.clone()).unwrap_or_default();
        self.v(|v| {
            v.set_onizleme_zamani(s(sure::yaz(t)));
            v.set_onizleme_bolumu(s(bolum));
        });
        let kova = (oran as f64 * KOVA).round() as i64;
        if !i.yerel || i.goruntu_yok || self.onizleme_kova.replace(kova) == kova {
            return;
        }
        if let Some(k) = self.kareler.borrow().get(&kova) {
            self.v(|v| v.set_onizleme(k.clone()));
            return;
        }
        self.onizleyici().iste(Istek::Kare { yol: i.adres.clone(), t: kova as f64 / KOVA * sure, kova });
    }

    fn onizleme_geldi(&self, yol: &str, kova: i64, kare: Kare) {
        if self.izleme.borrow().as_ref().is_none_or(|i| i.adres != yol) {
            return;
        }
        let g = Image::from_rgb8(kare);
        self.kareler.borrow_mut().insert(kova, g.clone());
        // geç gelen kare de gösterilir: fare hızlı gezerken önizleme donuk kalmasın
        self.v(|v| {
            v.set_onizleme(g);
            v.set_onizleme_var(true);
        });
    }

    // ── İzler ──

    fn izleri_oku(&self) {
        let Some(m) = self.motor() else { return };
        let v = izleri_coz(&m.oku("track-list").unwrap_or_default());
        let satir = |z: &IzBilgisi| {
            let dil = if z.dil.is_empty() { String::new() } else { altyazi::dil_adi(&z.dil) };
            let ad = match (dil.is_empty(), z.ad.is_empty()) {
                (false, _) => dil.clone(),
                (true, false) => z.ad.clone(),
                _ if z.dis.is_some() => "Yandaki dosya".into(),
                _ => format!("{}. iz", z.id),
            };
            let mut alt = Vec::new();
            // mpv adsız yan dosyaya uzantısını ad olarak yazar
            let uzanti = z.dis.as_deref().map(|y| siralama::uzanti(Path::new(y))).unwrap_or_default();
            if !dil.is_empty() && !z.ad.is_empty() && z.ad != uzanti && altyazi::kisa_dil(&z.ad) != altyazi::kisa_dil(&z.dil) {
                alt.push(z.ad.clone());
            }
            if z.zorunlu {
                alt.push("yalnız yabancı sözler".into());
            }
            if z.dis.is_some() {
                alt.push("dış dosya".into());
            }
            if z.tur == "audio" {
                alt.push(kanal_adi(z.kanal));
            }
            alt.push(kod_adi(&z.kod));
            alt.retain(|x| !x.is_empty());
            alt.dedup();
            Iz { kimlik: s(z.id.to_string()), ad: s(ad), alt: s(alt.join(", ")), secili: z.secili }
        };
        let ikincide = v.iter().any(|z| z.tur == "sub" && z.ikinci);
        let mut ikinciler = vec![Iz { kimlik: s("no"), ad: s("Kapalı"), alt: s(""), secili: !ikincide }];
        ikinciler.extend(v.iter().filter(|z| z.tur == "sub" && !z.secili && !z.resim()).map(|z| Iz { secili: z.ikinci, ..satir(z) }));
        let alt_secili = v.iter().any(|z| z.tur == "sub" && z.secili);
        let mut altlar = vec![Iz { kimlik: s("no"), ad: s("Kapalı"), alt: s(""), secili: !alt_secili }];
        altlar.extend(v.iter().filter(|z| z.tur == "sub").map(satir));
        let sesler = v.iter().filter(|z| z.tur == "audio").map(satir).collect();
        if let Some(i) = self.izleme.borrow_mut().as_mut() {
            i.izler = v;
        }
        self.v(|x| {
            x.set_altyazilar(model(altlar));
            x.set_ikinciler(model(if ikinciler.len() > 1 { ikinciler } else { vec![] }));
            x.set_sesler(model(sesler));
        });
    }

    /// Dosya açılınca hangi ses ve altyazı: önce bu dosyada seçilen, sonra bu dizide seçilen, sonra tercih dili
    fn izleri_sec(&self, m: &Motor) {
        let k = {
            let i = self.izleme.borrow();
            let Some(i) = i.as_ref() else { return };
            let g = self.gecmis.borrow();
            let kayit = g.bul(&i.adres);
            let tercih = self.ayar.borrow().tercih_dili.clone();
            let dizi = self.diziler.borrow().bul(&siralama::dizi_anahtari(&i.adres));
            izler::karar(&i.izler, kayit.and_then(|k| k.altyazi.as_deref()), kayit.and_then(|k| k.ses.as_deref()), &dizi, &tercih)
        };
        if let Some(a) = k.ses {
            m.yaz("aid", &a);
        }
        m.yaz("sid", k.altyazi.as_deref().unwrap_or("no"));
        m.yaz("secondary-sid", k.ikinci.as_deref().unwrap_or("no"));
        self.izleri_oku();
    }

    /// Bu dizinin öteki bölümlerinde de geçerli olacak seçim
    fn dizide_hatirla(&self, f: impl FnOnce(&mut Dizi)) {
        let Some(a) = self.izleme.borrow().as_ref().map(|i| siralama::dizi_anahtari(&i.adres)) else { return };
        let sakla = self.ayar.borrow().gecmis_tut;
        self.diziler.borrow_mut().degistir(&a, simdi(), sakla, f);
    }

    fn iz(&self, tur: &str, kimlik: &str) -> Option<IzBilgisi> {
        self.izleme.borrow().as_ref()?.izler.iter().find(|z| z.tur == tur && z.id.to_string() == kimlik).cloned()
    }

    fn altyazi_yukle(&self, m: &Motor, y: &altyazi::Yandaki, ad: &str, sec: bool) -> bool {
        // kodlama yalnız bu dosya okunurken geçerli
        m.yaz("sub-codepage", y.kodlama.unwrap_or("auto"));
        let dil = y.dil.clone().unwrap_or_default();
        let tamam = m.komut("sub-add", &[&y.yol.to_string_lossy(), if sec { "select" } else { "auto" }, ad, &dil]);
        m.yaz("sub-codepage", "auto");
        tamam
    }

    fn altyazi_ekle(&self, adresler: Vec<String>) {
        let Some(m) = self.motor() else { return };
        let mut son = None;
        for a in adresler {
            let yol = PathBuf::from(adres_coz(&a, None));
            let ad = siralama::gorunen_ad(&yol);
            if self.altyazi_yukle(&m, &altyazi::incele(&yol), &ad, true) {
                son = Some(yol.to_string_lossy().into_owned());
            } else {
                self.osd("Bu altyazı okunamadı");
            }
        }
        if let Some(y) = son {
            self.izleri_oku();
            self.iz_kaydet(Some(y), None);
            // öteki bölümlerin yanındaki altyazılar da açılsın
            let z = self.izleme.borrow().as_ref().and_then(|i| i.izler.iter().find(|z| z.tur == "sub" && z.secili).cloned());
            if let Some(z) = z {
                self.dizide_hatirla(|d| d.altyazi = Some(IzTercihi::izden(&z)));
            }
            self.osd("Altyazı eklendi");
        }
    }

    fn iz_kaydet(&self, altyazi: Option<String>, ses: Option<String>) {
        self.kaydet(false);
        if let Some(i) = self.izleme.borrow().as_ref() {
            self.gecmis.borrow_mut().iz_sec(&i.adres, altyazi, ses);
        }
    }

    fn altyazi_sec(&self, kimlik: &str) {
        let Some(m) = self.motor() else { return };
        let z = self.iz("sub", kimlik);
        if z.as_ref().is_some_and(|z| z.ikinci) {
            // aynı iz iki yerde birden olmaz
            m.yaz("secondary-sid", "no");
        }
        m.yaz("sid", kimlik);
        let t = z.as_ref().map_or_else(IzTercihi::kapali, IzTercihi::izden);
        self.dizide_hatirla(|d| d.altyazi = Some(t));
        self.iz_kaydet(Some(z.and_then(|z| z.dis).unwrap_or_else(|| kimlik.into())), None);
        self.izleri_oku();
    }

    fn ses_sec(&self, kimlik: &str) {
        let Some(m) = self.motor() else { return };
        m.yaz("aid", kimlik);
        if let Some(z) = self.iz("audio", kimlik) {
            self.dizide_hatirla(|d| d.ses = Some(IzTercihi::izden(&z)));
        }
        self.iz_kaydet(None, Some(kimlik.into()));
        self.izleri_oku();
    }

    fn ikinci_sec(&self, kimlik: &str) {
        let Some(m) = self.motor() else { return };
        m.yaz("secondary-sid", kimlik);
        let t = self.iz("sub", kimlik).map(|z| IzTercihi::izden(&z));
        self.dizide_hatirla(|d| d.ikinci = t);
        self.izleri_oku();
        self.altyazi_yeri();
    }

    /// C tuşu: ikinci altyazıyı açar, kapatır
    fn ikinci_cevir(&self) {
        let (acik, oneri) = match self.izleme.borrow().as_ref() {
            Some(i) => (i.izler.iter().any(|z| z.ikinci), izler::ikinci_onerisi(&i.izler).map(|z| z.id.to_string())),
            None => return,
        };
        if acik {
            self.ikinci_sec("no");
            return self.osd("İkinci altyazı: Kapalı");
        }
        let Some(k) = oneri else { return self.osd("Gösterilecek ikinci altyazı yok") };
        self.ikinci_sec(&k);
        let ad = self.v(|v| slint::Model::iter(&v.get_ikinciler()).find(|z| z.secili).map(|z| z.ad.to_string()).unwrap_or_default());
        self.osd(&format!("İkinci altyazı: {}", ad.unwrap_or_default()));
    }

    /// V ve B tuşları: sıradaki iz
    fn iz_dolas(&self, tur: &str) {
        let izler: Vec<IzBilgisi> = match self.izleme.borrow().as_ref() {
            Some(i) => i.izler.iter().filter(|z| z.tur == tur).cloned().collect(),
            None => return,
        };
        let altyazi = tur == "sub";
        if izler.is_empty() {
            return self.osd(if altyazi { "Altyazı yok" } else { "Ses izi yok" });
        }
        let yeni = match izler.iter().position(|z| z.secili) {
            None => Some(0),
            Some(i) if i + 1 < izler.len() => Some(i + 1),
            Some(_) if altyazi => None,
            Some(_) => Some(0),
        };
        let kimlik = yeni.map_or("no".to_string(), |i| izler[i].id.to_string());
        if altyazi { self.altyazi_sec(&kimlik) } else { self.ses_sec(&kimlik) }
        let ad = self.v(|v| {
            let m = if altyazi { v.get_altyazilar() } else { v.get_sesler() };
            slint::Model::iter(&m).find(|z| z.secili).map(|z| z.ad.to_string()).unwrap_or_default()
        });
        self.osd(&format!("{}: {}", if altyazi { "Altyazı" } else { "Ses" }, ad.unwrap_or_default()));
    }

    fn altyazi_gorunumu(&self) {
        let a = self.ayar.borrow().clone();
        if let Some(m) = self.motor() {
            m.yaz("sub-color", renk_kodu(&a.altyazi_rengi));
            m.yaz("sub-border-style", if a.altyazi_zemini { "background-box" } else { "outline-and-shadow" });
            m.yaz("sub-back-color", if a.altyazi_zemini { "#C0101018" } else { "#00000000" });
            m.yaz("sub-ass-override", if a.altyazi_zorla { "force" } else { "scale" });
        }
        self.altyazi_yeri();
        self.v(|v| {
            v.set_a_renk(RENKLER.iter().position(|(ad, _)| *ad == a.altyazi_rengi).unwrap_or(0) as i32);
            v.set_a_zemin(a.altyazi_zemini);
            v.set_a_zorla(a.altyazi_zorla);
            v.set_altyazi_boyut(s(format!("%{:.0}", a.altyazi_boyutu * 100.0)));
            v.set_altyazi_yer(if a.altyazi_konumu >= 100 { s("Altta") } else { s(format!("%{} yukarıda", 100 - a.altyazi_konumu)) });
        });
    }

    /// Kontroller açıkken altyazı çubuğun üstüne çıkar
    fn altyazi_yeri(&self) {
        let (Some(p), Some(m)) = (self.pencere.upgrade(), self.motor()) else { return };
        let v = p.global::<Veri>();
        let boy = p.window().size().height as f64 / p.window().scale_factor() as f64;
        let mut yer = self.ayar.borrow().altyazi_konumu as f64;
        if v.get_kontroller() && !v.get_mini() && boy > 0.0 {
            yer = yer.min(100.0 * (1.0 - 68.0 / boy));
        }
        m.yaz("sub-pos", &format!("{yer:.0}"));
        // ikinci altyazı üstte; başlık görünürken onun altına iner
        let ust = if v.get_kontroller() && !v.get_mini() && boy > 0.0 { 100.0 * 60.0 / boy } else { 0.0 };
        m.yaz("secondary-sub-pos", &format!("{ust:.0}"));
        // küçük pencerede de okunsun
        let boyut = self.ayar.borrow().altyazi_boyutu * if v.get_mini() { 1.7 } else { 1.0 };
        m.yaz("sub-scale", &format!("{boyut:.2}"));
    }

    fn gecikmeleri_goster(&self) {
        let oku = |ad: &str| self.motor().and_then(|m| m.sayi(ad)).unwrap_or(0.0);
        let yaz = |d: f64| {
            if d.abs() < 0.001 {
                return s("0 sn");
            }
            s(format!("{d:+.1} sn").replace('.', ","))
        };
        let (a, b) = (oku("sub-delay"), oku("audio-delay"));
        self.v(|v| {
            v.set_altyazi_gecikme(yaz(a));
            v.set_ses_gecikme(yaz(b));
        });
    }

    fn gecikme(&self, ad: &str, fark: Option<f64>) {
        let Some(m) = self.motor() else { return };
        let yeni = fark.map_or(0.0, |f| m.sayi(ad).unwrap_or(0.0) + f);
        m.yaz(ad, &format!("{yeni:.3}"));
        self.gecikmeleri_goster();
        self.kaydet(false);
        if let Some(i) = self.izleme.borrow().as_ref() {
            let d = |ad: &str| m.sayi(ad).unwrap_or(0.0);
            self.gecmis.borrow_mut().gecikme_sec(&i.adres, d("sub-delay"), d("audio-delay"));
        }
        let (ne, d) = self
            .v(|v| if ad == "sub-delay" { ("Altyazı gecikmesi", v.get_altyazi_gecikme()) } else { ("Ses gecikmesi", v.get_ses_gecikme()) })
            .unwrap_or_default();
        self.osd(&format!("{ne}: {d}"));
    }

    // ── Oynatma işleri ──

    fn duraklat(&self, istek: Option<bool>) {
        let Some(simdi) = self.izleme.borrow().as_ref().map(|i| i.anlik.duraklatildi) else { return };
        if self.izleme.borrow().as_ref().is_some_and(|i| i.sonda) {
            // bitmiş videoda oynat, baştan başlatır
            if istek != Some(true) {
                self.bastan_oynat();
            }
            return;
        }
        if let Some(m) = self.motor() {
            m.yaz("pause", if istek.unwrap_or(!simdi) { "yes" } else { "no" });
        }
    }

    fn sar(&self, t: f64, kesin: bool) {
        let (Some(m), Some(a)) = (self.motor(), self.izleme.borrow().as_ref().map(|i| i.anlik)) else { return };
        let t = if a.sure > 0.0 { t.clamp(0.0, (a.sure - 0.1).max(0.0)) } else { t.max(0.0) };
        m.sar(t, kesin);
        if let Some(i) = self.izleme.borrow_mut().as_mut() {
            i.anlik.konum = t;
            i.sonda = false;
        }
        self.v(|v| v.set_sonda(false));
        self.konumu_goster(false);
    }

    fn atla(&self, fark: f64) {
        let Some(a) = self.izleme.borrow().as_ref().map(|i| i.anlik) else { return };
        let t = (a.konum + fark).max(0.0);
        self.sar(t, true);
        let isaret = if fark < 0.0 { "−" } else { "+" };
        self.osd(&format!("{isaret}{:.0} sn   {}", fark.abs(), sure::yaz(if a.sure > 0.0 { t.min(a.sure) } else { t })));
    }

    fn ses_uygula(&self, ses: f64) {
        let ses = ses.clamp(0.0, 150.0).round();
        self.ayar.borrow_mut().ses = ses;
        if let Some(m) = self.motor() {
            m.yaz("volume", &ses.min(100.0).to_string());
        }
        self.ses_zinciri();
        self.v(|v| v.set_ses(ses as f32));
        self.ayari_geciktirip_yaz();
        self.medya_bildir();
    }

    /// Gece modu ve %100 üstü ses mpv süzgeciyle yapılır; değişmediyse dokunulmaz
    fn ses_zinciri(&self) {
        let duzen = self.motor().and_then(|m| m.oku("audio-params/channels")).or_else(|| {
            self.izleme.borrow().as_ref().and_then(|i| i.izler.iter().find(|z| z.tur == "audio" && z.secili).map(|z| z.duzen.clone()))
        });
        self.zincir_kur(&duzen.unwrap_or_default());
    }

    fn zincir_kur(&self, duzen: &str) {
        let Some(m) = self.motor() else { return };
        let (gece, ses) = {
            let a = self.ayar.borrow();
            (a.gece_modu, a.ses)
        };
        let yeni = suzgec::zincir(gece, duzen, ses);
        let eski = self.suzgec.replace(yeni.clone());
        if eski == yeni {
            return;
        }
        // yalnız yükseltme değiştiyse zincir yeniden kurulmaz: ses kesilmesin
        let govde = |z: &str| z.split_once("@guc").map(|(g, _)| g.to_string());
        if govde(&eski).is_some()
            && govde(&eski) == govde(&yeni)
            && m.komut("af-command", &["guc", "volume", &format!("{:.3}", suzgec::kazanc(ses)), "volume"])
        {
            return;
        }
        m.yaz("af", &yeni);
    }

    fn gece_cevir(&self) {
        self.ayar_degistir(|a| a.gece_modu = !a.gece_modu);
        self.ses_zinciri();
        self.osd(if self.ayar.borrow().gece_modu { "Gece modu açık: sesler dengelendi" } else { "Gece modu kapalı" });
    }

    fn ses(&self, ses: f64) {
        self.ses_uygula(ses);
        if self.sessiz.get() {
            self.sessiz_yap(false);
        }
        self.osd(&format!("Ses %{:.0}", self.ayar.borrow().ses));
    }

    fn sessiz_yap(&self, acik: bool) {
        self.sessiz.set(acik);
        if let Some(m) = self.motor() {
            m.yaz("mute", if acik { "yes" } else { "no" });
        }
        self.v(|v| v.set_sessiz(acik));
    }

    fn hiz(&self, h: f64) {
        let h = h.clamp(0.25, 4.0);
        if let Some(m) = self.motor() {
            m.yaz("speed", &format!("{h:.2}"));
            self.osd(&format!("Hız {}", sure::hiz(h)));
        }
    }

    fn hiz_adimi(&self, yon: i32) {
        const H: [f64; 10] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];
        let simdi = self.izleme.borrow().as_ref().map_or(1.0, |i| i.anlik.hiz);
        let yeni = if yon > 0 { H.iter().find(|h| **h > simdi + 0.01) } else { H.iter().rev().find(|h| **h < simdi - 0.01) };
        self.hiz(*yeni.unwrap_or(&simdi));
    }

    /// Geçerli yineleme (0 kapalı, 1 bu video, 2 klasör)
    fn dongu(&self) -> i32 {
        self.dongu_elle.get().unwrap_or_else(|| {
            let a = self.ayar.borrow();
            let yerel = self.liste.borrow().get(self.sira.get()).is_some_and(|a| !adres_mi(a));
            bitince::varsayilan_dongu(self.bolumlu.get(), yerel, &a.tek_video_bitince, &a.bolum_bitince)
        })
    }

    fn dongu_ayarla(&self, d: i32) {
        self.dongu_elle.set(Some(d.clamp(0, 2)));
        self.dongu_uygula();
        self.medya_bildir();
        self.osd(["Tekrar kapalı", "Bu video tekrarlanıyor", "Klasör tekrarlanıyor"][self.dongu() as usize]);
        // bitip durmuş video, tekrar açılınca yeniden başlar
        if self.dongu() != bitince::KAPALI && self.izleme.borrow().as_ref().is_some_and(|i| i.sonda) {
            self.bastan_oynat();
        }
    }

    /// Tek videoyu mpv kendi yineler: dosya kapanmadan başa sarar
    fn dongu_uygula(&self) {
        let (d, n) = (self.dongu(), self.liste.borrow().len());
        if let Some(m) = self.motor() {
            m.yaz("loop-file", if d == bitince::VIDEO || (d == bitince::KLASOR && n == 1) { "inf" } else { "no" });
        }
        self.v(|v| {
            v.set_dongu(d);
            v.set_liste_var(n > 1);
        });
    }

    /// A-B: ilk basış başını, ikinci sonunu seçer, üçüncü bitirir
    fn ab(&self) {
        let (Some(m), Some(a)) = (self.motor(), self.izleme.borrow().as_ref().map(|i| i.anlik)) else { return };
        if a.sure <= 0.0 {
            return;
        }
        let t = m.sayi("time-pos").unwrap_or(a.konum);
        let (ba, bb) = self.v(|v| (v.get_ab_a(), v.get_ab_b())).unwrap_or((-1.0, -1.0));
        let oran = (t / a.sure) as f32;
        if ba < 0.0 {
            m.yaz("ab-loop-a", &format!("{t:.3}"));
            self.aralik((Some(t), None));
            self.v(|v| v.set_ab_a(oran));
            self.osd(&format!("Aralığın başı {}", sure::yaz(t)));
        } else if bb < 0.0 && oran > ba {
            m.yaz("ab-loop-b", &format!("{t:.3}"));
            let bas = self.izleme.borrow().as_ref().and_then(|i| i.aralik.0);
            self.aralik((bas, Some(t)));
            self.v(|v| v.set_ab_b(oran));
            self.osd("Aralık yineleniyor");
        } else {
            m.yaz("ab-loop-a", "no");
            m.yaz("ab-loop-b", "no");
            self.aralik((None, None));
            self.v(|v| {
                v.set_ab_a(-1.0);
                v.set_ab_b(-1.0);
            });
            self.osd("Aralık yineleme bitti");
        }
    }

    fn aralik(&self, a: (Option<f64>, Option<f64>)) {
        if let Some(i) = self.izleme.borrow_mut().as_mut() {
            i.aralik = a;
        }
        self.kesiti_yansit();
    }

    fn kare(&self, ileri: bool) {
        let Some(m) = self.motor() else { return };
        let bekleyen = self.geri_bekleyen.get();
        if ileri {
            // geri sırası bitmediyse bir adım eksilir
            if bekleyen > 0 {
                self.geri_bekleyen.set(bekleyen - 1);
            } else {
                m.komut("frame-step", &[]);
            }
        } else if self.geri_suruyor.get() {
            // tuş basılı tutulursa sıra uzayıp bırakınca sürmesin
            self.geri_bekleyen.set((bekleyen + 1).min(12));
        } else {
            self.geri_adim(&m);
        }
    }

    fn geri_adim(&self, m: &Motor) {
        self.geri_suruyor.set(true);
        m.komut("frame-back-step", &[]);
        // videonun başında adım atılmaz, haber de gelmez
        self.z_geri.start(TimerMode::SingleShot, Duration::from_millis(900), || {
            ile(|u| {
                u.geri_suruyor.set(false);
                u.geri_bekleyen.set(0);
            })
        });
    }

    /// Adımın karesi geldi: sıradaki basış
    fn geri_bitti(&self) {
        if !self.geri_suruyor.replace(false) {
            return;
        }
        self.z_geri.stop();
        let n = self.geri_bekleyen.get();
        if n > 0
            && let Some(m) = self.motor()
        {
            self.geri_bekleyen.set(n - 1);
            self.geri_adim(&m);
        }
    }

    fn bolum_atla(&self, yon: i32) {
        let Some((konum, bolumler)) = self.izleme.borrow().as_ref().map(|i| (i.anlik.konum, i.bolumler.clone())) else { return };
        let hedef = if yon > 0 {
            bolumler.iter().find(|(t, _)| *t > konum + 0.5)
        } else {
            // bölümün başındaysak bir öncekine
            bolumler.iter().rev().find(|(t, _)| *t < konum - 3.0).or(bolumler.first())
        };
        match hedef {
            Some((t, ad)) => {
                self.sar(*t, true);
                self.osd(ad);
            }
            None => self.osd(if bolumler.is_empty() { "Bu videoda bölüm yok" } else { "Son bölümdesin" }),
        }
    }

    fn goruntu_al(&self) {
        let (Some(m), Some((adres, konum))) = (self.motor(), self.izleme.borrow().as_ref().map(|i| (i.adres.clone(), i.anlik.konum))) else {
            return;
        };
        let k = self.ayar.borrow().goruntu_klasoru.clone();
        let klasor = if k.is_empty() {
            dirs::picture_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir).join("Curtain")
        } else {
            PathBuf::from(k)
        };
        let ad: String = gorunen_ad(&adres).chars().map(|c| if c == '/' { '-' } else { c }).take(120).collect();
        let mpv = m.mpv.clone();
        // PNG sıkıştırma arayüzü bekletmesin
        std::thread::spawn(move || {
            let sonuc = std::fs::create_dir_all(&klasor).map_err(|e| e.to_string()).and_then(|_| {
                let govde = format!("{ad} {}", sure::yaz(konum));
                let yol = (1..1000)
                    .map(|n| klasor.join(if n == 1 { format!("{govde}.png") } else { format!("{govde} ({n}).png") }))
                    .find(|y| !y.exists())
                    .ok_or("yer yok")?;
                mpv.command("screenshot-to-file", &[&yol.to_string_lossy(), "subtitles"]).map_err(|e| format!("{e:?}"))
            });
            let metin = match sonuc {
                Ok(()) => format!("Görüntü kaydedildi: {}", siralama::dosya_adi(&klasor)),
                Err(e) => {
                    log::warn!("görüntü kaydedilemedi: {e}");
                    "Görüntü kaydedilemedi".into()
                }
            };
            gonder(Komut::Bilgi(metin));
        });
    }

    // ── Pencere ──

    fn tam_ekran(&self, istek: Option<bool>) {
        let Some(p) = self.pencere.upgrade() else { return };
        if self.v(|v| v.get_mini()).unwrap_or(false) {
            self.mini_degistir();
        }
        let yeni = istek.unwrap_or(!p.window().is_fullscreen());
        p.window().set_fullscreen(yeni);
        self.v(|v| v.set_tam_ekran(yeni));
        self.medya_bildir();
    }

    fn mini_degistir(&self) {
        let Some(p) = self.pencere.upgrade() else { return };
        let v = p.global::<Veri>();
        let acilacak = !v.get_mini();
        if acilacak && (!v.get_ustte_var() || self.izleme.borrow().is_none()) {
            return;
        }
        if acilacak && p.window().is_fullscreen() {
            p.window().set_fullscreen(false);
            v.set_tam_ekran(false);
        }
        v.set_panel(Panel::Yok);
        v.set_mini(acilacak);
        let oran = self.motor().and_then(|m| Some(m.sayi("dheight")? / m.sayi("dwidth")?)).filter(|o| o.is_finite()).unwrap_or(0.5625);
        let (w, h) = (416, (416.0 * oran).clamp(160.0, 460.0) as i32);
        if matches!(ekran_tutamaci(p.window()), cizim::Ekran::X11(_)) {
            use slint::winit_030::winit::{dpi::LogicalSize, window::WindowLevel};
            p.window().with_winit_window(|x| {
                x.set_window_level(if acilacak { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
                x.set_decorations(!acilacak);
                let b = if acilacak { LogicalSize::new(w, h) } else { LogicalSize::new(1120, 680) };
                let _ = x.request_inner_size(b);
            });
        } else {
            // en küçük boyut sınırı bileşikçiye ulaşsın
            Timer::single_shot(Duration::from_millis(80), move || dbus::kucuk_pencere(acilacak, w, h));
        }
        self.altyazi_yeri();
        self.kontrolleri_goster();
    }

    fn imlec(&self, gorunur: bool) {
        if let Some(p) = self.pencere.upgrade() {
            p.window().with_winit_window(|w| w.set_cursor_visible(gorunur));
        }
    }

    fn kontrolleri_goster(&self) {
        if self.izleme.borrow().is_none() {
            return;
        }
        let gizliydi = self.v(|v| !v.get_kontroller()).unwrap_or(false);
        if gizliydi {
            self.v(|v| v.set_kontroller(true));
            self.konumu_goster(true);
            self.altyazi_yeri();
            self.imlec(true);
        }
        self.z_gizle.start(TimerMode::SingleShot, Duration::from_secs(2), || {
            ile(|u| {
                let mesgul = u.uzerinde.get()
                    || u.surukleniyor.get()
                    || u.v(|v| v.get_panel() != Panel::Yok || v.get_kutu() != Kutu::Yok).unwrap_or(true);
                if !mesgul && u.izleme.borrow().is_some() {
                    u.v(|v| v.set_kontroller(false));
                    u.altyazi_yeri();
                    u.imlec(false);
                }
            })
        });
    }

    fn osd(&self, metin: &str) {
        self.osd_sure(metin, 1300);
    }

    fn osd_uzun(&self, metin: &str) {
        self.osd_sure(metin, 4000);
    }

    fn osd_sure(&self, metin: &str, ms: u64) {
        if self.izleme.borrow().is_none() {
            return;
        }
        self.v(|v| {
            v.set_osd(s(metin));
            v.set_osd_acik(true);
        });
        self.z_osd.start(TimerMode::SingleShot, Duration::from_millis(ms), || {
            ile(|u| {
                u.v(|v| v.set_osd_acik(false));
            })
        });
    }

    fn kutu_kapat(&self) {
        self.v(|v| {
            if v.get_kutu() != Kutu::Yok {
                v.set_kutu(Kutu::Yok);
                v.set_odak_sayaci(v.get_odak_sayaci() + 1);
            }
        });
    }

    fn panel(&self, p: Panel) {
        let acik = self.v(|v| {
            let yeni = if v.get_panel() == p { Panel::Yok } else { p };
            v.set_panel(yeni);
            if yeni == Panel::Yok {
                v.set_odak_sayaci(v.get_odak_sayaci() + 1);
            }
            yeni
        });
        match acik {
            Some(Panel::Liste) => {
                self.kaydet(false);
                self.listeyi_goster();
            }
            Some(Panel::Bilgi) => {
                self.bilgiyi_goster();
                self.z_bilgi.start(TimerMode::Repeated, Duration::from_secs(1), || ile(|u| u.bilgiyi_goster()));
            }
            _ => {}
        }
        if acik != Some(Panel::Bilgi) {
            self.z_bilgi.stop();
        }
        self.kontrolleri_goster();
    }

    fn bilgiyi_goster(&self) {
        let Some(m) = self.motor() else { return };
        let i = self.izleme.borrow();
        let Some(i) = i.as_ref() else { return };
        let o = |ad: &str| m.oku(ad).filter(|d| !d.is_empty());
        let mut v: Vec<(&str, String)> = vec![("Dosya", if i.yerel { siralama::dosya_adi(Path::new(&i.adres)) } else { i.adres.clone() })];
        if i.yerel && let Some(k) = Path::new(&i.adres).parent() {
            v.push(("Klasör", k.to_string_lossy().into_owned()));
        }
        if let Some(b) = m.sayi("file-size") {
            v.push(("Boyut", sure::boyut(b as u64)));
        }
        if let (Some(w), Some(h)) = (o("video-params/w"), o("video-params/h")) {
            let fps = m.sayi("container-fps").map(|f| format!(", saniyede {} kare", format!("{f:.2}").trim_end_matches("0").trim_end_matches('.').replace('.', ","))).unwrap_or_default();
            v.push(("Görüntü", format!("{w}×{h}{fps}")));
        }
        if let Some(k) = o("video-format") {
            let hdr = matches!(o("video-params/gamma").as_deref(), Some("pq" | "hlg"));
            v.push(("Görüntü biçimi", format!("{}{}", kod_adi(&k), if hdr { ", HDR" } else { "" })));
        }
        if !i.goruntu_yok {
            let kart = cizim::EKRAN_KARTI.get().map_or("ekran kartı", |k| k.as_str());
            v.push(("Çözme", match i.donanim.as_str() {
                "" | "no" if !self.ayar.borrow().donanim_cozme => "İşlemciyle (ayarlardan kapalı)".into(),
                "" | "no" => "İşlemciyle; ekran kartı bu biçimi çözemedi".into(),
                d => format!("Ekran kartıyla: {d}, {kart}"),
            }));
            let dusen = m.sayi("frame-drop-count").unwrap_or(0.0) + m.sayi("decoder-frame-drop-count").unwrap_or(0.0);
            v.push(("Atlanan kare", format!("{dusen:.0}")));
        }
        if let Some(k) = o("audio-codec-name") {
            let kanal = m.sayi("audio-params/channel-count").map(|n| kanal_adi(n as i64)).unwrap_or_default();
            let hz = m.sayi("audio-params/samplerate").map(|h| format!("{:.1} kHz", h / 1000.0).replace(".0 ", " ").replace('.', ",")).unwrap_or_default();
            v.push(("Ses", [kod_adi(&k), kanal, hz].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")));
        }
        let akis = m.sayi("video-bitrate").unwrap_or(0.0) + m.sayi("audio-bitrate").unwrap_or(0.0);
        if akis > 0.0 {
            v.push(("Akış", format!("{:.1} Mbit/sn", akis / 1e6).replace('.', ",")));
        }
        let satirlar = v.into_iter().map(|(ad, d)| Satir { ad: s(ad), deger: s(d) }).collect();
        self.v(|v| v.set_bilgi(model(satirlar)));
    }

    // ── Masaüstü ──

    fn medya_bildir(&self) {
        let i = self.izleme.borrow();
        let n = self.liste.borrow().len();
        let a = i.as_ref().map(|i| i.anlik).unwrap_or_default();
        let adres = i.as_ref().map(|i| i.adres.clone()).unwrap_or_default();
        let gorsel = i.as_ref().filter(|i| i.yerel).map(|i| kapak_yolu(&i.adres)).filter(|y| y.exists());
        let (baslik, tam_ekran) = self.v(|v| (v.get_baslik().to_string(), v.get_tam_ekran())).unwrap_or_default();
        self.medya.bildir(MedyaDurumu {
            acik: i.is_some(),
            oynuyor: i.is_some() && !a.duraklatildi,
            baslik,
            adres: if adres_mi(&adres) { adres } else { url::Url::from_file_path(&adres).map(String::from).unwrap_or_default() },
            gorsel: gorsel.and_then(|y| url::Url::from_file_path(y).ok()).map(String::from),
            sure: a.sure,
            konum: a.konum,
            hiz: if a.hiz > 0.0 { a.hiz } else { 1.0 },
            ses: self.ayar.borrow().ses,
            onceki: self.sira.get() > 0,
            sonraki: self.sira.get() + 1 < n,
            dongu: if i.is_some() { self.dongu() } else { 0 },
            tam_ekran,
            sira: self.medya_sira.get(),
        });
    }

    fn uykuyu_ayarla(&self, engelle: bool) {
        if self.uyku.replace(engelle) != engelle && !wayland::uykuyu_engelle(engelle) {
            dbus::uykuyu_engelle(engelle);
        }
    }

    // ── Ayarlar ──

    fn ayarlari_yansit(&self) {
        let a = self.ayar.borrow().clone();
        let hareketsiz = self.hareketsiz();
        if let Some(p) = self.pencere.upgrade() {
            p.global::<Tema>().set_hareketsiz(hareketsiz);
        }
        self.v(|v| {
            v.set_a_hareketsiz(a.hareketi_azalt);
            v.set_a_tek_pencere(a.tek_pencere);
            v.set_a_devam(a.kaldigin_yerden);
            v.set_a_tek_bitince(if a.tek_video_bitince == "dur" { 1 } else { 0 });
            v.set_a_bolum_bitince(BOLUM_BITINCE.iter().position(|b| *b == a.bolum_bitince).unwrap_or(0) as i32);
            v.set_a_gecmis(a.gecmis_tut);
            v.set_a_donanim(a.donanim_cozme);
            v.set_a_dil(s(&a.tercih_dili));
            v.set_a_atlama(a.atlama as i32);
            v.set_a_gece(a.gece_modu);
            v.set_ses(a.ses as f32);
        });
        self.altyazi_gorunumu();
    }

    fn ayar_degistir(&self, f: impl FnOnce(&mut Ayarlar)) {
        f(&mut self.ayar.borrow_mut());
        self.ayarlari_yansit();
        self.ayari_geciktirip_yaz();
    }

    /// Ses kaydırılırken her adımda diske yazılmaz
    fn ayari_geciktirip_yaz(&self) {
        self.z_ayar.start(TimerMode::SingleShot, Duration::from_millis(600), || ile(|u| u.ayar.borrow().yaz(&ayarlar::ayar_yolu())));
    }

    fn ayar(&self, ad: &str) {
        self.ayar_degistir(|a| match ad {
            "hareketsiz" => a.hareketi_azalt = !a.hareketi_azalt,
            "tek-pencere" => a.tek_pencere = !a.tek_pencere,
            "devam" => a.kaldigin_yerden = !a.kaldigin_yerden,
            "tek-bastan" => a.tek_video_bitince = "bastan".into(),
            "tek-dur" => a.tek_video_bitince = "dur".into(),
            "bolum-siradaki" | "bolum-bastan" | "bolum-dur" => a.bolum_bitince = ad["bolum-".len()..].into(),
            "gecmis" => a.gecmis_tut = !a.gecmis_tut,
            "donanim" => a.donanim_cozme = !a.donanim_cozme,
            "kalan" => a.kalan_goster = !a.kalan_goster,
            "zemin" => a.altyazi_zemini = !a.altyazi_zemini,
            "zorla" => a.altyazi_zorla = !a.altyazi_zorla,
            _ => {
                if let Some(n) = ad.strip_prefix("atlama").and_then(|n| n.parse().ok()) {
                    a.atlama = n;
                } else if let Some((r, _)) = ad.strip_prefix("renk").and_then(|n| RENKLER.get(n.parse::<usize>().ok()?)) {
                    a.altyazi_rengi = r.to_string();
                }
            }
        });
        if ad == "donanim" && let Some(m) = self.motor() {
            m.yaz("hwdec", if self.ayar.borrow().donanim_cozme { "auto-safe" } else { "no" });
        }
        if ad.starts_with("tek-b") || ad.starts_with("tek-d") || ad.starts_with("bolum-") {
            // ayar, düğmeyle seçileni geçersiz kılar
            self.dongu_elle.set(None);
            self.dongu_uygula();
            self.medya_bildir();
        }
        if ad == "kalan" {
            self.konumu_goster(true);
        }
    }

    // ── Komutlar ──

    pub fn komut(&self, k: Komut) {
        match k {
            Komut::Ac(v) => self.ac(v),
            Komut::AltyaziEkle(v) => self.altyazi_ekle(v),
            Komut::OneGetir(b) => {
                if let Some(p) = self.pencere.upgrade() {
                    p.window().set_minimized(false);
                    p.window().with_winit_window(|w| w.focus_window());
                }
                if !b.is_some_and(|b| wayland::one_getir(&b)) && dbus::kwin_var() {
                    dbus::kwin_one_getir();
                }
            }
            Komut::Duraklat(d) => self.duraklat(d),
            Komut::Sonraki => self.oynat(self.sira.get() + 1, false),
            Komut::Onceki => {
                if self.sira.get() > 0 {
                    self.oynat(self.sira.get() - 1, false);
                }
            }
            Komut::Atla(f) => self.atla(f),
            Komut::Sar(t) => self.sar(t, true),
            Komut::Ses(x) => self.ses(x),
            Komut::Hiz(h) => self.hiz(h),
            Komut::Dongu(d) => self.dongu_ayarla(d.unwrap_or_else(|| bitince::sonraki_dongu(self.dongu(), self.liste.borrow().len()))),
            Komut::TamEkran(d) => self.tam_ekran(d),
            Komut::Kapat => self.kapat(),
            Komut::Cik => self.cik(),
            Komut::Bilgi(m) => {
                if self.izleme.borrow().is_none() {
                    // ana ekranda yalnız dosya seçicinin açılamaması haber verilir
                    return self.hata("Dosya seçici açılamadı", "Dosyayı ya da klasörü pencereye bırakabilirsin.", "", false);
                }
                self.osd(&m);
                self.medya_bildir();
            }
            Komut::KesitIlerledi(o) => self.kesit_ilerledi(o),
            Komut::KesitBitti(s) => self.kesit_bitti(s),
        }
    }

    pub fn cik(&self) {
        self.kaydet(true);
        self.kapak_iste();
        *self.izleme.borrow_mut() = None;
        if let Some(m) = self.motor() {
            m.yaz("pause", "yes");
        }
        self.uykuyu_ayarla(false);
        if self.z_ayar.running() {
            self.ayar.borrow().yaz(&ayarlar::ayar_yolu());
        }
        self.gecmis.borrow_mut().kaydet(true);
        if let Some(p) = self.pencere.upgrade() {
            let _ = p.hide();
        }
        let _ = slint::quit_event_loop();
    }

    /// Olay döngüsü bittikten sonra: son küçük görsel yazılsın
    pub fn son(&self) {
        // süren kesit yarım kalmasın diye dosyası silinir
        self.kesim.borrow_mut().take();
        if let Some(o) = self.onizleme.borrow_mut().take() {
            o.bitir(Duration::from_millis(1500));
        }
        self.motor.borrow_mut().take();
    }

    fn yap(&self, ne: &str) {
        let altyazi_ayari = |f: &dyn Fn(&mut Ayarlar)| {
            self.ayar_degistir(f);
        };
        match ne {
            "dosya-ac" => dbus::dosya_sec(Secim::Dosya),
            "klasor-ac" => dbus::dosya_sec(Secim::Klasor),
            "altyazi-ekle" => dbus::dosya_sec(Secim::Altyazi),
            "adres" => {
                self.v(|v| v.set_kutu(Kutu::Adres));
            }
            "kisayollar" => {
                self.v(|v| {
                    v.set_panel(Panel::Yok);
                    v.set_kutu(Kutu::Kisayol);
                });
            }
            "kutu-kapat" => self.kutu_kapat(),
            "panel-kapat" => {
                self.v(|v| {
                    v.set_panel(Panel::Yok);
                    v.set_odak_sayaci(v.get_odak_sayaci() + 1);
                });
                self.z_bilgi.stop();
                self.kontrolleri_goster();
            }
            "liste" => self.panel(Panel::Liste),
            "altyazi" => self.panel(Panel::Altyazi),
            "ayarlar" => self.panel(Panel::Ayar),
            "bilgi" => self.panel(Panel::Bilgi),
            "kapat" => self.kapat(),
            "cik" => self.cik(),
            "duraklat" => self.duraklat(None),
            "sonraki" => self.komut(Komut::Sonraki),
            "onceki" => self.komut(Komut::Onceki),
            "sessiz" => {
                self.sessiz_yap(!self.sessiz.get());
                self.osd(if self.sessiz.get() { "Ses kapalı" } else { "Ses açık" });
            }
            "tam-ekran" => self.tam_ekran(None),
            "mini" => self.mini_degistir(),
            "goruntu" => self.goruntu_al(),
            "hiz-sonraki" => {
                let h = self.izleme.borrow().as_ref().map_or(1.0, |i| i.anlik.hiz);
                self.hiz(if h >= 1.99 { 1.0 } else { h + 0.25 });
            }
            "dongu" => self.komut(Komut::Dongu(None)),
            "ab" => self.ab(),
            "gece" => self.gece_cevir(),
            "ikinci" => self.ikinci_cevir(),
            "kesit" => self.kesit_sor(),
            "kesit-tam" => self.kesit_baslat(false),
            "kesit-hizli" => self.kesit_baslat(true),
            "kesit-durdur" => self.kesit_durdur(),
            "bastan" => {
                self.sar(0.0, true);
                self.v(|v| v.set_devam_acik(false));
            }
            "gecmis-temizle" => {
                self.gecmis.borrow_mut().temizle();
                self.gecmis.borrow_mut().kaydet(true);
                self.diziler.borrow_mut().temizle();
                for k in ["kucuk", "buyuk"] {
                    let _ = std::fs::remove_dir_all(ayarlar::onbellek_dizini().join(k));
                }
                *self.afis.borrow_mut() = Default::default();
                self.sonlari_goster();
                self.listeyi_goster();
                if self.izleme.borrow().is_none() {
                    self.klasoru_goster();
                }
                self.osd("Geçmiş temizlendi");
            }
            "altyazi-gecikme-" => self.gecikme("sub-delay", Some(-0.1)),
            "altyazi-gecikme+" => self.gecikme("sub-delay", Some(0.1)),
            "altyazi-gecikme0" => self.gecikme("sub-delay", None),
            "ses-gecikme-" => self.gecikme("audio-delay", Some(-0.1)),
            "ses-gecikme+" => self.gecikme("audio-delay", Some(0.1)),
            "ses-gecikme0" => self.gecikme("audio-delay", None),
            "altyazi-boyut-" => altyazi_ayari(&|a| a.altyazi_boyutu = (a.altyazi_boyutu - 0.1).max(0.5)),
            "altyazi-boyut+" => altyazi_ayari(&|a| a.altyazi_boyutu = (a.altyazi_boyutu + 0.1).min(2.5)),
            "altyazi-boyut0" => altyazi_ayari(&|a| a.altyazi_boyutu = 1.0),
            // eksi aşağı, artı yukarı
            "altyazi-yer-" => altyazi_ayari(&|a| a.altyazi_konumu = (a.altyazi_konumu + 5).min(100)),
            "altyazi-yer+" => altyazi_ayari(&|a| a.altyazi_konumu = (a.altyazi_konumu - 5).max(0)),
            "altyazi-yer0" => altyazi_ayari(&|a| a.altyazi_konumu = 100),
            _ => log::warn!("bilinmeyen iş: {ne}"),
        }
    }

    fn tus(&self, t: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        use slint::platform::Key;
        let k = |k: Key| t == SharedString::from(k).as_str();
        let izliyor = self.izleme.borrow().is_some();
        if ctrl {
            match t {
                "o" if shift => self.yap("klasor-ac"),
                "o" => self.yap("dosya-ac"),
                "l" | "u" => self.yap("adres"),
                "q" => self.cik(),
                "w" => self.kapat(),
                _ if k(Key::LeftArrow) && izliyor => self.atla(-10.0),
                _ if k(Key::RightArrow) && izliyor => self.atla(10.0),
                _ => return false,
            }
            return true;
        }
        if alt {
            return false;
        }
        if k(Key::Escape) {
            let (kutu, panel, mini, tam) =
                self.v(|v| (v.get_kutu(), v.get_panel(), v.get_mini(), v.get_tam_ekran())).unwrap_or((Kutu::Yok, Panel::Yok, false, false));
            if kutu != Kutu::Yok {
                self.kutu_kapat();
            } else if panel != Panel::Yok {
                self.yap("panel-kapat");
            } else if mini {
                self.mini_degistir();
            } else if tam {
                self.tam_ekran(Some(false));
            } else if !izliyor && self.klasor.borrow().is_some() {
                self.kapat();
            }
            return true;
        }
        if t == "?" {
            self.yap("kisayollar");
            return true;
        }
        if t.eq_ignore_ascii_case("f") {
            self.tam_ekran(None);
            return true;
        }
        if !izliyor && self.klasor.borrow().is_some() && self.v(|v| v.get_kutu() == Kutu::Yok && v.get_panel() == Panel::Yok).unwrap_or(false) {
            return self.klasor_tusu(t);
        }
        if !izliyor || self.v(|v| v.get_kutu() != Kutu::Yok).unwrap_or(false) {
            return false;
        }
        let adim = self.ayar.borrow().atlama as f64;
        let ses = self.ayar.borrow().ses;
        if k(Key::LeftArrow) {
            self.atla(if shift { -1.0 } else { -adim });
        } else if k(Key::RightArrow) {
            self.atla(if shift { 1.0 } else { adim });
        } else if k(Key::UpArrow) {
            self.ses(ses + 5.0);
        } else if k(Key::DownArrow) {
            self.ses(ses - 5.0);
        } else if k(Key::PageUp) {
            self.bolum_atla(-1);
        } else if k(Key::PageDown) {
            self.bolum_atla(1);
        } else if k(Key::Home) {
            self.sar(0.0, true);
        } else {
            match t {
                " " | "k" | "K" => {
                    self.duraklat(None);
                    let d = self.izleme.borrow().as_ref().is_some_and(|i| i.anlik.duraklatildi);
                    self.osd(if d { "Oynatılıyor" } else { "Duraklatıldı" });
                }
                "j" | "J" => self.atla(-10.0),
                "l" | "L" | "d" | "D" => self.komut(Komut::Dongu(None)),
                "m" | "M" => self.yap("sessiz"),
                // yanındakiler Türkçe Q klavyede aynı yerdeki tuşlar
                "," | "ö" | "Ö" => self.kare(false),
                "." | "ç" | "Ç" => self.kare(true),
                "[" | "ğ" | "Ğ" => self.hiz_adimi(-1),
                "]" | "ü" | "Ü" => self.hiz_adimi(1),
                "s" | "S" => self.goruntu_al(),
                "r" | "R" => self.ab(),
                "n" | "N" => self.komut(Komut::Sonraki),
                "p" | "P" => self.komut(Komut::Onceki),
                "t" | "T" => self.mini_degistir(),
                "v" | "V" => self.iz_dolas("sub"),
                "b" | "B" => self.iz_dolas("audio"),
                "z" | "Z" => self.yap(if shift { "ses-gecikme-" } else { "altyazi-gecikme-" }),
                "x" | "X" => self.yap(if shift { "ses-gecikme+" } else { "altyazi-gecikme+" }),
                "c" | "C" => self.ikinci_cevir(),
                "a" | "A" => self.gece_cevir(),
                "e" | "E" => self.kesit_sor(),
                "g" | "G" => self.yap("liste"),
                "i" | "ı" | "I" | "İ" => self.yap("bilgi"),
                _ => match t.parse::<u32>() {
                    Ok(n @ 0..=9) => {
                        let sure = self.izleme.borrow().as_ref().map_or(0.0, |i| i.anlik.sure);
                        if sure > 0.0 {
                            self.sar(sure * n as f64 / 10.0, true);
                            self.osd(&format!("%{}   {}", n * 10, sure::yaz(sure * n as f64 / 10.0)));
                        }
                    }
                    _ => return false,
                },
            }
        }
        true
    }

    fn tiklandi(&self) {
        // çift tıklamanın ikinci tıkı
        if self.son_cift.get().is_some_and(|c| c.elapsed() < Duration::from_millis(350)) {
            return;
        }
        if self.v(|v| v.get_panel() != Panel::Yok).unwrap_or(false) {
            return self.yap("panel-kapat");
        }
        self.z_tik.start(TimerMode::SingleShot, Duration::from_millis(230), || {
            ile(|u| {
                u.son_tik.set(Some(Instant::now()));
                u.duraklat(None);
            })
        });
    }

    fn cift_tiklandi(&self) {
        self.son_cift.set(Some(Instant::now()));
        if self.z_tik.running() {
            self.z_tik.stop();
        }
        // ağır çift tıkta ilk tık duraklatmış olabilir: geri al
        if self.son_tik.take().is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
            self.duraklat(None);
        }
        if self.v(|v| v.get_mini()).unwrap_or(false) { self.mini_degistir() } else { self.tam_ekran(None) }
    }

    fn surukle(&self) {
        let Some(p) = self.pencere.upgrade() else { return };
        if p.window().is_fullscreen() {
            return;
        }
        self.z_tik.stop();
        p.window().with_winit_window(|w| w.drag_window());
        // Bırakma olayı bileşikçide kalır; Slint fareyi basılı sanmasın
        let z = self.pencere.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(p) = z.upgrade() {
                let _ = p.window().dispatch_event_with_result(slint::platform::WindowEvent::PointerExited);
            }
        });
    }

    fn teker(&self, dy: f32) {
        // fare tekerleği iri, dokunmatik yüzey ufak adımlar yollar
        let b = self.teker.get() + dy;
        if b.abs() < 15.0 {
            self.teker.set(b);
            return;
        }
        self.teker.set(0.0);
        let ses = self.ayar.borrow().ses;
        self.ses(ses + if b > 0.0 { 5.0 } else { -5.0 });
    }

    fn cubuk(&self, oran: f32, bitti: bool) {
        let sure = self.izleme.borrow().as_ref().map_or(0.0, |i| i.anlik.sure);
        if sure <= 0.0 {
            return;
        }
        self.surukleniyor.set(!bitti);
        self.sar(oran as f64 * sure, bitti);
        self.v(|v| {
            v.set_oran(oran);
            v.set_konum_metni(s(sure::yaz(oran as f64 * sure)));
        });
        if bitti {
            self.kontrolleri_goster();
        }
    }

    fn baglantilar(&self, p: &Pencere) {
        let v = p.global::<Veri>();
        v.on_yap(|a| ile(|u| u.yap(&a)));
        v.on_sar(|o, b| ile(|u| u.cubuk(o, b)));
        v.on_onizle(|o| ile(|u| u.onizle(o)));
        v.on_ses_ayarla(|x| ile(|u| u.ses(x as f64)));
        v.on_hiz_ayarla(|h| ile(|u| u.hiz(h as f64)));
        v.on_dongu_ayarla(|d| ile(|u| u.dongu_ayarla(d)));
        v.on_listeden(|i| ile(|u| u.oynat(i as usize, false)));
        v.on_son_ac(|a| ile(|u| u.ac(vec![a.to_string()])));
        v.on_son_sil(|a| {
            // silinen kart olayın içindeyken yok edilmesin
            let a = a.to_string();
            Timer::single_shot(Duration::ZERO, move || {
                ile(|u| {
                    u.gecmis.borrow_mut().sil(&a);
                    u.gecmis.borrow_mut().kaydet(true);
                    for y in [kapak_yolu(&a), sahne_yolu(&a)] {
                        let _ = std::fs::remove_file(y);
                    }
                    u.sonlari_goster();
                    u.v(|v| v.set_odak_sayaci(v.get_odak_sayaci() + 1));
                })
            });
        });
        v.on_afis_oynat(|bastan| ile(|u| u.afisten_oynat(bastan)));
        v.on_ikinci_sec(|k| ile(|u| u.ikinci_sec(&k)));
        v.on_klasorden(|i, bastan| ile(|u| u.klasorden_oynat(i as usize, bastan)));
        v.on_klasorde_gorundu(|i| {
            // kart kurulurken model değişmesin
            Timer::single_shot(Duration::ZERO, move || ile(|u| u.klasorde_gorundu(i as usize)));
        });
        v.on_izlendi_cevir(|i| {
            Timer::single_shot(Duration::ZERO, move || ile(|u| u.izlendi_cevir(i as usize)));
        });
        v.on_altyazi_sec(|k| ile(|u| u.altyazi_sec(&k)));
        v.on_ses_sec(|k| ile(|u| u.ses_sec(&k)));
        v.on_adres_ac(|a| {
            let a = a.trim().to_string();
            if a.is_empty() {
                return;
            }
            Timer::single_shot(Duration::ZERO, move || {
                ile(|u| {
                    // "ornek.com/video.mp4" de yazılabilir
                    let a = if adres_mi(&a) || a.starts_with('/') || a.starts_with("file:") { a } else { format!("https://{a}") };
                    u.kutu_kapat();
                    u.ac(vec![a]);
                })
            });
        });
        v.on_ayar(|a| ile(|u| u.ayar(&a)));
        v.on_dil_ayarla(|d| ile(|u| u.ayar_degistir(|a| a.tercih_dili = d.to_string())));
        v.on_tus(|t, c, sh, a| UYG.with(|u| u.borrow().clone()).is_some_and(|u| u.tus(&t, c, sh, a)));
        v.on_kipirdadi(|| ile(|u| u.kontrolleri_goster()));
        v.on_uzerinde(|b| {
            ile(|u| {
                u.uzerinde.set(b);
                u.kontrolleri_goster();
            })
        });
        v.on_tiklandi(|| ile(|u| u.tiklandi()));
        v.on_cift_tiklandi(|| ile(|u| u.cift_tiklandi()));
        v.on_surukle(|| ile(|u| u.surukle()));
        v.on_teker(|d| ile(|u| u.teker(d)));
        p.window().on_close_requested(|| {
            ile(|u| u.cik());
            slint::CloseRequestResponse::HideWindow
        });
    }
}

/// Altyazı renkleri; sıra arayüzdeki düğmelerle aynı
const RENKLER: [(&str, &str); 4] = [("beyaz", "#FFFFFF"), ("krem", "#FFF3E2"), ("sari", "#FFD94A"), ("mavi", "#9BE4FF")];

/// "Bölüm bitince" seçenekleri; sıra arayüzdekiyle aynı
const BOLUM_BITINCE: [&str; 3] = ["siradaki", "bastan", "dur"];

fn renk_kodu(ad: &str) -> &'static str {
    RENKLER.iter().find(|(a, _)| *a == ad).unwrap_or(&RENKLER[0]).1
}

fn okuma_hatasi(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::NotFound => "Silinmiş, taşınmış ya da bağlı olmayan bir diskte olabilir.",
        std::io::ErrorKind::PermissionDenied => "Bu dosyayı okumaya iznin yok.",
        _ => "Dosya okunamadı. Disk bağlı mı, bir denetle.",
    }
}

fn ekran_tutamaci(w: &slint::Window) -> cizim::Ekran {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    w.with_winit_window(|w| match w.display_handle().map(|h| h.as_raw()) {
        Ok(RawDisplayHandle::Wayland(d)) => cizim::Ekran::Wayland(d.display.as_ptr()),
        Ok(RawDisplayHandle::Xlib(d)) => d.display.map_or(cizim::Ekran::Yok, |d| cizim::Ekran::X11(d.as_ptr())),
        _ => cizim::Ekran::Yok,
    })
    .unwrap_or(cizim::Ekran::Yok)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn altyazi_renkleri() {
        assert_eq!(renk_kodu("sari"), "#FFD94A");
        assert_eq!(renk_kodu("bilinmeyen"), "#FFFFFF");
    }

    #[test]
    fn adresler() {
        assert_eq!(adres_coz("file:///a/B%C3%B6l%C3%BCm%201.mkv", None), "/a/Bölüm 1.mkv");
        assert_eq!(adres_coz("https://a.b/c.mp4", Some(Path::new("/x"))), "https://a.b/c.mp4");
        assert_eq!(adres_coz("c.mp4", Some(Path::new("/x"))), "/x/c.mp4");
        // aynı klasör nasıl yazılırsa yazılsın aynı yol
        for a in [".", "./", "/x", "/x/", "/x/."] {
            assert_eq!(adres_coz(a, Some(Path::new("/x"))), "/x");
        }
        assert_eq!(adres_coz("./c.mp4", Some(Path::new("/x"))), "/x/c.mp4");
        assert_eq!(adres_coz("/usr/bin/../lib", None), std::fs::canonicalize("/usr/lib").unwrap().to_string_lossy());
        assert_eq!(adres_coz("", None), "");
        assert_eq!(gorunen_ad("https://a.b/dizi/bolum.mp4?x=1"), "bolum.mp4");
        assert!(!adres_mi("/a/b://c") && adres_mi("rtsp://x"));
    }
}
