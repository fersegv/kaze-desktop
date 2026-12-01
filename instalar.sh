#!/usr/bin/env bash
# Instala Kaze (ya compilado con `cargo build --release`) en un sistema.
# Lo usa la imagen de Kaze OS al compilarse:  ./instalar.sh /out   (por defecto, /)
#
# Copia los programas a /usr/bin y lo de `sistema/` tal cual (portales, la sesión
# de systemd, el explorador para abrir carpetas, iconos…).
set -euo pipefail
cd "$(dirname "$0")"

destino="${1:-/}"
compilado="${CARGO_TARGET_DIR:-target}/release"

for programa in kaze-compositor kaze-shell kaze-archivos kaze-portal; do
  install -Dm755 "$compilado/$programa" "$destino/usr/bin/$programa"
done

# Todo lo de sistema/ (archivos de texto e iconos: 644; programas de
# usr/libexec: 755; carpetas: 755)
(cd sistema && find . -type d) | while read -r carpeta; do
  install -d -m755 "$destino/$carpeta"
done
(cd sistema && find . -type f) | while read -r archivo; do
  case "$archivo" in
    ./usr/libexec/*) permisos=755 ;;
    *) permisos=644 ;;
  esac
  install -Dm"$permisos" "sistema/$archivo" "$destino/$archivo"
done

# Los punteros de Kaze también con sus nombres antiguos (left_ptr, hand2, xterm…),
# que es como los piden las apps de X11
punteros="$destino/usr/share/icons/Kaze"
if [ -f "$punteros/alias.txt" ]; then
  while read -r alias nombre; do
    [ -n "$alias" ] && [ -f "$punteros/cursors/$nombre" ] && ln -sf "$nombre" "$punteros/cursors/$alias"
  done <"$punteros/alias.txt"
fi

echo "Kaze instalado en $destino"
