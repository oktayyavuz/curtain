// A-B arasını ffmpeg ile yeni bir dosyaya kaydetme. Asıl dosya yalnız okunur; var olan hiçbir dosyanın üstüne yazılmaz.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

pub struct Istek {
    pub giris: PathBuf,
    pub bas: f64,
    pub son: f64,
    /// ffmpeg akış numaraları
    pub goruntu: Option<i64>,
    pub ses: Option<i64>,
    /// Yeniden kodlamadan: hızlı ve kayıpsız, ama başı en yakın ana kareye kayar
    pub hizli: bool,
}

impl Istek {
    pub fn uzanti(&self) -> &'static str {
        if self.hizli { "mkv" } else { "mp4" }
    }

    fn argumanlar(&self, hedef: &Path) -> Vec<OsString> {
        let mut v: Vec<OsString> = Vec::new();
        let mut e = |a: &[&str]| v.extend(a.iter().map(OsString::from));
        e(&["-nostdin", "-v", "error", "-progress", "pipe:1", "-ss", &format!("{:.3}", self.bas), "-i"]);
        // "file:" öneki: adı tireyle ya da "concat:" gibi başlayan dosya seçenek sanılmasın
        let dosya = |y: &Path| {
            let mut o = OsString::from("file:");
            o.push(y);
            o
        };
        v.push(dosya(&self.giris));
        let mut e = |a: &[&str]| v.extend(a.iter().map(OsString::from));
        e(&["-t", &format!("{:.3}", self.son - self.bas)]);
        e(&["-map", &self.goruntu.map_or("0:v:0".into(), |i| format!("0:{i}"))]);
        if let Some(i) = self.ses {
            e(&["-map", &format!("0:{i}")]);
        }
        e(&["-map_chapters", "-1", "-dn"]);
        if self.hizli {
            e(&["-c", "copy", "-avoid_negative_ts", "make_zero", "-f", "matroska"]);
        } else {
            e(&["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p"]);
            // H.264 tek sayılı kenarı kabul etmez
            e(&["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-f", "mp4"]);
        }
        // -y yalnız az önce kendimizin açtığı boş dosya için
        e(&["-y"]);
        v.push(dosya(hedef));
        v
    }
}

pub fn ffmpeg_var() -> bool {
    static VAR: OnceLock<bool> = OnceLock::new();
    *VAR.get_or_init(|| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("ffmpeg").is_file())))
}

