// Süre çubuğundaki küçük kareler, "Son izlenenler" görselleri ve öndeki videonun büyük karesi.
//
// İkinci, sessiz bir mpv örneği kendi iş parçacığında ana karelere sarılıp belleğe çizer; oynatmaya ve
// arayüze hiç dokunmaz. Sıradaki isteklerden yalnız sonuncusu yapılır. Bir süre istek gelmezse kapanır.

use crate::renk::parlaklik;
use crate::yazilim::Cizici;
use libmpv2::Mpv;
use libmpv2::events::Event;
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const GENISLIK: u32 = 240;
const KAPAK_GENISLIK: u32 = 480;
const EN_COK_KAPAK: usize = 2000;
/// Ana ekranda kenardan kenara duran kare
const SAHNE_GENISLIK: u32 = 1920;
const EN_COK_SAHNE: usize = 12;
const BOS_KALMA: Duration = Duration::from_secs(20);

pub type Kare = SharedPixelBuffer<Rgb8Pixel>;

pub enum Istek {
    /// Fare çubuğun üstünde: `t` saniyesindeki kare
    Kare { yol: String, t: f64, kova: i64 },
    /// Son izlenenler için görsel; dosyaya yazılır
    Kapak { yol: String, t: f64, hedef: PathBuf },
    /// Öndeki videonun büyük karesi, kalınan yerden. Aynı yerin karesi diskte varsa o okunur
    Sahne { yol: String, konum: Option<f64>, hedef: Option<PathBuf> },
    /// Klasör görünümündeki bölüm. Görseli varsa okunur, yoksa çekilir; `hedef` yoksa diske yazılmaz
    Bolum { yol: String, konum: Option<f64>, hedef: Option<PathBuf> },
    /// Klasör görünümü kapandı: çekilmemiş bölümlerden vazgeç
    BolumleriBirak,
    /// Bekleyen işler bitince haber ver (kapanış)
    Bitir(Sender<()>),
}

pub enum Sonuc {
    Kare { yol: String, kova: i64, kare: Kare },
    Bolum { yol: String, kare: Option<Kare>, sure: f64 },
    /// Küçük görsel diske yazıldı
    Kapak,
    Sahne { yol: String, kare: Option<Kare> },
}

#[derive(Clone)]
pub struct Onizleme(Sender<Istek>);

impl Onizleme {
    /// `sonuc` kendi iş parçacığından çağrılır
    pub fn baslat(sonuc: impl Fn(Sonuc) + Send + 'static) -> Self {
        let (gonder, al) = channel();
        let _ = std::thread::Builder::new().name("onizleme".into()).spawn(move || dongu(&al, sonuc));
        Self(gonder)
    }

    pub fn iste(&self, i: Istek) {
        let _ = self.0.send(i);
    }

    pub fn bitir(&self, en_fazla: Duration) {
        let (g, a) = channel();
        self.iste(Istek::Bitir(g));
        let _ = a.recv_timeout(en_fazla);
    }
}

struct Is {
    cizici: Cizici,
    mpv: Arc<Mpv>,
    yol: String,
}

impl Drop for Is {
    fn drop(&mut self) {
        let _ = self.mpv.command("quit", &[]);
    }
}

