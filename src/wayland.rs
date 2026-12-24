// winit'in yapmadığı Wayland işleri: dosya sürükle-bırak, pencereyi belirteçle öne getirme, uykuyu engelleme.
//
// winit'in wl_display'i üzerinde kendi olay kuyruğumuz var ve onu ayrı bir iş parçacığı bekler; olay
// yokken uyanmaz. Bırakılan dosyaların listesi de orada okunur, arayüz karşı uygulamayı beklemez.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use slint::winit_030::winit::window::Window;
use std::ffi::c_void;
use std::io::Read;
use std::os::fd::AsFd;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{DndAction, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_registry::WlRegistry,
    wl_seat::{self, WlSeat},
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;
use wayland_sys::{client::*, ffi_dispatch};

const URI_LISTESI: &str = "text/uri-list";

pub enum Birakma {
    Uzerinde,
    Ayrildi,
    Birakildi(Vec<String>),
}

struct Durum {
    haber: Box<dyn Fn(Birakma) + Send>,
    /// Üstümüzde sürüklenen öneri ve türleri
    oneri: Option<WlDataOffer>,
    turler: Vec<(ObjectId, bool)>,
    baglanti: Connection,
}

struct Wayland {
    baglanti: Connection,
    kuyruk: QueueHandle<Durum>,
    yuzey: WlSurface,
    etkinlestirme: Option<XdgActivationV1>,
    uyku: Option<ZwpIdleInhibitManagerV1>,
    engel: Option<ZwpIdleInhibitorV1>,
    _yonetici: Option<WlDataDeviceManager>,
}

static WAYLAND: Mutex<Option<Wayland>> = Mutex::new(None);
/// winit'in wl_display'i
static EKRAN: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// NVIDIA'nın EGL katmanı her karede wl_display'in varsayılan kuyruğuna bir olay (wl_buffer.release)
/// bırakır ve onu uygulamanın boşaltmasını bekler. winit kendi kuyruğunu kullandığından kimse boşaltmaz,
/// bellek dakikada 1 MB büyür. Arayüzün iş parçacığından, çizimden önce çağrılır.
pub fn varsayilan_kuyrugu_bosalt() {
    let e = EKRAN.load(Ordering::Relaxed);
    if !e.is_null() {
        // SAFETY: wl_display uygulama boyunca yaşıyor; çağrı beklemez, yalnız gelmiş olayları işler
        unsafe { ffi_dispatch!(wayland_client_handle(), wl_display_dispatch_pending, e.cast()) };
    }
}

fn ekran_ve_yuzey(w: &Window) -> Option<(*mut c_void, *mut c_void)> {
    match (w.display_handle().ok()?.as_raw(), w.window_handle().ok()?.as_raw()) {
        (RawDisplayHandle::Wayland(e), RawWindowHandle::Wayland(y)) => Some((e.display.as_ptr(), y.surface.as_ptr())),
        _ => None,
    }
}

/// Pencere Wayland'deyse kurar; X11'de bir şey yapmaz (sürükle-bırakı orada winit iletir)
pub fn kur(w: &Window, haber: impl Fn(Birakma) + Send + 'static) -> Result<(), String> {
    let Some((ekran, yuzey)) = ekran_ve_yuzey(w) else { return Ok(()) };
    EKRAN.store(ekran, Ordering::Relaxed);
    // SAFETY: wl_display winit'e ait ve uygulama boyunca yaşıyor; yabancı ekran olduğu için Backend onu kapatmaz
    let baglanti = Connection::from_backend(unsafe { Backend::from_foreign_display(ekran.cast()) });
    let (kuresel, mut kuyruk) = registry_queue_init::<Durum>(&baglanti).map_err(|e| e.to_string())?;
    let qh = kuyruk.handle();
    // SAFETY: yüzey winit penceresine ait ve uygulama boyunca yaşıyor
    let kimlik = unsafe { ObjectId::from_ptr(WlSurface::interface(), yuzey.cast()) }.map_err(|e| e.to_string())?;
    let yuzey = WlSurface::from_id(&baglanti, kimlik).map_err(|e| e.to_string())?;
    let koltuk = kuresel.bind::<WlSeat, _, _>(&qh, 1..=1, ()).ok();
    let yonetici = kuresel.bind::<WlDataDeviceManager, _, _>(&qh, 3..=3, ()).ok();
    if let (Some(k), Some(y)) = (&koltuk, &yonetici) {
        y.get_data_device(k, &qh, ());
    }
    let wl = Wayland {
        yuzey,
        etkinlestirme: kuresel.bind(&qh, 1..=1, ()).ok(),
        uyku: kuresel.bind(&qh, 1..=1, ()).ok(),
        engel: None,
        kuyruk: qh,
        _yonetici: yonetici,
        baglanti: baglanti.clone(),
    };
    let _ = baglanti.flush();
    *WAYLAND.lock().unwrap() = Some(wl);
    let mut durum = Durum { haber: Box::new(haber), oneri: None, turler: Vec::new(), baglanti };
    std::thread::Builder::new()
        .name("wayland".into())
        .spawn(move || while kuyruk.blocking_dispatch(&mut durum).is_ok() {})
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Pencereyi, onu isteyen uygulamanın verdiği belirteçle öne getirir
pub fn one_getir(belirtec: &str) -> bool {
    let w = WAYLAND.lock().unwrap();
    let Some(w) = w.as_ref() else { return false };
    let Some(e) = &w.etkinlestirme else { return false };
    e.activate(belirtec.to_string(), &w.yuzey);
    w.baglanti.flush().is_ok()
}

/// Pencere göründüğü sürece ekranın kararmasını engeller. false: bileşikçi desteklemiyor
pub fn uykuyu_engelle(acik: bool) -> bool {
    let mut w = WAYLAND.lock().unwrap();
    let Some(w) = w.as_mut() else { return false };
    let Some(y) = &w.uyku else { return false };
    if !acik {
        if let Some(e) = w.engel.take() {
            e.destroy();
        }
    } else if w.engel.is_none() {
        w.engel = Some(y.create_inhibitor(&w.yuzey, &w.kuyruk, ()));
    }
    w.baglanti.flush().is_ok()
}

impl Dispatch<WlRegistry, GlobalListContents> for Durum {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Durum {
    fn event(_: &mut Self, _: &WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(Durum: ignore XdgActivationV1);
delegate_noop!(Durum: ignore ZwpIdleInhibitManagerV1);
delegate_noop!(Durum: ignore ZwpIdleInhibitorV1);
delegate_noop!(Durum: ignore WlDataDeviceManager);

impl Dispatch<WlDataOffer, ()> for Durum {
    fn event(d: &mut Self, o: &WlDataOffer, olay: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = olay
            && mime_type == URI_LISTESI
            && let Some(t) = d.turler.iter_mut().find(|t| t.0 == o.id())
        {
            t.1 = true;
        }
    }
}

impl Durum {
    fn oneriyi_birak(&mut self, o: &WlDataOffer) {
        self.turler.retain(|t| t.0 != o.id());
        o.destroy();
    }
}

impl Dispatch<WlDataDevice, ()> for Durum {
    fn event(d: &mut Self, _: &WlDataDevice, olay: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_data_device::Event;
        match olay {
            Event::DataOffer { id } => d.turler.push((id.id(), false)),
            Event::Enter { serial, id: Some(o), .. } => {
                if d.turler.iter().any(|t| t.0 == o.id() && t.1) {
                    o.accept(serial, Some(URI_LISTESI.into()));
                    o.set_actions(DndAction::Copy, DndAction::Copy);
                    d.oneri = Some(o);
                    (d.haber)(Birakma::Uzerinde);
                } else {
                    o.accept(serial, None);
                    d.oneriyi_birak(&o);
                }
            }
            Event::Leave => {
                if let Some(o) = d.oneri.take() {
                    d.oneriyi_birak(&o);
                    (d.haber)(Birakma::Ayrildi);
                }
            }
            Event::Drop => {
                if let Some(o) = d.oneri.take() {
                    let metin = d.al(&o);
                    o.finish();
                    d.oneriyi_birak(&o);
                    let _ = d.baglanti.flush();
                    (d.haber)(Birakma::Birakildi(uri_listesi(&metin)));
                }
            }
            // pano: ilgilenmiyoruz
            Event::Selection { id: Some(o) } => d.oneriyi_birak(&o),
            _ => {}
        }
    }

    event_created_child!(Durum, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Durum {
    fn al(&self, o: &WlDataOffer) -> String {
        let Ok((mut oku, yaz)) = std::io::pipe() else { return String::new() };
        o.receive(URI_LISTESI.into(), yaz.as_fd());
        let _ = self.baglanti.flush();
        // yazma ucu karşı tarafta kalsın ki okuma bitince dursun
        drop(yaz);
        let mut b = Vec::new();
        let _ = oku.by_ref().take(1024 * 1024).read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    }
}

/// text/uri-list: satır başına bir adres, # ile başlayanlar açıklama
pub fn uri_listesi(metin: &str) -> Vec<String> {
    metin.lines().map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('#')).map(String::from).collect()
}

#[cfg(test)]
mod testler {
    #[test]
    fn uri_satirlari() {
        assert_eq!(super::uri_listesi("# x\r\nfile:///a%20b.mkv\r\n\r\nfile:///c.mkv"), ["file:///a%20b.mkv", "file:///c.mkv"]);
    }
}
