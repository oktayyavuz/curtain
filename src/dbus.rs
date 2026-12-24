// D-Bus işleri: tek pencere (org.freedesktop.Application), MPRIS, dosya seçici (portal), KWin betiği,
// X11'de uyku engeli. Çağrılar kendi iş parçacıklarında yapılır, arayüz hiçbirini beklemez.

use crate::uygulama::Komut;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub const KIMLIK: &str = "io.github.oktayyavuz.curtain";
const YOL: &str = "/io/github/oktayyavuz/curtain";
const MPRIS_YOL: &str = "/org/mpris/MediaPlayer2";

static BAGLANTI: OnceLock<Option<Connection>> = OnceLock::new();

fn baglanti() -> Option<&'static Connection> {
    BAGLANTI
        .get_or_init(|| {
            zbus::blocking::connection::Builder::session()
                .and_then(|b| b.method_timeout(Duration::from_secs(5)).build())
                .inspect_err(|e| log::info!("D-Bus oturumu yok: {e}"))
                .ok()
        })
        .as_ref()
}

fn gonder(k: Komut) {
    crate::uygulama::gonder(k);
}

// ── Tek pencere ──

struct Uygulama;

#[zbus::interface(name = "org.freedesktop.Application")]
impl Uygulama {
    fn activate(&self, veri: HashMap<String, OwnedValue>) {
        gonder(Komut::OneGetir(belirtec(&veri)));
    }

    fn open(&self, adresler: Vec<String>, veri: HashMap<String, OwnedValue>) {
        gonder(Komut::Ac(adresler));
        gonder(Komut::OneGetir(belirtec(&veri)));
    }

    fn activate_action(&self, _ad: String, _deger: Vec<OwnedValue>, _veri: HashMap<String, OwnedValue>) {}
}

/// KWin betiği küçük pencereye geçerken eski konumu buraya bildirir
struct PencereYeri;

#[zbus::interface(name = "io.github.oktayyavuz.curtain.Pencere")]
impl PencereYeri {
    fn eski_yer(&self, x: i32, y: i32, w: i32, h: i32) {
        *ESKI_YER.lock().unwrap() = Some((x, y, w, h));
    }
}

static ESKI_YER: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

fn belirtec(veri: &HashMap<String, OwnedValue>) -> Option<String> {
    ["activation-token", "desktop-startup-id"]
        .iter()
        .filter_map(|a| veri.get(*a))
        .find_map(|v| <&str>::try_from(v).ok().map(String::from))
        .filter(|b| !b.is_empty())
}

/// Açık bir Curtain varsa dosyaları ona verir. true: bu süreç kapanabilir
pub fn calisana_ilet(adresler: &[String]) -> bool {
    use zbus::fdo::{RequestNameFlags, RequestNameReply};
    let Some(b) = baglanti() else { return false };
    let _ = b.object_server().at(YOL, Uygulama);
    let _ = b.object_server().at(YOL, PencereYeri);
    match b.request_name_with_flags(KIMLIK, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => return false,
        Ok(_) | Err(zbus::Error::NameTaken) => {}
        Err(e) => {
            log::warn!("D-Bus adı alınamadı: {e}");
            return false;
        }
    }
    let mut veri: HashMap<&str, Value> = HashMap::new();
    let jeton = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"].iter().find_map(|a| std::env::var(a).ok());
    if let Some(j) = &jeton {
        veri.insert("activation-token", j.as_str().into());
    }
    let sonuc = if adresler.is_empty() {
        b.call_method(Some(KIMLIK), YOL, Some("org.freedesktop.Application"), "Activate", &(veri,))
    } else {
        b.call_method(Some(KIMLIK), YOL, Some("org.freedesktop.Application"), "Open", &(adresler, veri))
    };
    sonuc.inspect_err(|e| log::warn!("açık pencereye iletilemedi: {e}")).is_ok()
}

// ── MPRIS ──

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MedyaDurumu {
    pub acik: bool,
    pub oynuyor: bool,
    pub baslik: String,
    pub adres: String,
    pub gorsel: Option<String>,
    pub sure: f64,
    pub konum: f64,
    pub hiz: f64,
    pub ses: f64,
    pub onceki: bool,
    pub sonraki: bool,
    /// 0 kapalı, 1 dosya, 2 liste
    pub dongu: i32,
    pub tam_ekran: bool,
    /// Kaçıncı dosya (iz kimliği)
    pub sira: u64,
}

