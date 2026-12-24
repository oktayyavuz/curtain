// Videoyu Slint penceresinin OpenGL bağlamına, arayüzün altına çizer (BeforeRendering).
//
// Kare önce pencere boyutundaki ara arabelleğe, oradan pencereye kopyalanır: arayüz başka bir sebeple
// (düğme, süre çubuğu) yeniden çizilirken mpv aynı kareyi baştan işlemez. mpv'den önce Slint'in
// (femtovg) bıraktığı OpenGL durumu saklanıp temizlenir, sonra geri yüklenir.

use crate::motor::Motor;
use libmpv2::Mpv;
use libmpv2::render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_void};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

type Yukle<'a> = &'a dyn Fn(&CStr) -> *const c_void;
type GetIntegerv = unsafe extern "system" fn(u32, *mut i32);
type GetFloatv = unsafe extern "system" fn(u32, *mut f32);
type IkiliU = unsafe extern "system" fn(u32, u32);
type Dortlu = unsafe extern "system" fn(i32, i32, i32, i32);
type GenNesne = unsafe extern "system" fn(i32, *mut u32);
type SilNesne = unsafe extern "system" fn(i32, *const u32);
type RbDepo = unsafe extern "system" fn(u32, u32, i32, i32);
type FbRb = unsafe extern "system" fn(u32, u32, u32, u32);
type FbDurum = unsafe extern "system" fn(u32) -> u32;
type Blit = unsafe extern "system" fn(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
type IsEnabled = unsafe extern "system" fn(u32) -> u8;
type TekliU = unsafe extern "system" fn(u32);
type ClearColor = unsafe extern "system" fn(f32, f32, f32, f32);
type PixelStorei = unsafe extern "system" fn(u32, i32);
type GetString = unsafe extern "system" fn(u32) -> *const std::ffi::c_char;

const FRAMEBUFFER: u32 = 0x8D40;
const READ_FRAMEBUFFER: u32 = 0x8CA8;
const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const DRAW_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const RENDERBUFFER: u32 = 0x8D41;
const RGBA8: u32 = 0x8058;
const COLOR_ATTACHMENT0: u32 = 0x8CE0;
const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const COLOR_BUFFER_BIT: u32 = 0x4000;
const NEAREST: u32 = 0x2600;
const VIEWPORT: u32 = 0x0BA2;
const SCISSOR_TEST: u32 = 0x0C11;
const SCISSOR_BOX: u32 = 0x0C10;
const COLOR_CLEAR_VALUE: u32 = 0x0C22;
const CURRENT_PROGRAM: u32 = 0x8B8D;
const ACTIVE_TEXTURE: u32 = 0x84E0;
const TEXTURE0: u32 = 0x84C0;
const TEXTURE_2D: u32 = 0x0DE1;
const TEXTURE_BINDING_2D: u32 = 0x8069;
const VERTEX_ARRAY_BINDING: u32 = 0x85B5;
const ARRAY_BUFFER: u32 = 0x8892;
const ARRAY_BUFFER_BINDING: u32 = 0x8894;
const PIXEL_PACK_BUFFER: u32 = 0x88EB;
const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
const PIXEL_PACK_BUFFER_BINDING: u32 = 0x88ED;
const PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
/// UNPACK_/PACK_ ALIGNMENT, ROW_LENGTH, SKIP_ROWS, SKIP_PIXELS ve varsayılanları
const AKTARIM: [(u32, i32); 8] =
    [(0x0CF5, 4), (0x0CF2, 0), (0x0CF3, 0), (0x0CF4, 0), (0x0D05, 4), (0x0D02, 0), (0x0D03, 0), (0x0D04, 0)];
/// SCISSOR_TEST, BLEND, STENCIL_TEST, DEPTH_TEST, CULL_FACE
const ACIKLAR: [u32; 5] = [SCISSOR_TEST, 0x0BE2, 0x0B90, 0x0B71, 0x0B44];

#[derive(Clone, Copy)]
struct Gl {
    get_integerv: GetIntegerv,
    get_floatv: GetFloatv,
    viewport: Dortlu,
    scissor: Dortlu,
    bind_fb: IkiliU,
    gen_fb: GenNesne,
    sil_fb: SilNesne,
    gen_rb: GenNesne,
    sil_rb: SilNesne,
    bind_rb: IkiliU,
    rb_depo: RbDepo,
    fb_rb: FbRb,
    fb_durum: FbDurum,
    blit: Blit,
    acik_mi: IsEnabled,
    ac: TekliU,
    kapa: TekliU,
    clear_color: ClearColor,
    clear: TekliU,
    pixel_store: PixelStorei,
    bind_buffer: IkiliU,
    bind_texture: IkiliU,
    active_texture: TekliU,
    use_program: TekliU,
    bind_vao: TekliU,
}

/// # Safety
/// T, bağlamdaki `ad` işlevinin imzası olmalı.
unsafe fn islev<T: Copy>(yukle: Yukle, ad: &CStr) -> Option<T> {
    let p = yukle(ad);
    // SAFETY: çağıranın sözü; ikisi de işaretçi boyutunda
    (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) })
}

