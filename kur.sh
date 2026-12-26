#!/usr/bin/env bash
# Curtain'i bu kullanıcı için kurar (sudo gerekmez).
#   ./kur.sh               derler, kurar
#   ./kur.sh --varsayilan  ayrıca video dosyalarının varsayılan uygulaması yapar
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

KIMLIK=io.github.oktayyavuz.curtain
VERI="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN="${CURTAIN_BIN:-$HOME/.local/bin}"
DURUM="${XDG_STATE_HOME:-$HOME/.local/state}/curtain"
AYAR="${XDG_CONFIG_HOME:-$HOME/.config}"
varsayilan=0
for a in "$@"; do
  case "$a" in
    --varsayilan) varsayilan=1 ;;
    -h|--yardim) sed -n '2,4s/^# \{0,1\}//p' "$0"; exit 0 ;;
    *) echo "Bilinmeyen seçenek: $a" >&2; exit 2 ;;
  esac
done

[ -x hazir/curtain ] || command -v cargo >/dev/null || { echo "Rust gerekli: sudo pacman -S rust" >&2; exit 1; }
{ [ -e /usr/lib/libmpv.so.2 ] || pkg-config --exists mpv 2>/dev/null; } || { echo "libmpv gerekli: sudo pacman -S mpv" >&2; exit 1; }

if [ -x hazir/curtain ]; then
IKILI=hazir/curtain   # yayın paketiyle derlenmiş gelir
else
echo "Derleniyor (ilk seferde birkaç dakika sürer)…"
# Derleme 1,5 GB tutar: geçici klasörde yapılır, betik nasıl biterse bitsin silinir.
# Kendi CARGO_TARGET_DIR'in varsa o kullanılır, dokunulmaz.
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
  ONBELLEK="${XDG_CACHE_HOME:-$HOME/.cache}"
  mkdir -p "$ONBELLEK"
  CARGO_TARGET_DIR="$(mktemp -d "$ONBELLEK/curtain-derleme.XXXXXX")"
  export CARGO_TARGET_DIR
  gecici="$CARGO_TARGET_DIR"
  trap 'rm -rf "$gecici"' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM HUP
fi
cargo build --release --locked
IKILI="$CARGO_TARGET_DIR/release/curtain"
fi

install -Dm755 "$IKILI" "$BIN/.curtain.yeni"
mv -f "$BIN/.curtain.yeni" "$BIN/curtain"   # açık pencere varken de güncellenebilsin
install -Dm644 paket/curtain.svg "$VERI/icons/hicolor/scalable/apps/$KIMLIK.svg"
mkdir -p "$VERI/applications"
# Menü, PATH'te ~/.local/bin olmasa da programı bulsun
# xdg-mime tırnaklı yolu tanımaz; tırnak yalnız yolda boşluk varsa konur.
EXEC="$BIN/curtain"; case "$EXEC" in *[[:space:]]*) EXEC="\"$EXEC\"" ;; esac
sed "s|^Exec=curtain|Exec=$EXEC|; s|^TryExec=curtain|TryExec=$BIN/curtain|" \
  "paket/$KIMLIK.desktop" > "$VERI/applications/$KIMLIK.desktop"

yenile() {
  command -v update-desktop-database >/dev/null && update-desktop-database -q "$VERI/applications" || true
  command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true
  # Açık Plasma simge listesini bellekte tutar; haber verilmezse yeni logo boş sayfa görünür.
  command -v dbus-send >/dev/null && dbus-send --session --type=signal /KIconLoader org.kde.KIconLoader.iconChanged int32:0 2>/dev/null || true
}
yenile

if [ "$varsayilan" = 1 ]; then
  # kaldir.sh geri koyabilsin diye önceki seçimler saklanır
  mkdir -p "$DURUM" "$AYAR"
  touch "$DURUM/onceki-varsayilanlar"
  IFS=';' read -ra turler <<< "$(sed -n 's/^MimeType=//p' "paket/$KIMLIK.desktop")"
  secilen=()
  for t in "${turler[@]}"; do
    case "$t" in video/*|application/x-matroska|application/vnd.ms-asf|application/vnd.rn-realmedia) ;; *) continue ;; esac
    eski="$(awk -F= -v t="$t" '/^\[/{b=($0=="[Default Applications]")} b && $1==t {print $2; exit}' "$AYAR/mimeapps.list" 2>/dev/null || true)"
    if [ "${eski%;}" != "$KIMLIK.desktop" ] && ! grep -qF "$t=" "$DURUM/onceki-varsayilanlar"; then
      echo "$t=$eski" >> "$DURUM/onceki-varsayilanlar"
    fi
    secilen+=("$t")
  done
  # bazı sistemlerde xdg-mime qtpaths'i bulamayıp uyarı basar, yine de yazar
  xdg-mime default "$KIMLIK.desktop" "${secilen[@]}" 2>/dev/null
  yenile
  echo "Video dosyaları artık Curtain ile açılır."
else
  echo "Varsayılan yapmak için: ./kur.sh --varsayilan"
fi

echo "Kuruldu: $BIN/curtain"
case ":$PATH:" in *":$BIN:"*) ;; *) echo "Not: $BIN PATH'te değil; terminalden tam yolla çalıştır." ;; esac
