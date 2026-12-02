//! Sonido de Android. El servidor de ZYKRO lo pone en un anillo de memoria compartida («ASHM»):
//!
//! - `audio.sock` manda un byte 0xFC con el fd del anillo (un memfd) y luego 20 bytes en
//!   big-endian: «ASHM», frecuencia, canales, bytes por cuadro y tamaño del anillo.
//! - En el memfd, la cabecera (little-endian, 1024 bytes) tiene los mismos datos y, en 0x1c, un
//!   contador que sube de 2 en 2 por bloque (impar mientras escribe). En 0x40 hay 32 entradas de
//!   16 bytes {contador, desplazamiento, largo, 0}: la del bloque `n` está en 0x40 + (n & 0x3e) * 8.
//! - Los datos (PCM s16 intercalado) empiezan en 0x400 y dan la vuelta al llegar al final.
//!
//! Se reproduce con un flujo de PulseAudio (pipewire-pulse). Detalles en
//! servidor/src/com/zykro/servidor/Audio.java.

use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use libpulse_binding::def::BufferAttr;
use libpulse_binding::error::PAErr;
use libpulse_binding::sample::{Format as SampleFormat, Spec};
use libpulse_binding::stream::Direction;
use libpulse_binding::time::MicroSeconds;
use libpulse_simple_binding::Simple;
use memmap2::{Mmap, MmapOptions};
use nix::errno::Errno;
use nix::sys::socket::{connect, recvmsg, socket, AddressFamily, ControlMessageOwned, MsgFlags, SockFlag, SockType, UnixAddr};

const SOCKET: &str = "/tmp/zykro-android/audio.sock";
const PRIMARIO: &str = "/tmp/zykro-android/audio-primario.sock";
const CABECERA: usize = 0x400;
const ENTRADAS: usize = 0x40;
/// Sonido guardado en el servidor: lo justo para no cortarse.
const BUFER_MS: u32 = 60;
/// Si el retraso total pasa de esto, se tiran bloques.
const RETRASO_MAX_MS: u64 = 120;

/// Salida de sonido elegida en Configuración › Dispositivos (`None` = la del sistema).
static SALIDA: Mutex<Option<String>> = Mutex::new(None);
/// Cambió la salida: hay que volver a abrirla.
static CAMBIO: AtomicBool = AtomicBool::new(false);
/// Sin sonido (atajo de silenciar, o ZYKRO oculto con su atajo).
static SILENCIO: AtomicBool = AtomicBool::new(false);

/// Usa otra salida de sonido (el nombre de PipeWire o PulseAudio); `None` = la del sistema.
pub fn usar_salida(salida: Option<String>) {
    let mut actual = SALIDA.lock().unwrap();
    if *actual != salida {
        *actual = salida;
        CAMBIO.store(true, Ordering::Relaxed);
    }
}

pub fn silenciar(silencio: bool) {
    SILENCIO.store(silencio, Ordering::Relaxed);
}

pub fn silenciado() -> bool {
    SILENCIO.load(Ordering::Relaxed)
}

/// Las salidas de sonido de la laptop: nombre interno y descripción.
pub fn salidas() -> Vec<(String, String)> {
    let salida = Command::new("pactl").args(["-f", "json", "list", "sinks"]).output();
    let lista = salida.ok().and_then(|s| serde_json::from_slice::<serde_json::Value>(&s.stdout).ok());
    lista
        .as_ref()
        .and_then(|l| l.as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s["name"].as_str()?.to_string(), s["description"].as_str().unwrap_or("").to_string())))
        .collect()
}

struct Formato {
    frecuencia: u32,
    canales: u32,
}

