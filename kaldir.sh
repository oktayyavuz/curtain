#!/usr/bin/env bash
# Curtain'i kaldırır.
#   ./kaldir.sh          program, menü girdisi, simge, küçük görseller
#   ./kaldir.sh --hepsi  ayarlar ve izleme geçmişi de silinir
set -euo pipefail

KIMLIK=io.github.oktayyavuz.curtain
VERI="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN="${CURTAIN_BIN:-$HOME/.local/bin}"
DURUM="${XDG_STATE_HOME:-$HOME/.local/state}/curtain"
AYAR="${XDG_CONFIG_HOME:-$HOME/.config}"
ONBELLEK="${XDG_CACHE_HOME:-$HOME/.cache}"

# Varsayılan yapılmışsa önceki uygulamalar geri konur
if [ -f "$DURUM/onceki-varsayilanlar" ]; then
  LISTE="$AYAR/mimeapps.list"
  if [ -f "$LISTE" ]; then
    # Yalnız hâlâ Curtain'e bağlı satırlar değişir: eskisi varsa o yazılır, yoksa satır silinir
    yeni="$(mktemp "$LISTE.XXXXXX")"
    awk -v k="$KIMLIK.desktop" '
      NR==FNR { i=index($0,"="); eski[substr($0,1,i-1)]=substr($0,i+1); next }
      /^\[/ { b=($0=="[Default Applications]") }
      { i=index($0,"="); t=substr($0,1,i-1); d=substr($0,i+1); sub(/;$/,"",d) }
      b && i && d==k && (t in eski) { if (eski[t]!="") print t "=" eski[t]; next }
      { print }' "$DURUM/onceki-varsayilanlar" "$LISTE" > "$yeni"
    cat "$yeni" > "$LISTE" && rm -f "$yeni"
  fi
  rm -f "$DURUM/onceki-varsayilanlar"
fi

rm -f "$BIN/curtain" "$VERI/applications/$KIMLIK.desktop" "$VERI/icons/hicolor/scalable/apps/$KIMLIK.svg"
rm -rf "$ONBELLEK/curtain" "$ONBELLEK/curtain-derleme" "$ONBELLEK"/curtain-derleme.??????
command -v update-desktop-database >/dev/null && update-desktop-database -q "$VERI/applications" 2>/dev/null || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

if [ "${1:-}" = "--hepsi" ]; then
  rm -rf "$DURUM" "$AYAR/curtain"
  echo "Curtain, ayarları ve geçmişiyle kaldırıldı."
else
  echo "Curtain kaldırıldı. Ayarlar ve geçmiş duruyor; onlar için: ./kaldir.sh --hepsi"
fi