impl Gl {
    fn yukle(y: Yukle) -> Option<Self> {
        // SAFETY: imzalar OpenGL 3 / ES 3 belirtimindeki gibi
        unsafe {
            Some(Self {
                get_integerv: islev(y, c"glGetIntegerv")?,
                get_floatv: islev(y, c"glGetFloatv")?,
                viewport: islev(y, c"glViewport")?,
                scissor: islev(y, c"glScissor")?,
                bind_fb: islev(y, c"glBindFramebuffer")?,
                gen_fb: islev(y, c"glGenFramebuffers")?,
                sil_fb: islev(y, c"glDeleteFramebuffers")?,
                gen_rb: islev(y, c"glGenRenderbuffers")?,
                sil_rb: islev(y, c"glDeleteRenderbuffers")?,
                bind_rb: islev(y, c"glBindRenderbuffer")?,
                rb_depo: islev(y, c"glRenderbufferStorage")?,
                fb_rb: islev(y, c"glFramebufferRenderbuffer")?,
                fb_durum: islev(y, c"glCheckFramebufferStatus")?,
                blit: islev(y, c"glBlitFramebuffer")?,
                acik_mi: islev(y, c"glIsEnabled")?,
                ac: islev(y, c"glEnable")?,
                kapa: islev(y, c"glDisable")?,
                clear_color: islev(y, c"glClearColor")?,
                clear: islev(y, c"glClear")?,
                pixel_store: islev(y, c"glPixelStorei")?,
                bind_buffer: islev(y, c"glBindBuffer")?,
                bind_texture: islev(y, c"glBindTexture")?,
                active_texture: islev(y, c"glActiveTexture")?,
                use_program: islev(y, c"glUseProgram")?,
                bind_vao: islev(y, c"glBindVertexArray")?,
            })
        }
    }

    fn sayi(&self, ad: u32) -> i32 {
        let mut v = 0;
        // SAFETY: bağlam etkin
        unsafe { (self.get_integerv)(ad, &mut v) };
        v
    }
}

/// Slint'in OpenGL durumu: mpv'den önce saklanır ve temizlenir, düşerken geri yüklenir
struct Koruma {
    gl: Gl,
    fbo: i32,
    goruntu: [i32; 4],
    program: i32,
    birim: i32,
    doku: i32,
    vao: i32,
    dizi: i32,
    unpack: i32,
    pack: i32,
    aktarim: [i32; 8],
    acik: [bool; 5],
    makas: [i32; 4],
    renk: [f32; 4],
}