fn dongu(al: &Receiver<Istek>, sonuc: impl Fn(Sonuc)) {
    let mut is: Option<Is> = None;
    let mut kapaklar: Vec<Istek> = Vec::new();
    let mut sahnede: Option<(String, Option<f64>, Option<PathBuf>)> = None;
    let mut bolumler: VecDeque<(String, Option<f64>, Option<PathBuf>)> = VecDeque::new();
    let mut budandi = false;
    loop {
        let mut son: Option<Istek> = None;
        let mut bitir = None;
        let mut ilk = if kapaklar.is_empty() && bolumler.is_empty() && sahnede.is_none() {
            match al.recv_timeout(if is.is_some() { BOS_KALMA } else { Duration::from_secs(86400) }) {
                Ok(i) => Some(i),
                Err(RecvTimeoutError::Timeout) => {
                    is = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            al.try_recv().ok()
        };
        // son istenen satır önce, satırın içi kendi sırasında
        let mut yeni = Vec::new();
        while let Some(i) = ilk.take().or_else(|| al.try_recv().ok()) {
            match i {
                Istek::Kare { .. } => son = Some(i),
                Istek::Kapak { ref hedef, .. } => {
                    // aynı videonun eski isteği yenisiyle değişir
                    kapaklar.retain(|k| !matches!(k, Istek::Kapak { hedef: h, .. } if h == hedef));
                    kapaklar.push(i);
                }
                Istek::Sahne { yol, konum, hedef } => sahnede = Some((yol, konum, hedef)),
                Istek::Bolum { yol, konum, hedef } => yeni.push((yol, konum, hedef)),
                Istek::BolumleriBirak => {
                    yeni.clear();
                    bolumler.clear();
                }
                Istek::Bitir(g) => bitir = Some(g),
            }
        }
        for b in yeni.into_iter().rev() {
            bolumler.push_front(b);
        }
        if let Some(Istek::Kare { yol, t, kova }) = son {
            if let Some(kare) = cek(&mut is, &yol, An::Saniye(t), GENISLIK) {
                sonuc(Sonuc::Kare { yol, kova, kare });
            }
        } else if let Some(Istek::Kapak { yol, t, hedef }) = kapaklar.pop() {
            kapak(&mut is, &yol, t, &hedef);
            sonuc(Sonuc::Kapak);
        } else if bitir.is_none()
            && let Some((yol, konum, hedef)) = sahnede.take()
        {
            let kare = sahne(&mut is, &yol, konum, hedef.as_deref());
            sonuc(Sonuc::Sahne { yol, kare });
        } else if bitir.is_none()
            && let Some((yol, konum, hedef)) = bolumler.pop_front()
        {
            if !std::mem::replace(&mut budandi, true)
                && let Some(k) = hedef.as_deref().and_then(Path::parent)
            {
                buda(k, EN_COK_KAPAK);
            }
            let (kare, sure) = bolum(&mut is, &yol, konum, hedef.as_deref());
            sonuc(Sonuc::Bolum { yol, kare, sure });
        }
        if let Some(g) = bitir {
            for k in kapaklar.drain(..) {
                if let Istek::Kapak { yol, t, hedef } = k {
                    kapak(&mut is, &yol, t, &hedef);
                }
            }
            if let Some((yol, konum, hedef)) = sahnede.take() {
                sahne(&mut is, &yol, konum, hedef.as_deref());
            }
            let _ = g.send(());
        }
    }
}

/// Ayrıntılı kare: süzgeçler açık, tam o andan. Karartmaya denk geldiyse yakınından
fn sahne(is: &mut Option<Is>, yol: &str, konum: Option<f64>, hedef: Option<&Path>) -> Option<Kare> {
    let an = konum.unwrap_or(-1.0);
    if let Some(h) = hedef
        && sure_oku(h).is_some_and(|s| (s - an).abs() < 1.0)
        && let Some(k) = kapak_oku(h)
    {
        return Some(k);
    }
    let kip = |is: &mut Option<Is>, d: [&str; 5]| {
        if let Some(i) = is {
            for (a, d) in ["vd-lavc-skiploopfilter", "vd-lavc-fast", "sws-fast", "sws-scaler", "hr-seek"].into_iter().zip(d) {
                let _ = i.mpv.set_property(a, d);
            }
            // çözücü ayarları dosya yeniden açılınca geçerli olur
            i.yol.clear();
        }
    };
    if is.is_none() {
        *is = kur().inspect_err(|e| log::warn!("önizleme kurulamadı: {e}")).ok();
    }
    kip(is, ["default", "no", "no", "bicubic", "yes"]);
    let anlar = match konum {
        Some(t) => [An::Saniye(t), An::Saniye((t - 6.0).max(0.0)), An::Saniye((t - 25.0).max(0.0))],
        None => [An::Yuzde(20.0), An::Yuzde(35.0), An::Yuzde(55.0)],
    };
    let mut en_iyi: Option<(f64, Kare)> = None;
    for a in anlar {
        let Some(k) = cek(is, yol, a, SAHNE_GENISLIK) else { break };
        let p = parlaklik(&k);
        if en_iyi.as_ref().is_none_or(|(e, _)| p > *e) {
            en_iyi = Some((p, k));
        }
        if p >= 14.0 {
            break;
        }
    }
    kip(is, ["all", "yes", "yes", "fast-bilinear", "no"]);
    let (_, k) = en_iyi?;
    if let Some(h) = hedef {
        match jpeg_yaz(h, &k) {
            Ok(()) => sure_yaz(h, an),
            Err(e) => log::debug!("kare yazılamadı: {e}"),
        }
        if let Some(d) = h.parent() {
            buda(d, EN_COK_SAHNE);
        }
    }
    Some(k)
}

fn kapak(is: &mut Option<Is>, yol: &str, t: f64, hedef: &Path) {
    let Some(k) = cek(is, yol, An::Saniye(t), KAPAK_GENISLIK) else { return };
    if let Err(e) = jpeg_yaz(hedef, &k) {
        log::debug!("küçük görsel yazılamadı: {e}");
    }
    if let Some(i) = is {
        sure_yaz(hedef, i.sure());
    }
}

fn bolum(is: &mut Option<Is>, yol: &str, konum: Option<f64>, hedef: Option<&Path>) -> (Option<Kare>, f64) {
    if let Some(h) = hedef
        && let (Some(k), Some(s)) = (kapak_oku(h), sure_oku(h))
    {
        return (Some(k), s);
    }
    let Some(k) = cek(is, yol, konum.map_or(An::Yuzde(12.0), An::Saniye), KAPAK_GENISLIK) else {
        // yalnız ses olan dosyanın görseli yok ama süresi var
        return (None, is.as_ref().map_or(0.0, Is::sure));
    };
    let sure = is.as_ref().map_or(0.0, Is::sure);
    if let Some(h) = hedef {
        if let Err(e) = jpeg_yaz(h, &k) {
            log::debug!("küçük görsel yazılamadı: {e}");
        }
        sure_yaz(h, sure);
    }
    (Some(k), sure)
}

/// Görselin yanında videonun süresi de durur: klasör yeniden açılınca video okunmasın
fn sure_oku(kapak: &Path) -> Option<f64> {
    std::fs::read_to_string(kapak.with_extension("sure")).ok()?.trim().parse().ok()
}

fn sure_yaz(kapak: &Path, sure: f64) {
    let _ = std::fs::write(kapak.with_extension("sure"), format!("{sure:.1}"));
}

/// Klasör en çok bu kadar görsel tutar; en eskiler silinir
fn buda(klasor: &Path, en_cok: usize) {
    let Ok(d) = std::fs::read_dir(klasor) else { return };
    let mut v: Vec<_> = d
        .flatten()
        .filter(|g| g.path().extension().is_some_and(|u| u == "jpg"))
        .filter_map(|g| Some((g.metadata().ok()?.modified().ok()?, g.path())))
        .collect();
    if v.len() <= en_cok {
        return;
    }
    v.sort();
    let fazla = v.len() - en_cok;
    for (_, y) in v.into_iter().take(fazla) {
        let _ = std::fs::remove_file(y.with_extension("sure"));
        let _ = std::fs::remove_file(y);
    }
}

fn kur() -> Result<Is, String> {
    let mpv = Mpv::with_initializer(|i| {
        for (a, d) in [
            ("vo", "libmpv"),
            ("hwdec", "no"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("keep-open", "yes"),
            ("aid", "no"),
            ("sid", "no"),
            ("sub-auto", "no"),
            ("audio-file-auto", "no"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("terminal", "no"),
            ("ytdl", "no"),
            ("load-scripts", "no"),
            ("cache", "no"),
            ("demuxer-readahead-secs", "0"),
            ("demuxer-max-bytes", "8MiB"),
            ("demuxer-max-back-bytes", "0"),
            ("hr-seek", "no"),
            ("vd-lavc-threads", "2"),
            ("vd-lavc-skiploopfilter", "all"),
            ("vd-lavc-fast", "yes"),
            ("sws-fast", "yes"),
            ("sws-scaler", "fast-bilinear"),
        ] {
            let _ = i.set_property(a, d);
        }
        Ok(())
    })
    .map_err(|e| format!("{e:?}"))?;
    let mpv = Arc::new(mpv);
    let cizici = Cizici::kur(&mpv, || {})?;
    Ok(Is { cizici, mpv, yol: String::new() })
}

#[derive(Clone, Copy)]
enum An {
    Saniye(f64),
    Yuzde(f64),
}

fn cek(is: &mut Option<Is>, yol: &str, t: An, genislik: u32) -> Option<Kare> {
    if is.is_none() {
        *is = kur().inspect_err(|e| log::warn!("önizleme kurulamadı: {e}")).ok();
    }
    let i = is.as_mut()?;
    let sonuc = i.kare(yol, t, genislik);
    if sonuc.is_none() {
        i.yol.clear();
    }
    sonuc
}

impl Is {
    fn sure(&self) -> f64 {
        self.mpv.get_property("duration").unwrap_or(0.0)
    }

    fn kare(&mut self, yol: &str, t: An, genislik: u32) -> Option<Kare> {
        let (an, kip) = match t {
            An::Saniye(s) => (format!("{s:.2}"), "absolute+keyframes"),
            An::Yuzde(y) => (format!("{y:.1}%"), "absolute-percent+keyframes"),
        };
        let m = &self.mpv;
        while m.wait_event(0.0).is_some() {}
        if self.yol != yol {
            let _ = m.set_property("start", an.as_str());
            m.command("loadfile", &[yol, "replace"]).ok()?;
            self.yol = yol.to_string();
        } else {
            m.command("seek", &[an.trim_end_matches('%'), kip]).ok()?;
        }
        let son = Instant::now() + Duration::from_secs(5);
        // mpv sarmayı bitirmek için karenin alınmasını bekler: güncellemeler de burada karşılanır
        let mut hazir = false;
        let mut kare = false;
        while Instant::now() < son && !(hazir && kare) {
            match m.wait_event(0.01) {
                Some(Ok(Event::PlaybackRestart)) => hazir = true,
                Some(Err(_)) => return None,
                _ => {}
            }
            if self.cizici.yeni_kare() {
                kare = true;
                if !hazir {
                    self.cizici.ciz(16, 16);
                }
            }
        }
        if !hazir {
            return None;
        }
        let (w, h) = (m.get_property::<i64>("dwidth").ok()?, m.get_property::<i64>("dheight").ok()?);
        if w <= 0 || h <= 0 {
            return None;
        }
        // dik videoda uzun kenar yükseklik: kare ezilmesin. Küçük video büyütülmez
        let uzun = (genislik as i64).min(w.max(h).max(KAPAK_GENISLIK as i64));
        let (gw, gh) = if w >= h { (uzun, uzun * h / w) } else { (uzun * w / h, uzun) };
        self.cizici.ciz(gw.max(16) as u32, gh.max(16) as u32)
    }
}

fn jpeg_yaz(hedef: &std::path::Path, k: &Kare) -> Result<(), String> {
    let mut v = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 82)
        .encode(k.as_bytes(), k.width(), k.height(), image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    crate::ayarlar::guvenli_yaz(hedef, &v).map_err(|e| e.to_string())
}

/// Videonun küçük görselinin yeri
pub fn kapak_yolu(video: &str) -> PathBuf {
    gorsel_yolu("kucuk", video)
}

/// Videonun büyük karesinin yeri
pub fn sahne_yolu(video: &str) -> PathBuf {
    gorsel_yolu("buyuk", video)
}

/// FNV-1a: adlar düz okunmasın ve yol uzunluğu sorun olmasın
fn gorsel_yolu(klasor: &str, video: &str) -> PathBuf {
    let h = video.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    crate::ayarlar::onbellek_dizini().join(klasor).join(format!("{h:016x}.jpg"))
}

pub fn kapak_oku(yol: &std::path::Path) -> Option<Kare> {
    let g = image::load_from_memory_with_format(&std::fs::read(yol).ok()?, image::ImageFormat::Jpeg).ok()?.into_rgb8();
    Some(Kare::clone_from_slice(g.as_raw(), g.width(), g.height()))
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn eski_gorseller_silinir() {
        let d = std::env::temp_dir().join(format!("curtain-kucuk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..5 {
            let y = d.join(format!("{i}.jpg"));
            std::fs::write(&y, "x").unwrap();
            sure_yaz(&y, 10.0 + i as f64);
            let z = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i);
            std::fs::File::options().write(true).open(&y).unwrap().set_modified(z).unwrap();
        }
        std::fs::write(d.join("baska.txt"), "x").unwrap();
        buda(&d, 2);
        assert!(!d.join("2.jpg").exists() && !d.join("2.sure").exists());
        assert_eq!(sure_oku(&d.join("3.jpg")), Some(13.0));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 5);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
