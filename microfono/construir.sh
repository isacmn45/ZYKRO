#!/bin/sh
# El HAL se distribuye compilado, igual que el servidor Java. Solo se recompila
# al editar audio.c. Requiere GCC con multilib y Docker. Se enlaza con Bionic de la imagen.
set -eu
cd "$(dirname "$0")"
TMP_MIC=$(mktemp -d)
CONTENEDOR_MIC=$(docker create zykro-android:13)
trap 'docker rm "$CONTENEDOR_MIC" >/dev/null; rm -rf "$TMP_MIC"' EXIT
for bits in 32 64; do
    if [ "$bits" = 64 ]; then
        lib=lib64
        nombre=audio.primary.zykro.so
    else
        lib=lib
        nombre=audio.primary.zykro32.so
    fi
    docker cp "$CONTENEDOR_MIC:/system/$lib/bootstrap/libc.so" "$TMP_MIC/libc.so"
    docker cp "$CONTENEDOR_MIC:/system/$lib/bootstrap/libdl.so" "$TMP_MIC/libdl.so"
    ${CC:-cc} -m"$bits" -std=c11 -D_GNU_SOURCE -U_FORTIFY_SOURCE -O2 -Wall -Wextra -Werror -fPIC \
    -fno-stack-protector -fvisibility=hidden -nostdlib -shared \
    -Wl,-soname,audio.primary.default.so -Wl,-z,defs -Wl,-z,relro,-z,now \
    -o "$nombre" audio.c -L"$TMP_MIC" -l:libc.so -l:libdl.so
done
