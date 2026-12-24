// mpv ses süzgeci: gece modu ve %100'ün üstündeki ses.

/// Gürültüyü kısar, konuşmayı öne alır. Çok kanallı seste konuşma orta kanaldadır: stereoya indirirken o ağır basar.
fn gece(kanallar: &str) -> String {
    let ad = kanallar.trim();
    let yan = match ad {
        "5.1" | "5.0" | "6.1(back)" => Some("BL,BR"),
        "5.1(side)" | "5.0(side)" | "6.1" | "6.0" | "7.0" | "7.1" => Some("SL,SR"),
        "3.0" | "3.1" => Some(""),
        _ => None,
    };
    let karisim = yan.map_or(String::new(), |y| {
        let (l, r) = y.split_once(',').map_or((String::new(), String::new()), |(l, r)| (format!("+0.5{l}"), format!("+0.5{r}")));
        format!("pan=stereo|FL<FL+1.4FC{l}|FR<FR+1.4FC{r},")
    });
    // Alçak uğultu biraz iner, konuşma bandı biraz çıkar; sonra ani yükselişler bastırılıp geneli yükseltilir
    format!(
        "{karisim}highpass=f=70,equalizer=f=2400:t=q:w=0.9:g=3,\
         acompressor=threshold=0.025:ratio=8:attack=5:release=400:knee=4:makeup=3,alimiter=limit=0.5:level=false:attack=3:release=120"
    )
}

/// mpv'nin ses düzeyi eğrisi (küp)
pub fn kazanc(ses: f64) -> f64 {
    (ses / 100.0).powi(3)
}

/// mpv `af` değeri. %100 üstü burada, sınırlayıcıyla verilir: mpv'nin kendi yükseltmesi tepeleri kırpıp cızırdatır
pub fn zincir(gece_modu: bool, kanallar: &str, ses: f64) -> String {
    let mut v = Vec::new();
    if gece_modu {
        v.push(format!("@gece:lavfi=[{}]", gece(kanallar)));
    }
    if ses > 100.0 {
        v.push(format!("@guc:lavfi=[volume=volume={:.3},alimiter=limit=0.97:level=false:attack=4:release=60]", kazanc(ses)));
    }
    v.join(",")
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn zincirler() {
        assert_eq!(zincir(false, "stereo", 100.0), "");
        let g = zincir(true, "stereo", 80.0);
        assert!(g.starts_with("@gece:lavfi=[highpass") && !g.contains("pan=") && !g.contains("@guc"));
        assert!(zincir(true, "5.1(side)", 100.0).contains("FL<FL+1.4FC+0.5SL|FR<FR+1.4FC+0.5SR"));
        assert!(zincir(true, "5.1", 100.0).contains("+0.5BL"));
        assert!(zincir(true, "3.0", 100.0).contains("FL<FL+1.4FC|"));
        let u = zincir(true, "", 150.0);
        assert!(u.contains(",@guc:lavfi=[volume=volume=3.375"));
    }

    #[test]
    fn egri() {
        assert!((kazanc(100.0) - 1.0).abs() < 1e-9 && kazanc(50.0) < 0.2);
    }
}
