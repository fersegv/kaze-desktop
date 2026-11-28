#!/usr/bin/env bash
# Compila todo Kaze (compositor + shell + apps) y lo arranca.
#
#   ./kaze.sh            → versión optimizada (rápida; la primera vez tarda unos minutos)
#   ./kaze.sh --debug    → versión de depuración (compila antes, va más lenta)
#   ./kaze.sh --compilar → solo compila (para probar luego la sesión real desde el login)
#
# Dentro de una ventana de tu escritorio: así. Como escritorio de verdad: cierra
# sesión y elige "Kaze" en la pantalla de inicio de sesión (necesita Kaze OS al día).
set -e
cd "$(dirname "$0")"

perfil="release"
solo_compilar=0
resto=()
for arg in "$@"; do
  case "$arg" in
    --debug) perfil="debug" ;;
    --compilar) solo_compilar=1 ;;
    *) resto+=("$arg") ;;
  esac
done

# Librerías del sistema que necesita la sesión real (tarjeta gráfica, teclado, ratón).
# En la caja de desarrollo se instalan solas la primera vez.
faltan=()
for modulo in libudev libinput libseat gbm libdrm; do
  pkg-config --exists "$modulo" 2>/dev/null || faltan+=("$modulo")
done
if [ ${#faltan[@]} -gt 0 ]; then
  echo "Kaze: faltan librerías de desarrollo: ${faltan[*]}"
  paquetes="systemd-devel libinput-devel libseat-devel mesa-libgbm-devel libdrm-devel"
  if [ -e /run/.toolboxenv ] || [ -e /run/.containerenv ]; then
    echo "Kaze: las instalo en la caja (sudo dnf install $paquetes)…"
    sudo dnf install -y $paquetes
  else
    echo "Instálalas con: sudo dnf install $paquetes"
    exit 1
  fi
fi

if [ "$perfil" = "release" ]; then
  cargo build --release
else
  cargo build
fi

[ "$solo_compilar" = 1 ] && exit 0
exec "./target/$perfil/kaze-compositor" "${resto[@]}"
