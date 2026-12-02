//! Registro opcional de lo que ZYKRO le manda a Android, para encontrar fallos de los controles.
//! Se enciende creando el archivo `~/.cache/zykro/registrar-toques` antes de abrir ZYKRO; escribe en
//! `~/.cache/zykro/toques.log` con la hora de `CLOCK_MONOTONIC` (la misma de `dumpsys` y evdev):
//! `T acción dedo x y` (toques; los movimientos, cada 40 ms por dedo), `K tecla 1|0` (teclas y
//! botones), `A 1|0` (puntería), `F 1|0` (disparo) y `P 1|0` (pausa por un menú del juego).

use std::collections::HashMap;
use std::fmt::Arguments;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static SALIDA: OnceLock<Option<Mutex<BufWriter<File>>>> = OnceLock::new();
static MOVIMIENTOS: Mutex<Option<HashMap<u64, Instant>>> = Mutex::new(None);

pub fn iniciar() {
    SALIDA.get_or_init(|| {
        let carpeta = PathBuf::from(std::env::var_os("HOME")?).join(".cache/zykro");
        if !carpeta.join("registrar-toques").exists() {
            return None;
        }
        eprintln!("[diagnóstico] anotando los toques en {}", carpeta.join("toques.log").display());
        File::create(carpeta.join("toques.log")).ok().map(|f| Mutex::new(BufWriter::new(f)))
    });
}

pub fn activo() -> bool {
    matches!(SALIDA.get(), Some(Some(_)))
}

pub fn anotar(linea: Arguments) {
    let Some(Some(salida)) = SALIDA.get() else { return };
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `t` es válida para escribir y CLOCK_MONOTONIC existe siempre en Linux.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    let mut s = salida.lock().unwrap();
    let _ = writeln!(s, "{} {}", t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64, linea);
    let _ = s.flush();
}

/// Un movimiento de este dedo se anota como mucho cada 40 ms.
pub fn toca_anotar_movimiento(dedo: u64) -> bool {
    let ahora = Instant::now();
    let mut m = MOVIMIENTOS.lock().unwrap();
    let ultimos = m.get_or_insert_with(HashMap::new);
    match ultimos.get(&dedo) {
        Some(antes) if ahora.duration_since(*antes) < Duration::from_millis(40) => false,
        _ => {
            ultimos.insert(dedo, ahora);
            true
        }
    }
}
