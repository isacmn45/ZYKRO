#!/bin/sh
# Quita ZYKRO de esta computadora. Lo usa el botón «Desinstalar ZYKRO» de Configuración, y también se
# puede correr a mano.
#   ./desinstalar.sh                 -> conserva las apps, partidas y ajustes (para reinstalar)
#   ./desinstalar.sh --borrar-datos  -> borra también todo eso (no se puede deshacer)
#   --si            -> no preguntar (ya se confirmó)
#   --esperar PID   -> primero esperar a que ZYKRO se cierre
#
# No quita Docker ni otros paquetes, ni saca a nadie de sus grupos: pueden usarlos otros programas.
# Las capturas guardadas en Imágenes se quedan.
set -eu

CONTENEDOR=zykro-android
VOLUMEN=zykro-android13-datos
BORRAR=0
SI=0
ESPERAR=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --borrar-datos) BORRAR=1 ;;
        --si) SI=1 ;;
        --esperar) ESPERAR=$2; shift ;;
        *) echo "Opción desconocida: $1"; exit 2 ;;
    esac
    shift
done

# Todo se borra bajo la carpeta del usuario: sin una ruta completa y propia no se toca nada.
case "${HOME:-}" in
    /|'') echo 'No se pudo saber cuál es tu carpeta de usuario.'; exit 1 ;;
    /*) ;;
    *) echo 'No se pudo saber cuál es tu carpeta de usuario.'; exit 1 ;;
esac
[ "$(id -u)" != 0 ] || { echo 'Córrelo con tu usuario, sin sudo.'; exit 1; }
ruta() { case "${1:-}" in /?*) printf '%s' "$1" ;; *) printf '%s' "$2" ;; esac; }
DATOS=$(ruta "${XDG_DATA_HOME:-}" "$HOME/.local/share")
CONFIG=$(ruta "${XDG_CONFIG_HOME:-}" "$HOME/.config")
CACHE=$(ruta "${XDG_CACHE_HOME:-}" "$HOME/.cache")

avisar() {
    echo "$1"
    command -v notify-send >/dev/null 2>&1 && notify-send -a ZYKRO 'ZYKRO' "$1" >/dev/null 2>&1 || true
}

if [ "$SI" = 0 ]; then
    if [ "$BORRAR" = 1 ]; then
        echo 'Se quitará ZYKRO y TODAS sus apps, partidas y ajustes. No se puede deshacer.'
    else
        echo 'Se quitará ZYKRO. Tus apps, partidas y ajustes se conservan.'
    fi
    printf '¿Continuar? Escribe «si»: '
    read -r respuesta || respuesta=
    [ "$respuesta" = si ] || { echo 'No se cambió nada.'; exit 0; }
fi

if [ -n "$ESPERAR" ]; then
    intentos=0
    while kill -0 "$ESPERAR" 2>/dev/null && [ "$intentos" -lt 150 ]; do
        sleep 0.2
        intentos=$((intentos + 1))
    done
fi

# Primero lo del sistema, que pide contraseña: si se cancela, no se borra nada. Son rutas fijas.
SISTEMA='systemctl disable zykro-binderfs.service 2>/dev/null
rm -f /etc/systemd/system/zykro-binderfs.service /etc/udev/rules.d/70-zykro-input.rules /etc/udev/rules.d/70-zykro-gpu.rules /etc/modules-load.d/zykro.conf /etc/modules-load.d/zykro-binder.conf || exit 1
systemctl daemon-reload
udevadm control --reload-rules
exit 0'
if command -v pkexec >/dev/null 2>&1; then
    pkexec /bin/sh -c "$SISTEMA" || { avisar 'No se desinstaló: faltó la contraseña. No se cambió nada.'; exit 3; }
else
    sudo /bin/sh -c "$SISTEMA" || { avisar 'No se desinstaló: faltó la contraseña. No se cambió nada.'; exit 3; }
fi

FALLOS=
if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    docker rm -f "$CONTENEDOR" >/dev/null 2>&1 || true
    docker rmi zykro-android:13 redroid/redroid:13.0.0-latest >/dev/null 2>&1 || true
    if [ "$BORRAR" = 1 ] && docker volume inspect "$VOLUMEN" >/dev/null 2>&1; then
        docker volume rm "$VOLUMEN" >/dev/null 2>&1 || FALLOS='los datos de Android'
    fi
else
    FALLOS='Android (Docker no respondió)'
fi

rm -f "$HOME/.local/bin/zykro" "$HOME/.local/bin/teclado-android" \
    "$DATOS/applications/zykro.desktop" "$DATOS/icons/hicolor/scalable/apps/zykro.svg"
rm -f "$DATOS/applications"/zykro-app-*.desktop
rm -rf "$HOME/.local/lib/zykro" "$DATOS/zykro" "$CACHE/zykro"
if [ "$BORRAR" = 1 ]; then
    rm -rf "$CONFIG/zykro"
fi
update-desktop-database "$DATOS/applications" >/dev/null 2>&1 || true
command -v kbuildsycoca6 >/dev/null 2>&1 && kbuildsycoca6 >/dev/null 2>&1 || true

if [ -n "$FALLOS" ]; then
    avisar "ZYKRO se desinstaló, pero no se pudo quitar: $FALLOS."
    exit 4
fi
if [ "$BORRAR" = 1 ]; then
    avisar 'ZYKRO y sus datos se desinstalaron.'
else
    avisar 'ZYKRO se desinstaló. Tus apps y partidas siguen guardadas por si lo vuelves a instalar.'
fi