type Ortak = Arc<Mutex<MedyaDurumu>>;

struct MprisKok(Ortak);

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl MprisKok {
    fn raise(&self) {
        gonder(Komut::OneGetir(None));
    }
    fn quit(&self) {
        gonder(Komut::Cik);
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_set_fullscreen(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn fullscreen(&self) -> bool {
        self.0.lock().unwrap().tam_ekran
    }
    #[zbus(property)]
    fn set_fullscreen(&self, acik: bool) {
        gonder(Komut::TamEkran(Some(acik)));
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Curtain"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        KIMLIK
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<&str> {
        vec!["file", "http", "https"]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<&str> {
        vec!["video/mp4", "video/x-matroska", "video/webm", "video/x-msvideo", "video/quicktime", "video/mpeg"]
    }
}

struct MprisOynatici(Ortak);

impl MprisOynatici {
    fn d(&self) -> std::sync::MutexGuard<'_, MedyaDurumu> {
        self.0.lock().unwrap()
    }
}

fn us(sn: f64) -> i64 {
    (sn.max(0.0) * 1e6) as i64
}

fn iz_kimligi(sira: u64) -> ObjectPath<'static> {
    ObjectPath::try_from(format!("{YOL}/iz/{sira}")).expect("geçerli yol")
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl MprisOynatici {
    fn next(&self) {
        gonder(Komut::Sonraki);
    }
    fn previous(&self) {
        gonder(Komut::Onceki);
    }
    fn pause(&self) {
        gonder(Komut::Duraklat(Some(true)));
    }
    fn play_pause(&self) {
        gonder(Komut::Duraklat(None));
    }
    fn stop(&self) {
        gonder(Komut::Kapat);
    }
    fn play(&self) {
        gonder(Komut::Duraklat(Some(false)));
    }
    fn seek(&self, fark: i64) {
        gonder(Komut::Atla(fark as f64 / 1e6));
    }
    fn set_position(&self, iz: ObjectPath<'_>, konum: i64) {
        if iz == iz_kimligi(self.d().sira) {
            gonder(Komut::Sar(konum as f64 / 1e6));
        }
    }
    fn open_uri(&self, adres: String) {
        gonder(Komut::Ac(vec![adres]));
    }
    #[zbus(signal)]
    async fn seeked(e: &zbus::object_server::SignalEmitter<'_>, konum: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        let d = self.d();
        if !d.acik {
            "Stopped"
        } else if d.oynuyor {
            "Playing"
        } else {
            "Paused"
        }
    }
    #[zbus(property)]
    fn loop_status(&self) -> &str {
        ["None", "Track", "Playlist"][self.d().dongu.clamp(0, 2) as usize]
    }
    #[zbus(property)]
    fn set_loop_status(&self, d: String) {
        gonder(Komut::Dongu(Some(match d.as_str() {
            "Track" => 1,
            "Playlist" => 2,
            _ => 0,
        })));
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        self.d().hiz
    }
    #[zbus(property)]
    fn set_rate(&self, h: f64) {
        gonder(Komut::Hiz(h));
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        0.25
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        4.0
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.d().ses / 100.0
    }
    #[zbus(property)]
    fn set_volume(&self, s: f64) {
        gonder(Komut::Ses(s * 100.0));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        us(self.d().konum)
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&str, Value<'_>> {
        let d = self.d();
        let mut m: HashMap<&str, Value> = HashMap::new();
        if d.acik {
            m.insert("mpris:trackid", iz_kimligi(d.sira).into());
            m.insert("xesam:title", d.baslik.clone().into());
            m.insert("xesam:url", d.adres.clone().into());
            if d.sure > 0.0 {
                m.insert("mpris:length", us(d.sure).into());
            }
            if let Some(g) = &d.gorsel {
                m.insert("mpris:artUrl", g.clone().into());
            }
        }
        m
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.d().sonraki
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.d().onceki
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.d().acik
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.d().acik
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.d().sure > 0.0
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Medya denetimini yayınlar; güncellemeler `bildir` ile
pub struct Medya {
    durum: Ortak,
    kanal: std::sync::mpsc::Sender<Haber>,
}

enum Haber {
    Degisti(Box<MedyaDurumu>, Box<MedyaDurumu>),
    Sarildi(i64),
}

impl Medya {
    pub fn baslat() -> Self {
        let durum = Ortak::default();
        let (kanal, al) = std::sync::mpsc::channel();
        let d = durum.clone();
        let _ = std::thread::Builder::new().name("mpris".into()).spawn(move || {
            if let Err(e) = mpris_dongusu(&d, &al) {
                log::info!("medya denetimi yok: {e}");
            }
        });
        Self { durum, kanal }
    }

    pub fn bildir(&self, yeni: MedyaDurumu) {
        let mut d = self.durum.lock().unwrap();
        // konum sinyal göndermez, sorulunca okunur
        let ayni = MedyaDurumu { konum: yeni.konum, ..d.clone() } == yeni;
        let eski = std::mem::replace(&mut *d, yeni.clone());
        drop(d);
        if !ayni {
            let _ = self.kanal.send(Haber::Degisti(Box::new(eski), Box::new(yeni)));
        }
    }

    pub fn konum(&self, sn: f64) {
        self.durum.lock().unwrap().konum = sn;
    }

    pub fn sarildi(&self, sn: f64) {
        self.konum(sn);
        let _ = self.kanal.send(Haber::Sarildi(us(sn)));
    }
}

fn mpris_dongusu(d: &Ortak, al: &std::sync::mpsc::Receiver<Haber>) -> zbus::Result<()> {
    use zbus::fdo::RequestNameFlags;
    let Some(b) = baglanti() else { return Ok(()) };
    b.object_server().at(MPRIS_YOL, MprisKok(d.clone()))?;
    b.object_server().at(MPRIS_YOL, MprisOynatici(d.clone()))?;
    let bayrak = RequestNameFlags::DoNotQueue.into();
    if b.request_name_with_flags("org.mpris.MediaPlayer2.curtain", bayrak).is_err() {
        let ad = format!("org.mpris.MediaPlayer2.curtain.instance{}", std::process::id());
        b.request_name_with_flags(ad, bayrak)?;
    }
    let kok = b.object_server().interface::<_, MprisKok>(MPRIS_YOL)?;
    let oy = b.object_server().interface::<_, MprisOynatici>(MPRIS_YOL)?;
    while let Ok(h) = al.recv() {
        let e = oy.signal_emitter();
        let sonuc: zbus::Result<()> = zbus::block_on(async {
            match h {
                Haber::Sarildi(us) => MprisOynatici::seeked(e, us).await?,
                Haber::Degisti(eski, yeni) => {
                    let i = oy.get();
                    if (eski.acik, eski.oynuyor) != (yeni.acik, yeni.oynuyor) {
                        i.playback_status_changed(e).await?;
                    }
                    if (eski.acik, eski.sira, &eski.baslik, &eski.gorsel, eski.sure)
                        != (yeni.acik, yeni.sira, &yeni.baslik, &yeni.gorsel, yeni.sure)
                    {
                        i.metadata_changed(e).await?;
                        i.can_seek_changed(e).await?;
                        i.can_play_changed(e).await?;
                        i.can_pause_changed(e).await?;
                    }
                    if eski.hiz != yeni.hiz {
                        i.rate_changed(e).await?;
                    }
                    if eski.ses != yeni.ses {
                        i.volume_changed(e).await?;
                    }
                    if eski.dongu != yeni.dongu {
                        i.loop_status_changed(e).await?;
                    }
                    if (eski.onceki, eski.sonraki) != (yeni.onceki, yeni.sonraki) {
                        i.can_go_next_changed(e).await?;
                        i.can_go_previous_changed(e).await?;
                    }
                    if eski.tam_ekran != yeni.tam_ekran {
                        kok.get().fullscreen_changed(kok.signal_emitter()).await?;
                    }
                }
            }
            Ok(())
        });
        if let Err(e) = sonuc {
            log::debug!("MPRIS haberi gönderilemedi: {e}");
        }
    }
    Ok(())
}

// ── Dosya seçici ──

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Secim {
    Dosya,
    Klasor,
    Altyazi,
}

/// Dosya seçiciyi açar; sonuç Komut::Ac / Komut::AltyaziEkle olarak gelir
pub fn dosya_sec(ne: Secim) {
    let _ = std::thread::Builder::new().name("secici".into()).spawn(move || {
        let adresler = match portal(ne) {
            Ok(a) => a,
            Err(e) => {
                log::info!("dosya seçici portalı yok ({e}), kdialog/zenity deneniyor");
                match yedek_secici(ne) {
                    Some(a) => a,
                    None => {
                        gonder(Komut::Bilgi("Dosya seçici açılamadı. Dosyayı pencereye bırakabilirsin.".into()));
                        return;
                    }
                }
            }
        };
        if !adresler.is_empty() {
            gonder(if ne == Secim::Altyazi { Komut::AltyaziEkle(adresler) } else { Komut::Ac(adresler) });
        }
    });
}

const DESENLER: &str = "*.mkv *.mp4 *.m4v *.webm *.avi *.mov *.ts *.m2ts *.mts *.mpg *.mpeg *.wmv *.flv *.ogv *.3gp *.vob";
const ALTYAZI_DESENLERI: &str = "*.srt *.ass *.ssa *.vtt *.sub *.idx *.sup *.smi";

fn portal(ne: Secim) -> zbus::Result<Vec<String>> {
    // kendi bağlantısı: kullanıcı seçene kadar beklenir, zaman aşımı olmamalı
    let b = Connection::session()?;
    let ben = b.unique_name().map(|a| a.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let jeton = format!("curtain{}", std::process::id());
    // Yanıt çağrıdan önce gelebilir: önce dinlenir
    let istek = zbus::blocking::Proxy::new(
        &b,
        "org.freedesktop.portal.Desktop",
        format!("/org/freedesktop/portal/desktop/request/{ben}/{jeton}"),
        "org.freedesktop.portal.Request",
    )?;
    let mut yanitlar = istek.receive_signal("Response")?;
    let mut s: HashMap<&str, Value> = HashMap::new();
    s.insert("handle_token", jeton.as_str().into());
    let (baslik, desen, ad) = match ne {
        Secim::Dosya => ("Video aç", DESENLER, "Videolar"),
        Secim::Klasor => ("Klasör aç", "", ""),
        Secim::Altyazi => ("Altyazı ekle", ALTYAZI_DESENLERI, "Altyazılar"),
    };
    if ne == Secim::Klasor {
        s.insert("directory", true.into());
    } else {
        s.insert("multiple", true.into());
        let suzgec = |ad: &str, desen: &str| -> (String, Vec<(u32, String)>) {
            let v: Vec<(u32, String)> = desen.split(' ').map(|d| (0, d.to_string())).collect();
            (ad.to_string(), v)
        };
        let v = vec![suzgec(ad, desen), suzgec("Bütün dosyalar", "*")];
        s.insert("filters", Value::from(v));
    }
    b.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &("", baslik, s),
    )?;
    let Some(m) = yanitlar.next() else { return Ok(Vec::new()) };
    let (kod, mut sonuc): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
    if kod != 0 {
        return Ok(Vec::new());
    }
    Ok(sonuc.remove("uris").and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default())
}

/// None: hiçbiri yok
fn yedek_secici(ne: Secim) -> Option<Vec<String>> {
    let ev = dirs::home_dir().unwrap_or_default().to_string_lossy().into_owned();
    let desen = if ne == Secim::Altyazi { ALTYAZI_DESENLERI } else { DESENLER };
    let mut k = std::process::Command::new("kdialog");
    match ne {
        Secim::Klasor => k.args(["--title", "Klasör aç", "--getexistingdirectory", &ev]),
        _ => k.args(["--title", "Dosya aç", "--multiple", "--separate-output", "--getopenfilename", &ev, desen]),
    };
    let cikti = k.output().or_else(|_| {
        let mut z = std::process::Command::new("zenity");
        z.arg("--file-selection");
        match ne {
            Secim::Klasor => z.arg("--directory"),
            _ => z.args(["--multiple", "--separator=\n"]),
        };
        z.output()
    });
    let c = cikti.ok()?;
    Some(String::from_utf8_lossy(&c.stdout).lines().filter(|s| !s.is_empty()).map(String::from).collect())
}

// ── Uyku engeli (Wayland'de wayland.rs yapar) ──

pub fn uykuyu_engelle(acik: bool) {
    static CEREZ: Mutex<Option<u32>> = Mutex::new(None);
    const AD: &str = "org.freedesktop.ScreenSaver";
    std::thread::spawn(move || {
        let Some(b) = baglanti() else { return };
        let mut c = CEREZ.lock().unwrap();
        if acik && c.is_none() {
            let y = b.call_method(Some(AD), "/org/freedesktop/ScreenSaver", Some(AD), "Inhibit", &("Curtain", "Video oynatılıyor"));
            match y.and_then(|m| m.body().deserialize::<u32>()) {
                Ok(n) => *c = Some(n),
                Err(e) => log::debug!("uyku engellenemedi: {e}"),
            }
        } else if !acik && let Some(n) = c.take() {
            let _ = b.call_method(Some(AD), "/org/freedesktop/ScreenSaver", Some(AD), "UnInhibit", &(n,));
        }
    });
}

// ── KWin: küçük pencereyi üstte tutma ──

/// Wayland'de bir pencere kendini üstte tutamaz; KDE'de bunu KWin betiği yapar
pub fn kwin_var() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"))
        && baglanti().is_some_and(|b| {
            b.call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &("org.kde.KWin",),
            )
            .and_then(|m| m.body().deserialize::<bool>())
            .unwrap_or(false)
        })
}

/// Bu sürecin penceresini sağ alta alıp üstte tutar ya da eski yerine koyar
pub fn kucuk_pencere(acik: bool, w: i32, h: i32) {
    let Some(b) = baglanti() else { return };
    let ben = b.unique_name().map(|a| a.to_string()).unwrap_or_default();
    let is = if acik {
        format!(
            r#"const g = w.frameGeometry;
            callDBus("{ben}", "{YOL}", "{KIMLIK}.Pencere", "EskiYer", Math.round(g.x), Math.round(g.y), Math.round(g.width), Math.round(g.height));
            const a = workspace.clientArea(KWin.PlacementArea, w);
            if (w.fullScreen) w.fullScreen = false;
            w.setMaximize(false, false);
            w.noBorder = true; w.keepAbove = true; w.onAllDesktops = true;
            w.frameGeometry = {{ x: a.x + a.width - {w} - 24, y: a.y + a.height - {h} - 24, width: {w}, height: {h} }};"#
        )
    } else {
        let yer = ESKI_YER.lock().unwrap().take();
        let yer = yer.map_or(String::new(), |(x, y, w, h)| {
            format!("w.frameGeometry = {{ x: {x}, y: {y}, width: {w}, height: {h} }};")
        });
        format!("w.keepAbove = false; w.onAllDesktops = false; w.noBorder = false; {yer}")
    };
    kwin_betigi(is);
}

/// Belirteçsiz öne getirme (KWin odak çalmayı engellediğinde)
pub fn kwin_one_getir() {
    kwin_betigi("w.minimized = false; workspace.activeWindow = w;".into());
}

fn kwin_betigi(is: String) {
    static SIRA: Mutex<()> = Mutex::new(());
    std::thread::spawn(move || {
        let _sira = SIRA.lock();
        let Some(b) = baglanti() else { return };
        let pid = std::process::id();
        let dizin = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir);
        let yol = dizin.join(format!("curtain-kwin-{pid}.js"));
        let betik = format!("for (const w of workspace.windowList()) {{ if (w.pid === {pid} && w.normalWindow) {{ {is} break; }} }}");
        if std::fs::write(&yol, betik).is_err() {
            return;
        }
        let ad = format!("curtain-{pid}");
        let cagir = |yontem: &str, v: &[&str]| {
            let (k, y, a) = (Some("org.kde.KWin"), "/Scripting", Some("org.kde.kwin.Scripting"));
            match v {
                [] => b.call_method(k, y, a, yontem, &()),
                [x] => b.call_method(k, y, a, yontem, &(*x,)),
                [x, z, ..] => b.call_method(k, y, a, yontem, &(*x, *z)),
            }
        };
        let _ = cagir("unloadScript", &[&ad]);
        match cagir("loadScript", &[&yol.to_string_lossy(), &ad]).and_then(|_| cagir("start", &[])) {
            Ok(_) => std::thread::sleep(Duration::from_millis(250)),
            Err(e) => log::debug!("KWin betiği çalışmadı: {e}"),
        }
        let _ = cagir("unloadScript", &[&ad]);
        let _ = std::fs::remove_file(&yol);
    });
}
