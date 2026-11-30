//! Micrófono de la laptop hacia el Audio HAL de Android. Una conexión por entrada activa.
//! ZMIC + frecuencia u32 + canales u32 (big-endian), respuesta OKAY y luego peticiones
//! u32 de cantidad de bytes. Cada respuesta es PCM s16le. La captura termina al cerrar el socket.
//! Solo se atiende al Audio HAL: ninguna app de Android ni otro usuario de la laptop puede grabar.

use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use libpulse_binding::def::BufferAttr;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_binding::time::MicroSeconds;
use libpulse_simple_binding::Simple;
use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};

const SOCKET: &str = "/tmp/zykro-android/microfono.sock";
const BLOQUE_MAXIMO: usize = 65536;
/// Usuario `audioserver` de Android, con el que corre su Audio HAL. Docker no cambia los números de
/// usuario, así que Linux ve el mismo.
pub const AUDIO_ANDROID: u32 = 1041;

/// Quien está del otro lado de `cliente` es el usuario `uid` (lo dice el kernel).
pub fn viene_de(cliente: &UnixStream, uid: u32) -> bool {
    getsockopt(cliente, PeerCredentials).is_ok_and(|c| c.uid() == uid)
}

struct Configuracion {
    habilitado: bool,
    fuente: Option<String>,
    clientes: Vec<Arc<UnixStream>>,
}

static CONFIG: Mutex<Configuracion> = Mutex::new(Configuracion {
    habilitado: true,
    fuente: None,
    clientes: Vec::new(),
});

pub fn configurar(habilitado: bool, fuente: Option<String>) {
    let mut c = CONFIG.lock().unwrap();
    if c.habilitado == habilitado && c.fuente == fuente {
        return;
    }
    c.habilitado = habilitado;
    c.fuente = fuente;
    // Despierta las lecturas de las sesiones anteriores. Android reconecta con la fuente nueva.
    for cliente in &c.clientes {
        let _ = cliente.shutdown(std::net::Shutdown::Both);
    }
}

pub fn entradas() -> Vec<(String, String)> {
    let salida = std::process::Command::new("pactl").args(["-f", "json", "list", "sources"]).output();
    let lista = salida.ok().and_then(|s| serde_json::from_slice::<serde_json::Value>(&s.stdout).ok());
    lista.as_ref().and_then(|l| l.as_array()).into_iter().flatten()
        .filter(|s| s["properties"]["device.class"].as_str() != Some("monitor")
            && s["name"].as_str().is_some_and(|n| !n.ends_with(".monitor")))
        .filter_map(|s| Some((s["name"].as_str()?.to_string(), s["description"].as_str().unwrap_or("").to_string())))
        .collect()
}

pub fn iniciar() {
    thread::Builder::new().name("zykro-microfono".into()).spawn(|| {
        if let Err(error) = servir() {
            eprintln!("[micrófono] No se pudo abrir la entrada de Android: {error}");
        }
    }).expect("no se pudo crear el hilo del micrófono");
}

fn servir() -> io::Result<()> {
    let ruta = Path::new(SOCKET);
    std::fs::create_dir_all(ruta.parent().unwrap())?;
    match std::fs::remove_file(ruta) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let servidor = UnixListener::bind(ruta)?;
    // El HAL corre con el usuario de audio de Android, distinto del usuario de la laptop: el socket
    // queda abierto y se comprueba quién se conecta.
    std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o666))?;
    for cliente in servidor.incoming() {
        let cliente = Arc::new(cliente?);
        if !viene_de(&cliente, AUDIO_ANDROID) {
            eprintln!("[micrófono] Conexión rechazada: no es el audio de Android");
            continue;
        }
        cliente.set_read_timeout(Some(Duration::from_secs(1)))?;
        cliente.set_write_timeout(Some(Duration::from_millis(200)))?;
        let mut c = CONFIG.lock().unwrap();
        if !c.habilitado {
            continue;
        }
        let fuente = c.fuente.clone();
        c.clientes.push(cliente.clone());
        drop(c);
        thread::Builder::new().name("zykro-microfono-entrada".into()).spawn(move || {
            if let Err(e) = sesion(&cliente, fuente.as_deref()) {
                if !matches!(e.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset) {
                    eprintln!("[micrófono] {e}");
                }
            }
            let mut c = CONFIG.lock().unwrap();
            c.clientes.retain(|v| !Arc::ptr_eq(v, &cliente));
        })?;
    }
    Ok(())
}

fn sesion(cliente: &UnixStream, fuente: Option<&str>) -> io::Result<()> {
    let mut cliente = cliente;
    let mut saludo = [0u8; 12];
    cliente.read_exact(&mut saludo)?;
    let frecuencia = u32::from_be_bytes(saludo[4..8].try_into().unwrap());
    let canales = u32::from_be_bytes(saludo[8..12].try_into().unwrap());
    if &saludo[..4] != b"ZMIC" || !(8000..=96000).contains(&frecuencia) || !(1..=2).contains(&canales) {
        return Err(io::Error::other("Formato de entrada de Android inválido"));
    }
    let spec = Spec { format: Format::S16le, rate: frecuencia, channels: canales as u8 };
    let atributos = BufferAttr {
        maxlength: spec.usec_to_bytes(MicroSeconds(80000)) as u32,
        fragsize: spec.usec_to_bytes(MicroSeconds(10000)) as u32,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
    };
    let grabadora = Simple::new(None, "ZYKRO", Direction::Record, fuente, "Micrófono de Android", &spec, None, Some(&atributos))
        .map_err(|e| io::Error::other(format!("No se pudo abrir el micrófono de la laptop: {e}")))?;
    cliente.write_all(b"OKAY")?;
    let mut bloque = Vec::new();
    loop {
        let mut cantidad = [0u8; 4];
        cliente.read_exact(&mut cantidad)?;
        let bytes = u32::from_be_bytes(cantidad) as usize;
        if bytes == 0 || bytes > BLOQUE_MAXIMO || bytes % (canales as usize * 2) != 0 {
            return Err(io::Error::other("Tamaño de bloque de micrófono inválido"));
        }
        bloque.resize(bytes, 0);
        grabadora.read(&mut bloque).map_err(|e| io::Error::other(format!("Se perdió el micrófono de la laptop: {e}")))?;
        cliente.write_all(&bloque)?;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_acepta_al_usuario_pedido() {
        let (_uno, otro) = UnixStream::pair().unwrap();
        use std::os::unix::fs::MetadataExt;
        let yo = std::fs::metadata("/proc/self").unwrap().uid();
        assert!(viene_de(&otro, yo));
        assert!(!viene_de(&otro, yo + 1));
    }
}
