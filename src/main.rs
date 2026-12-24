// Curtain: Slint arayüzü, libmpv oynatıcı.
//
//   curtain [dosya | klasör | adres]…   açar; başka Curtain açıksa ona iletir
//   curtain --yeni …                    ayrı pencerede açar
//   curtain --tam-ekran …
// Ortam: CURTAIN_GUNLUK (error…trace), CURTAIN_CIZIM=opengl|yazilim, CURTAIN_MPV_GUNLUK=<dosya>,
//        CURTAIN_SES=<mpv ses çıkışı> (deneme: null, pcm), CURTAIN_OLCUM=1 (saniyede çizilen kare sayısını yazar)

slint::include_modules!();

mod altyazi;
mod ayarlar;
mod bitince;
mod cizim;
mod dbus;
mod dizi;
mod gecmis;
mod izler;
mod kesit;
mod klasor;
mod motor;
mod onizleme;
mod renk;
mod siralama;
mod sure;
mod suzgec;
mod uygulama;
mod wayland;
mod yazilim;

use slint::winit_030::WinitWindowAccessor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static YAZILIM: AtomicBool = AtomicBool::new(false);

/// OpenGL yerine işlemciyle mi çiziliyor
pub fn yazilim_cizimi() -> bool {
    YAZILIM.load(Ordering::Relaxed)
}

/// Kapatılan videodan kalan bellek sayfaları sisteme dönsün
pub fn bellegi_geri_ver() {
    // SAFETY: yalnız ayırıcının boş sayfalarını bırakır
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

const YARDIM: &str = "Curtain, video oynatıcı

Kullanım: curtain [seçenek] [dosya | klasör | adres]…

  --yeni        açık pencere varsa bile yeni pencere
  --tam-ekran   tam ekran başlar
  --surum       sürümü yazar
  --yardim      bunu yazar";

fn main() {
    env_logger::Builder::new()
        .parse_filters(&std::env::var("CURTAIN_GUNLUK").map_or("warn,zbus=error".into(), |d| format!("warn,curtain={d}")))
        .init();
    // SAFETY: başka iş parçacığı başlamadan ayırıcı ayarı: az havuz, büyük parçalar bırakılınca hemen döner
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
    }

    let dizin = std::env::current_dir().ok();
    let (mut yeni, mut tam, mut secenek) = (false, false, true);
    let mut adresler = Vec::new();
    for a in std::env::args_os().skip(1) {
        let a = a.to_string_lossy().into_owned();
        match a.as_str() {
            "--" if secenek => secenek = false,
            "--yeni" if secenek => yeni = true,
            "--tam-ekran" if secenek => tam = true,
            "--surum" | "--version" if secenek => return println!("curtain {}", env!("CARGO_PKG_VERSION")),
            "--yardim" | "--help" | "-h" if secenek => return println!("{YARDIM}"),
            _ => adresler.push(uygulama::adres_coz(&a, dizin.as_deref())),
        }
    }

    let ayar = ayarlar::Ayarlar::oku(&ayarlar::ayar_yolu());
    if ayar.tek_pencere && !yeni && dbus::calisana_ilet(&adresler) {
        return;
    }

    let cizim_secimi = std::env::var("CURTAIN_CIZIM").unwrap_or(ayar.cizim);
    let secici = slint::BackendSelector::new().backend_name("winit".into());
    let sonuc = if cizim_secimi == "yazilim" {
        YAZILIM.store(true, Ordering::Relaxed);
        secici.renderer_name("software".into()).select()
    } else {
        secici.renderer_name("femtovg".into()).require_opengl().select()
    };
    if let Err(e) = sonuc {
        log::error!("çizim yolu seçilemedi: {e}");
    }
    let _ = slint::set_xdg_app_id(dbus::KIMLIK);

    let pencere = match Pencere::new() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Curtain penceresi açılamadı: {e}");
            std::process::exit(1);
        }
    };
    let u = uygulama::Uygulama::kur(&pencere);
    let z = u.clone();
    let cizildi = std::rc::Rc::new(std::cell::Cell::new(false));
    let c = cizildi.clone();
    let bildirici = pencere.window().set_rendering_notifier(move |durum, api| match (durum, api) {
        (slint::RenderingState::BeforeRendering, slint::GraphicsAPI::NativeOpenGL { get_proc_address }) => {
            c.set(true);
            wayland::varsayilan_kuyrugu_bosalt();
            z.ciz(get_proc_address);
        }
        (slint::RenderingState::RenderingTeardown, _) => cizim::birak(),
        _ => {}
    });
    if let Err(e) = bildirici
        && !yazilim_cizimi()
    {
        log::warn!("çizim bildirimi yok: {e}");
    }
    if adresler.is_empty() {
        u.sonlari_goster();
    } else {
        u.ac(adresler);
    }
    if tam {
        u.komut(uygulama::Komut::TamEkran(Some(true)));
    }
    if std::env::var_os("CURTAIN_OLCUM").is_some() {
        olcum();
    }
    let mut sure = Duration::from_secs(1);
    loop {
        // Slint pencereyi kuramadığını döngüden çıkmadan söylemiyor: pencere gecikirse döngü bir kez durdurulup sorulur
        let bekci = slint::Timer::default();
        let gecikti = std::rc::Rc::new(std::cell::Cell::new(false));
        let (g, p) = (gecikti.clone(), pencere.as_weak());
        bekci.start(slint::TimerMode::SingleShot, sure, move || {
            if p.upgrade().is_some_and(|p| !p.window().has_winit_window()) {
                g.set(true);
                let _ = slint::quit_event_loop();
            }
        });
        match pencere.run() {
            // hata yok, yalnız yavaş: beklemeye devam
            Ok(()) if gecikti.get() => sure *= 3,
            Ok(()) => break,
            Err(e) => {
                log::error!("pencere çalışmadı: {e}");
                // OpenGL penceresi hiç kurulamadıysa bir kez de işlemci çizimiyle denenir
                if !cizildi.get() {
                    yazilimla_yeniden(std::env::args().skip(1).collect());
                }
                eprintln!("Curtain çalıştırılamadı: {e}");
                std::process::exit(1);
            }
        }
    }
    u.son();
}

/// Ekran kartıyla çizilemeyince aynı süreç işlemci çizimiyle baştan başlar. Olmazsa döner.
pub fn yazilimla_yeniden(argumanlar: Vec<String>) {
    use std::os::unix::process::CommandExt;
    if yazilim_cizimi() || std::env::var_os("CURTAIN_CIZIM").is_some() {
        return;
    }
    log::warn!("OpenGL ile çizilemiyor, işlemciyle çizilecek");
    if let Ok(exe) = std::env::current_exe() {
        let hata = std::process::Command::new(exe).args(argumanlar).env("CURTAIN_CIZIM", "yazilim").exec();
        log::error!("yeniden başlatılamadı: {hata}");
    }
}

fn olcum() {
    static ZAMAN: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    ZAMAN.get_or_init(|| {
        std::thread::spawn(|| {
            let (mut a, mut b) = (0, 0);
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let (x, y) = (cizim::KARE.load(Ordering::Relaxed), cizim::MPV_KARE.load(Ordering::Relaxed));
                eprintln!("ölçüm: arayüz {} kare/sn, video {} kare/sn", x - a, y - b);
                (a, b) = (x, y);
            }
        });
    });
}