pub fn iniciar() {
    thread::Builder::new().name("zykro-audio-primario".into()).spawn(|| {
        if let Err(e) = servir_primario() {
            eprintln!("[audio] No se pudo abrir la salida primaria de Android: {e}");
        }
    }).expect("no se pudo crear el hilo de salida primaria");
    // La captura REMOTE_SUBMIX entrega el sonido en bloques de 21 ms: los juegos que llevan su ritmo
    // por el sonido (emuladores de consolas) bajaban a 47 FPS. Sin ella, todo sale por la salida
    // primaria (bloques de 10 ms). Queda a mano para comparar.
    if std::env::var_os("ZYKRO_AUDIO_SUBMIX").is_none() {
        return;
    }
    thread::Builder::new()
        .name("zykro-audio".into())
        .spawn(|| {
            let mut ultimo_reinicio: Option<Instant> = None;
            loop {
                match sesion(&mut ultimo_reinicio) {
                    Ok(()) => {}
                    // Mientras Android arranca, el socket existe pero nadie escucha todavía.
                    Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {}
                    Err(e) => eprintln!("[audio] {e}"),
                }
                thread::sleep(Duration::from_secs(1));
            }
        })
        .expect("no se pudo crear el hilo de audio");
}

/// El sonido de Android: el HAL manda por esta conexión lo que sale por la salida primaria.
fn servir_primario() -> io::Result<()> {
    let ruta = Path::new(PRIMARIO);
    std::fs::create_dir_all(ruta.parent().unwrap())?;
    match std::fs::remove_file(ruta) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let servidor = UnixListener::bind(ruta)?;
    std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o666))?;
    for cliente in servidor.incoming() {
        let cliente = cliente?;
        if !crate::microfono::viene_de(&cliente, crate::microfono::AUDIO_ANDROID) {
            eprintln!("[audio] Salida primaria: conexión rechazada, no es el audio de Android");
            continue;
        }
        thread::Builder::new().name("zykro-audio-voz".into()).spawn(move || {
            if let Err(e) = recibir_primario(cliente) {
                if !matches!(e.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
                {
                    eprintln!("[audio] Salida primaria: {e}");
                }
            }
        })?;
    }
    Ok(())
}

fn recibir_primario(mut cliente: UnixStream) -> io::Result<()> {
    cliente.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut saludo = [0u8; 12];
    cliente.read_exact(&mut saludo)?;
    let frecuencia = u32::from_be_bytes(saludo[4..8].try_into().unwrap());
    let canales = u32::from_be_bytes(saludo[8..12].try_into().unwrap());
    if &saludo[..4] != b"ZOUT" || !(8000..=96000).contains(&frecuencia) || !(1..=2).contains(&canales) {
        return Err(io::Error::other("Formato de la salida primaria inválido"));
    }
    let formato = Formato { frecuencia, canales };
    let mut dispositivo = SALIDA.lock().unwrap().clone();
    let mut salida = abrir_salida(&formato).map_err(io::Error::other)?;
    let mut bloque = Vec::new();
    // Cada 10 s, si hubo cortes, se anota en el registro cuánto sonido llegó.
    let (mut desde, mut cuadros, mut tirados, mut hueco, mut antes) = (Instant::now(), 0u64, 0u32, Duration::ZERO, Instant::now());
    loop {
        let mut cantidad = [0u8; 4];
        cliente.read_exact(&mut cantidad)?;
        let bytes = u32::from_be_bytes(cantidad) as usize;
        if bytes == 0 || bytes > 65536 || bytes % (canales as usize * 2) != 0 {
            return Err(io::Error::other("Bloque de salida primaria inválido"));
        }
        bloque.resize(bytes, 0);
        cliente.read_exact(&mut bloque)?;
        hueco = hueco.max(antes.elapsed());
        antes = Instant::now();
        cuadros += (bytes / (canales as usize * 2)) as u64;
        if desde.elapsed() >= Duration::from_secs(10) {
            if tirados > 0 || hueco > Duration::from_millis(BUFER_MS.into()) {
                eprintln!(
                    "[audio] {:.2} s de sonido en {:.2} s, {tirados} bloques tirados, hueco máx. {} ms",
                    cuadros as f64 / frecuencia as f64,
                    desde.elapsed().as_secs_f64(),
                    hueco.as_millis()
                );
            }
            (desde, cuadros, tirados, hueco) = (Instant::now(), 0, 0, Duration::ZERO);
        }
        let actual = SALIDA.lock().unwrap().clone();
        if actual != dispositivo {
            salida = abrir_salida(&formato).map_err(io::Error::other)?;
            dispositivo = actual;
        }
        if SILENCIO.load(Ordering::Relaxed) || salida.get_latency().is_ok_and(|l| l.0 > RETRASO_MAX_MS * 1000) {
            tirados += 1;
            continue;
        }
        salida.write(&bloque).map_err(io::Error::other)?;
    }
}