/// Boş bir hedef dosya açar. Ad doluysa sonuna numara ekler; açma "yeni değilse başarısız ol" ile yapılır.
fn hedef_ac(klasor: &Path, ad: &str, uzanti: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(klasor)?;
    for n in 1..1000 {
        let y = klasor.join(if n == 1 { format!("{ad}.{uzanti}") } else { format!("{ad} ({n}).{uzanti}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&y) {
            Ok(_) => return Ok(y),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Süren kesim. Durdurulunca ya da bırakılınca ffmpeg kapanır, yarım dosya silinir.
pub struct Kesim {
    surec: Arc<Mutex<Option<Child>>>,
    durduruldu: Arc<AtomicBool>,
    is: Option<JoinHandle<()>>,
}

impl Kesim {
    pub fn durdur(&self) {
        self.durduruldu.store(true, Ordering::Release);
        if let Some(c) = self.surec.lock().ok().and_then(|mut s| s.take()).as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Kesim {
    fn drop(&mut self) {
        self.durdur();
        if let Some(i) = self.is.take() {
            let _ = i.join();
        }
    }
}

#[derive(Debug, Clone)]
pub enum Sonuc {
    Tamam(PathBuf),
    Durduruldu,
    Hata(String),
}

/// `ilerleme`: 0..1. İkisi de kesim iş parçacığından çağrılır.
pub fn baslat(i: Istek, klasor: PathBuf, ad: String, ilerleme: impl Fn(f64) + Send + 'static, bitti: impl FnOnce(Sonuc) + Send + 'static) -> Kesim {
    let surec = Arc::new(Mutex::new(None));
    let durduruldu = Arc::new(AtomicBool::new(false));
    let (s, d) = (surec.clone(), durduruldu.clone());
    let is = std::thread::spawn(move || bitti(kes(&i, &klasor, &ad, ilerleme, &s, &d)));
    Kesim { surec, durduruldu, is: Some(is) }
}

fn kes(i: &Istek, klasor: &Path, ad: &str, ilerleme: impl Fn(f64), surec: &Mutex<Option<Child>>, durduruldu: &AtomicBool) -> Sonuc {
    let hedef = match hedef_ac(klasor, ad, i.uzanti()) {
        Ok(h) => h,
        Err(e) => return Sonuc::Hata(format!("{} açılamadı: {e}", klasor.display())),
    };
    let sil = |s: Sonuc| {
        let _ = std::fs::remove_file(&hedef);
        s
    };
    let mut c = match Command::new("ffmpeg")
        .args(i.argumanlar(&hedef))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return sil(Sonuc::Hata(e.to_string())),
    };
    let (cikti, hata) = (c.stdout.take(), c.stderr.take());
    if let Ok(mut s) = surec.lock() {
        *s = Some(c);
    }
    // hata çıktısı dolup ffmpeg'i bekletmesin
    let hata = std::thread::spawn(move || {
        let mut m = String::new();
        if let Some(h) = hata {
            let _ = h.take(8192).read_to_string(&mut m);
        }
        m
    });
    let sure = (i.son - i.bas).max(0.001);
    if let Some(o) = cikti {
        for satir in BufReader::new(o).lines().map_while(Result::ok) {
            if durduruldu.load(Ordering::Acquire) {
                break;
            }
            if let Some(us) = satir.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                ilerleme((us / 1e6 / sure).clamp(0.0, 1.0));
            }
        }
    }
    let mut c = surec.lock().ok().and_then(|mut s| s.take());
    if durduruldu.load(Ordering::Acquire) {
        if let Some(c) = c.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        return sil(Sonuc::Durduruldu);
    }
    let tamam = c.as_mut().and_then(|c| c.wait().ok()).is_some_and(|s| s.success());
    let bos = std::fs::metadata(&hedef).map_or(true, |m| m.len() == 0);
    if tamam && !bos { Sonuc::Tamam(hedef) } else { sil(Sonuc::Hata(hata.join().unwrap_or_default())) }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn istek(hizli: bool) -> Istek {
        Istek { giris: "/v/-Bölüm 1.mkv".into(), bas: 12.0, son: 20.5, goruntu: Some(0), ses: Some(2), hizli }
    }

    #[test]
    fn arguman_sirasi() {
        let v: Vec<String> = istek(false).argumanlar(Path::new("/k/x.mp4")).iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let yer = |a: &str| v.iter().position(|x| x == a).unwrap();
        assert_eq!(v[yer("-i") + 1], "file:/v/-Bölüm 1.mkv");
        assert_eq!((v[yer("-ss") + 1].as_str(), v[yer("-t") + 1].as_str()), ("12.000", "8.500"));
        assert!(yer("-ss") < yer("-i") && yer("-i") < yer("-map"));
        assert_eq!(v.last().unwrap(), "file:/k/x.mp4");
        assert_eq!(v.iter().filter(|a| a.contains("-Bölüm")).count(), 1);
        assert!(istek(true).argumanlar(Path::new("/k")).iter().any(|a| a == "copy"));
    }

    #[test]
    fn var_olana_dokunmaz() {
        let d = std::env::temp_dir().join(format!("curtain-kesit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.mp4"), "eski").unwrap();
        let y = hedef_ac(&d, "a", "mp4").unwrap();
        assert_eq!(y.file_name().unwrap(), "a (2).mp4");
        assert_eq!(hedef_ac(&d, "a", "mp4").unwrap().file_name().unwrap(), "a (3).mp4");
        assert_eq!(std::fs::read(d.join("a.mp4")).unwrap(), b"eski");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn keser_asil_dosya_degismez() {
        if !ffmpeg_var() {
            return;
        }
        let d = std::env::temp_dir().join(format!("curtain-kesit-k-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let asil = d.join("-asıl %d.mkv");
        let uret = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=s=161x121:r=25", "-t", "3", "-c:v", "mpeg4", "-g", "25"])
            .arg(format!("file:{}", asil.display()))
            .status()
            .unwrap();
        assert!(uret.success());
        let once = std::fs::read(&asil).unwrap();
        for (hizli, ad) in [(false, "x.mp4"), (false, "x (2).mp4"), (true, "x.mkv")] {
            let (g, a) = std::sync::mpsc::channel();
            let i = Istek { giris: asil.clone(), bas: 1.0, son: 2.0, goruntu: Some(0), ses: None, hizli };
            let _k = baslat(i, d.join("k"), "x".into(), |o| assert!((0.0..=1.0).contains(&o)), move |s| g.send(s).unwrap());
            match a.recv().unwrap() {
                Sonuc::Tamam(y) => {
                    assert_eq!(y.file_name().unwrap(), ad);
                    assert!(std::fs::metadata(&y).unwrap().len() > 500);
                }
                s => panic!("{s:?}"),
            }
        }
        assert!(once == std::fs::read(&asil).unwrap());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn hata_yarim_dosya_birakmaz() {
        if !ffmpeg_var() {
            return;
        }
        let d = std::env::temp_dir().join(format!("curtain-kesit-h-{}", std::process::id()));
        let (g, a) = std::sync::mpsc::channel();
        let i = Istek { giris: "/olmayan/dosya.mkv".into(), ..istek(false) };
        let _k = baslat(i, d.clone(), "x".into(), |_| {}, move |s| g.send(s).unwrap());
        assert!(matches!(a.recv().unwrap(), Sonuc::Hata(m) if m.contains("No such file")));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