impl Koruma {
    /// Yalnız BeforeRendering içinde (bağlam etkinken) çağrılır
    fn al(gl: Gl) -> Self {
        let birim = gl.sayi(ACTIVE_TEXTURE);
        let (mut goruntu, mut makas, mut renk) = ([0; 4], [0; 4], [0.0; 4]);
        // SAFETY: bağlam etkin, dizi boyutları belirtimdeki gibi
        unsafe {
            (gl.active_texture)(TEXTURE0);
            (gl.get_integerv)(VIEWPORT, goruntu.as_mut_ptr());
            (gl.get_integerv)(SCISSOR_BOX, makas.as_mut_ptr());
            (gl.get_floatv)(COLOR_CLEAR_VALUE, renk.as_mut_ptr());
        }
        let k = Self {
            gl,
            fbo: gl.sayi(DRAW_FRAMEBUFFER_BINDING),
            goruntu,
            program: gl.sayi(CURRENT_PROGRAM),
            birim,
            doku: gl.sayi(TEXTURE_BINDING_2D),
            vao: gl.sayi(VERTEX_ARRAY_BINDING),
            dizi: gl.sayi(ARRAY_BUFFER_BINDING),
            unpack: gl.sayi(PIXEL_UNPACK_BUFFER_BINDING),
            pack: gl.sayi(PIXEL_PACK_BUFFER_BINDING),
            aktarim: AKTARIM.map(|(a, _)| gl.sayi(a)),
            // SAFETY: bağlam etkin
            acik: ACIKLAR.map(|a| unsafe { (gl.acik_mi)(a) } != 0),
            makas,
            renk,
        };
        // SAFETY: bağlam etkin
        unsafe {
            (gl.bind_buffer)(PIXEL_UNPACK_BUFFER, 0);
            (gl.bind_buffer)(PIXEL_PACK_BUFFER, 0);
            AKTARIM.iter().for_each(|(a, v)| (gl.pixel_store)(*a, *v));
            ACIKLAR.iter().for_each(|a| (gl.kapa)(*a));
            (gl.use_program)(0);
            (gl.bind_vao)(0);
        }
        k
    }
}

impl Drop for Koruma {
    fn drop(&mut self) {
        let gl = &self.gl;
        // SAFETY: bağlam hâlâ etkin (aynı bildirim içinde)
        unsafe {
            (gl.bind_buffer)(PIXEL_UNPACK_BUFFER, self.unpack as u32);
            (gl.bind_buffer)(PIXEL_PACK_BUFFER, self.pack as u32);
            for ((a, _), v) in AKTARIM.iter().zip(self.aktarim) {
                (gl.pixel_store)(*a, v);
            }
            for (a, acik) in ACIKLAR.iter().zip(self.acik) {
                if acik { (gl.ac)(*a) } else { (gl.kapa)(*a) }
            }
            (gl.scissor)(self.makas[0], self.makas[1], self.makas[2], self.makas[3]);
            (gl.clear_color)(self.renk[0], self.renk[1], self.renk[2], self.renk[3]);
            (gl.bind_vao)(self.vao as u32);
            (gl.bind_buffer)(ARRAY_BUFFER, self.dizi as u32);
            (gl.use_program)(self.program as u32);
            (gl.active_texture)(TEXTURE0);
            (gl.bind_texture)(TEXTURE_2D, self.doku as u32);
            (gl.active_texture)(self.birim as u32);
            (gl.bind_fb)(FRAMEBUFFER, self.fbo as u32);
            (gl.viewport)(self.goruntu[0], self.goruntu[1], self.goruntu[2], self.goruntu[3]);
        }
    }
}