/// Una conexión: dura hasta que se cierra el socket (Android se apaga o se reinicia el servidor).
fn sesion(ultimo_reinicio: &mut Option<Instant>) -> io::Result<()> {
    while !Path::new(SOCKET).exists() {
        thread::sleep(Duration::from_millis(500));
    }
    // Si el servidor no acepta o no saluda, está trabado: se reinicia, como mucho una vez por minuto.
    let saludado = conectar().and_then(|socket| {
        socket.set_read_timeout(Some(Duration::from_secs(4)))?;
        saludo(&socket).map(|(anillo, formato)| (socket, anillo, formato))
    });
    let (socket, anillo, formato) = match saludado {
        Ok(r) => r,
        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
            if ultimo_reinicio.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                *ultimo_reinicio = Some(Instant::now());
                crate::android::reiniciar_servidor();
                return Err(io::Error::other("el servidor de audio no contestaba: se reinició"));
            }
            return Err(e);
        }
        Err(e) => return Err(e),
    };
    socket.set_nonblocking(true)?;
    let mut salida: Option<Simple> = None;
    let mut reintentar = Instant::now();
    let mut leido = contador(&anillo) & !1;
    let mut bloque = Vec::new();
    loop {
        // ¿Se cerró el socket? (se apagó Android o se reinició el servidor)
        let mut b = [0u8; 64];
        if let Ok(0) = io::Read::read(&mut &socket, &mut b) {
            return Ok(());
        }
        // Sin salida de sonido se sigue leyendo (y tirando) el anillo: si se cerrara el socket, el
        // servidor se quedaría esperando a un cliente muerto.
        if CAMBIO.swap(false, Ordering::Relaxed) {
            salida = None;
            reintentar = Instant::now();
        }
        if salida.is_none() && Instant::now() >= reintentar {
            match abrir_salida(&formato) {
                Ok(s) => salida = Some(s),
                Err(e) => {
                    eprintln!("[audio] no se pudo abrir la salida de sonido: {e}");
                    reintentar = Instant::now() + Duration::from_secs(5);
                }
            }
        }
        let actual = contador(&anillo) & !1;
        if actual.wrapping_sub(leido) > 60 {
            // Muy atrasados (o el contador volvió a empezar): seguir desde el bloque más nuevo.
            leido = actual;
        }
        while leido != actual {
            let siguiente = leido.wrapping_add(2);
            if !copiar_bloque(&anillo, siguiente, &mut bloque) {
                leido = actual;
                break;
            }
            leido = siguiente;
            let Some(s) = &salida else { continue };
            if SILENCIO.load(Ordering::Relaxed) {
                continue;
            }
            // Los relojes de Android y de la tarjeta de sonido no van exactos: si el sonido se va
            // acumulando, se tira un bloque para que no se retrase.
            if s.get_latency().is_ok_and(|l| l.0 > RETRASO_MAX_MS * 1000) {
                continue;
            }
            if let Err(e) = s.write(&bloque) {
                eprintln!("[audio] se perdió la salida de sonido: {e}");
                salida = None;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Flujo de PulseAudio (PipeWire): el servidor guarda unos milisegundos de sonido para que los
/// tirones de Android no se oigan como cortes.
fn abrir_salida(f: &Formato) -> Result<Simple, PAErr> {
    let spec = Spec { format: SampleFormat::S16le, rate: f.frecuencia, channels: f.canales as u8 };
    let ms = |n: u32| spec.usec_to_bytes(MicroSeconds(n as u64 * 1000)) as u32;
    let atributos = BufferAttr { maxlength: u32::MAX, tlength: ms(BUFER_MS), prebuf: ms(BUFER_MS * 2 / 3), minreq: ms(10), fragsize: u32::MAX };
    let dispositivo = SALIDA.lock().unwrap().clone();
    Simple::new(None, "ZYKRO", Direction::Playback, dispositivo.as_deref(), "Android", &spec, None, Some(&atributos))
}

/// Conecta sin quedarse colgado: si el servidor no acepta (cola llena), connect() bloquearía para siempre.
fn conectar() -> io::Result<UnixStream> {
    let direccion = UnixAddr::new(SOCKET).map_err(io::Error::from)?;
    let inicio = Instant::now();
    loop {
        let fd = socket(AddressFamily::Unix, SockType::Stream, SockFlag::SOCK_NONBLOCK | SockFlag::SOCK_CLOEXEC, None)
            .map_err(io::Error::from)?;
        match connect(fd.as_raw_fd(), &direccion) {
            Ok(()) => {
                let socket = UnixStream::from(fd);
                socket.set_nonblocking(false)?;
                return Ok(socket);
            }
            Err(Errno::EAGAIN) if inicio.elapsed() < Duration::from_secs(4) => thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(io::Error::from(e)),
        }
    }
}

fn saludo(socket: &UnixStream) -> io::Result<(Mmap, Formato)> {
    let mut primero = [0u8; 1];
    let (n, fd) = recibir_fd(socket.as_raw_fd(), &mut primero)?;
    if n != 1 || primero[0] != 0xFC {
        return Err(io::Error::other(format!("el servidor no usa el anillo de audio ({:02x})", primero[0])));
    }
    let fd = fd.ok_or_else(|| io::Error::other("el saludo de audio no trajo el fd"))?;
    let mut meta = [0u8; 20];
    io::Read::read_exact(&mut &*socket, &mut meta)?;
    let be = |i: usize| u32::from_be_bytes(meta[i..i + 4].try_into().unwrap());
    if &meta[..4] != b"ASHM" || be(16) as usize <= CABECERA {
        return Err(io::Error::other("cabecera de audio inválida"));
    }
    let formato = Formato { frecuencia: be(4).max(1), canales: be(8).clamp(1, 2) };
    let archivo = std::fs::File::from(fd);
    let anillo = unsafe { MmapOptions::new().len(be(16) as usize).map(&archivo)? };
    Ok((anillo, formato))
}

fn recibir_fd(socket: RawFd, buf: &mut [u8]) -> io::Result<(usize, Option<OwnedFd>)> {
    let mut iov = [io::IoSliceMut::new(buf)];
    let mut espacio = nix::cmsg_space!([RawFd; 2]);
    let msg = recvmsg::<()>(socket, &mut iov, Some(&mut espacio), MsgFlags::MSG_CMSG_CLOEXEC).map_err(io::Error::from)?;
    let mut fd = None;
    for c in msg.cmsgs().map_err(io::Error::from)? {
        if let ControlMessageOwned::ScmRights(v) = c {
            fd = v.first().map(|&f| unsafe { OwnedFd::from_raw_fd(f) });
        }
    }
    Ok((msg.bytes, fd))
}

fn u32_en(anillo: &Mmap, i: usize) -> u32 {
    // El servidor escribe mientras se lee: lectura volátil para no quedarse con un valor viejo.
    unsafe { std::ptr::read_volatile(anillo.as_ptr().add(i) as *const u32) }.to_le()
}

fn contador(anillo: &Mmap) -> u32 {
    u32_en(anillo, 0x1c)
}

/// Copia el bloque `n` a `destino`. Falso si ya se sobrescribió (la entrada es de otro bloque).
fn copiar_bloque(anillo: &Mmap, n: u32, destino: &mut Vec<u8>) -> bool {
    let capacidad = u32_en(anillo, 0x10) as usize;
    let entrada = ENTRADAS + ((n & 0x3e) as usize) * 8;
    if u32_en(anillo, entrada) != n || capacidad == 0 || CABECERA + capacidad > anillo.len() {
        return false;
    }
    let (inicio, largo) = (u32_en(anillo, entrada + 4) as usize % capacidad, (u32_en(anillo, entrada + 8) as usize).min(capacidad));
    let datos = &anillo[CABECERA..CABECERA + capacidad];
    destino.clear();
    let primera = largo.min(capacidad - inicio);
    destino.extend_from_slice(&datos[inicio..inicio + primera]);
    destino.extend_from_slice(&datos[..largo - primera]);
    // Si el servidor reescribió el bloque mientras se copiaba, se descarta.
    u32_en(anillo, entrada) == n
}
