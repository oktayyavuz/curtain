// mpv'nin yazılım çizim arabirimi: kareyi belleğe çizer. Önizleme kareleri (kendi iş parçacığında) ve
// OpenGL'siz sistemlerde videonun kendisi bununla çizilir. libmpv2 bunu sarmadığı için doğrudan libmpv2-sys.

use libmpv2::Mpv;
use libmpv2_sys as sys;
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::ffi::{c_int, c_void};
use std::sync::Arc;

pub struct Cizici {
    baglam: *mut sys::mpv_render_context,
    /// Haberci kutusu; bağlam yaşadıkça geçerli kalmalı
    haberci: *mut Haberci,
    /// Bağlam mpv örneğinden önce bırakılmalı
    _mpv: Arc<Mpv>,
}

type Haberci = Box<dyn Fn() + Send + Sync>;

unsafe extern "C" fn haber(v: *mut c_void) {
    // SAFETY: v, Cizici::kur'da ayrılan ve bağlamdan sonra bırakılan Haberci
    unsafe { (*(v as *mut Haberci))() }
}

impl Cizici {
    pub fn kur(mpv: &Arc<Mpv>, yeni_kare: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let mut baglam = std::ptr::null_mut();
        let mut p = [
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
                data: sys::MPV_RENDER_API_TYPE_SW.as_ptr() as *mut c_void,
            },
            sys::mpv_render_param { type_: 0, data: std::ptr::null_mut() },
        ];
        // SAFETY: mpv örneği yaşıyor (Arc), parametre dizisi 0 ile bitiyor
        let hata = unsafe { sys::mpv_render_context_create(&mut baglam, mpv.ctx.as_ptr(), p.as_mut_ptr()) };
        if hata < 0 || baglam.is_null() {
            return Err(format!("yazılım çizimi kurulamadı ({hata})"));
        }
        let haberci: *mut Haberci = Box::into_raw(Box::new(Box::new(yeni_kare)));
        // SAFETY: haberci bağlamdan sonra bırakılıyor
        unsafe { sys::mpv_render_context_set_update_callback(baglam, Some(haber), haberci.cast()) };
        Ok(Self { baglam, haberci, _mpv: mpv.clone() })
    }

    pub fn yeni_kare(&self) -> bool {
        // SAFETY: bağlam yaşıyor
        unsafe { sys::mpv_render_context_update(self.baglam) & 1 != 0 }
    }

    pub fn ciz(&self, w: u32, h: u32) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
        let mut kare = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        let mut boyut: [c_int; 2] = [w as i32, h as i32];
        let mut satir: usize = w as usize * 3;
        let mut p = [
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_SW_SIZE,
                data: boyut.as_mut_ptr().cast(),
            },
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_SW_FORMAT,
                data: c"rgb24".as_ptr() as *mut c_void,
            },
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut satir as *mut usize).cast(),
            },
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_SW_POINTER,
                data: kare.make_mut_bytes().as_mut_ptr().cast(),
            },
            sys::mpv_render_param { type_: 0, data: std::ptr::null_mut() },
        ];
        // SAFETY: arabellek satir*h bayt; bütün işaretçiler çağrı boyunca geçerli
        let hata = unsafe { sys::mpv_render_context_render(self.baglam, p.as_mut_ptr()) };
        (hata >= 0).then_some(kare)
    }
}

impl Drop for Cizici {
    fn drop(&mut self) {
        // SAFETY: bağlam ve haberci bir kez bırakılıyor, önce bağlam
        unsafe {
            sys::mpv_render_context_free(self.baglam);
            drop(Box::from_raw(self.haberci));
        }
    }
}