/// Slint'in verdiği yükleyici; yalnız çizim bağlamı kurulurken kullanılır
struct GlYukleyici(*const (dyn Fn(&CStr) -> *const c_void + 'static));

fn gl_islev(y: &GlYukleyici, ad: &str) -> *mut c_void {
    let Ok(c) = CString::new(ad) else { return std::ptr::null_mut() };
    // SAFETY: mpv işlevleri yalnız mpv_render_context_create sırasında yükler; Slint'in yükleyicisi o an yaşıyor
    unsafe { (*y.0)(&c) as *mut c_void }
}

struct Cizim {
    baglam: RenderContext<'static>,
    gl: Gl,
    fb: u32,
    rb: u32,
    boyut: (i32, i32),
    gecerli: bool,
    /// Bağlam mpv'den önce bırakılmalı (alanlar sırayla düşer)
    _mpv: Arc<Mpv>,
}

thread_local! {
    static CIZIM: RefCell<Option<Cizim>> = const { RefCell::new(None) };
    static KURULAMADI: Cell<bool> = const { Cell::new(false) };
}

static BEKLIYOR: AtomicBool = AtomicBool::new(false);
/// Ölçüm: Slint karesi ve mpv çizimi sayısı
pub static KARE: AtomicU64 = AtomicU64::new(0);
pub static MPV_KARE: AtomicU64 = AtomicU64::new(0);
/// Çizimin yapıldığı ekran kartı
pub static EKRAN_KARTI: OnceLock<String> = OnceLock::new();

/// mpv çizim bağlamı kurulu mu (kurulmadan dosya açılırsa mpv görüntüyü kapatır)
pub fn hazir() -> bool {
    CIZIM.with(|c| c.borrow().is_some())
}

pub fn kurulamadi() -> bool {
    KURULAMADI.with(Cell::get)
}

/// `ekran`: wl_display ya da X11 Display; VA-API karelerinin kopyasız çizilebilmesi için mpv'ye verilir
pub enum Ekran {
    Wayland(*const c_void),
    X11(*const c_void),
    Yok,
}

fn kur(yukle: Yukle, motor: &Motor, ekran: Ekran, yenile: impl Fn() + Send + 'static) -> Result<Cizim, String> {
    // yalnız deneme derlemesinde: yazılım çizimine geçiş sınansın
    if cfg!(debug_assertions) && std::env::var_os("CURTAIN_GL_BOZ").is_some() {
        return Err("deneme: çizim bağlamı kurulmadı".into());
    }
    let gl = Gl::yukle(yukle).ok_or("OpenGL 3 işlevleri bulunamadı")?;
    // SAFETY: imza belirtimdeki gibi; bağlam etkin, dönen dizgi NUL ile biter
    unsafe {
        if let Some(gs) = islev::<GetString>(yukle, c"glGetString") {
            let p = gs(0x1F01);
            if !p.is_null() {
                let _ = EKRAN_KARTI.set(CStr::from_ptr(p).to_string_lossy().into_owned());
            }
        }
    }
    let _koruma = Koruma::al(gl);
    // SAFETY: yalnız ömür uzatılıyor; bkz. gl_islev
    let isaretci: *const (dyn Fn(&CStr) -> *const c_void + 'static) =
        unsafe { std::mem::transmute(yukle as *const (dyn Fn(&CStr) -> *const c_void + '_)) };
    // SAFETY: mpv Arc içinde sabit adreste ve `_mpv` ile bağlamdan sonra bırakılıyor
    let mpv: &'static Mpv = unsafe { &*Arc::as_ptr(&motor.mpv) };
    let mut p = vec![
        RenderParam::ApiType(RenderParamApiType::OpenGl),
        RenderParam::InitParams(OpenGLInitParams { get_proc_address: gl_islev, ctx: GlYukleyici(isaretci) }),
    ];
    match ekran {
        Ekran::Wayland(e) => p.push(RenderParam::WaylandDisplay(e)),
        Ekran::X11(e) => p.push(RenderParam::X11Display(e)),
        Ekran::Yok => {}
    }
    let mut baglam = mpv.create_render_context(p).map_err(|e| format!("mpv çizim bağlamı kurulamadı: {e:?}"))?;
    baglam.set_update_callback(yenile);
    Ok(Cizim { baglam, gl, fb: 0, rb: 0, boyut: (0, 0), gecerli: false, _mpv: motor.mpv.clone() })
}

/// BeforeRendering. `w`, `h`: görüntüye kalan alan (sağında yan panel olabilir). `goster`: video sahnesi açık; değilse kareler yalnız alındı sayılır
pub fn ciz(yukle: Yukle, motor: &Motor, ekran: impl FnOnce() -> Ekran, w: i32, h: i32, goster: bool, pencere: &slint::Weak<crate::Pencere>) {
    KARE.fetch_add(1, Ordering::Relaxed);
    if !hazir() {
        if kurulamadi() {
            return;
        }
        let p = pencere.clone();
        let yenile = move || {
            // istekler birleştirilir: bekleyen varken yenisi gönderilmez
            if BEKLIYOR.swap(true, Ordering::AcqRel) {
                return;
            }
            let p = p.clone();
            let _ = slint::invoke_from_event_loop(move || {
                BEKLIYOR.store(false, Ordering::Release);
                if let Some(p) = p.upgrade() {
                    slint::ComponentHandle::window(&p).request_redraw();
                }
            });
        };
        match kur(yukle, motor, ekran(), yenile) {
            Ok(c) => CIZIM.with(|x| *x.borrow_mut() = Some(c)),
            Err(e) => {
                log::error!("{e}");
                KURULAMADI.with(|k| k.set(true));
                return;
            }
        }
    }
    CIZIM.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.ciz(w, h, goster);
        }
    });
}

impl Drop for Cizim {
    /// libmpv2 geri çağrıyı bağlamdan önce siler; oynayan videoda mpv o arada silinmiş belleği çağırıp
    /// yığını bozuyordu. Yerine boşu takılınca eskisi mpv'nin kilidi altında, güvenle bırakılır.
    fn drop(&mut self) {
        self.baglam.set_update_callback(|| {});
    }
}

impl Cizim {
    fn ciz(&mut self, w: i32, h: i32, goster: bool) {
        let yeni = self.baglam.update().is_ok_and(|b| b & libmpv2::render::mpv_render_update::Frame != 0);
        if w < 2 || h < 2 || (!goster && !yeni) {
            return;
        }
        let k = Koruma::al(self.gl);
        if self.boyut != (w, h) && !self.boyutla(w, h) {
            return;
        }
        if yeni || !self.gecerli {
            MPV_KARE.fetch_add(1, Ordering::Relaxed);
            if let Err(e) = self.baglam.render::<GlYukleyici>(self.fb as i32, w, h, true) {
                log::debug!("mpv çizemedi: {e:?}");
            }
            self.gecerli = true;
        }
        if goster {
            let gl = &self.gl;
            // SAFETY: bağlam etkin; makas Koruma::al'da kapatıldı
            unsafe {
                (gl.kapa)(SCISSOR_TEST);
                (gl.bind_fb)(READ_FRAMEBUFFER, self.fb);
                (gl.bind_fb)(DRAW_FRAMEBUFFER, k.fbo as u32);
                if w < k.goruntu[2] {
                    // panel açılırken yanında eski kareden parça kalmasın
                    (gl.clear_color)(0.0, 0.0, 0.0, 1.0);
                    (gl.clear)(COLOR_BUFFER_BIT);
                }
                (gl.blit)(0, 0, w, h, 0, 0, w, h, COLOR_BUFFER_BIT, NEAREST);
            }
        }
    }

    fn boyutla(&mut self, w: i32, h: i32) -> bool {
        let gl = &self.gl;
        self.gecerli = false;
        self.boyut = (w, h);
        // SAFETY: bağlam etkin
        unsafe {
            if self.fb == 0 {
                (gl.gen_fb)(1, &mut self.fb);
                (gl.gen_rb)(1, &mut self.rb);
            }
            (gl.bind_rb)(RENDERBUFFER, self.rb);
            (gl.rb_depo)(RENDERBUFFER, RGBA8, w, h);
            (gl.bind_rb)(RENDERBUFFER, 0);
            (gl.bind_fb)(FRAMEBUFFER, self.fb);
            (gl.fb_rb)(FRAMEBUFFER, COLOR_ATTACHMENT0, RENDERBUFFER, self.rb);
            (gl.clear_color)(0.0, 0.0, 0.0, 1.0);
            (gl.clear)(COLOR_BUFFER_BIT);
            (gl.fb_durum)(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        }
    }
}

/// RenderingTeardown: OpenGL bağlamı kapanmadan
pub fn birak() {
    KURULAMADI.with(|k| k.set(false));
    CIZIM.with(|c| {
        if let Some(c) = c.borrow_mut().take()
            && c.fb != 0
        {
            // SAFETY: bağlam etkin
            unsafe {
                (c.gl.sil_fb)(1, &c.fb);
                (c.gl.sil_rb)(1, &c.rb);
            }
        }
    });
}

/// Çizim sırasında (oynatıcı boşaltılırken) bırakma: Slint'in durumu korunur
pub fn cizerken_birak(yukle: Yukle) {
    let koruma = Gl::yukle(yukle).map(Koruma::al);
    birak();
    drop(koruma);
}
