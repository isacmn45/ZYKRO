//! Pantalla táctil virtual para Android, como la de BlueStacks: los toques llegan a Android por un
//! dispositivo de entrada (uinput) en vez de inyectarse como eventos.
//!
//! Por qué: con toques inyectados, un dedo que sale de la pantalla (subir la mira disparando lo saca
//! miles de píxeles por arriba) hace que Free Fire deje de mover la cámara. Por una pantalla táctil,
//! Android lo sigue tratando como un dedo más y la cámara sigue (probado el 9 de diciembre de 2026 con
//! un dedo a 1500 px por encima de la pantalla).
//!
//! Android 13 no recorta un dedo que sale de la pantalla (medido el 14 de diciembre: dentro de
//! Android quedó en y = −582), igual que el Android de BlueStacks.
//!
//! La pantalla se crea en el kernel de la laptop, así que el escritorio también la vería: la regla de
//! udev del instalador (`70-zykro-input.rules`) le dice a libinput que la ignore. Sin esa regla no se
//! usa, para no tocar el escritorio. Solo sirve con Android en horizontal y con la resolución con la
//! que se creó; en otro caso los toques vuelven a inyectarse.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;

use crate::control::{BAJAR, MOVER, SOLTAR};

pub const NOMBRE: &str = "ZYKRO Pantalla Tactil";
const REGLA: &str = "/etc/udev/rules.d/70-zykro-input.rules";
const DEDOS: usize = 10;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const BTN_TOUCH: u16 = 0x14a;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const INPUT_PROP_DIRECT: u16 = 0x01;
const BUS_VIRTUAL: u16 = 0x06;

const fn ioc(direccion: u64, numero: u8, tamano: usize) -> u64 {
    (direccion << 30) | ((tamano as u64) << 16) | ((b'U' as u64) << 8) | numero as u64
}
const UI_DEV_CREATE: u64 = ioc(0, 1, 0);
const UI_DEV_DESTROY: u64 = ioc(0, 2, 0);
const UI_DEV_SETUP: u64 = ioc(1, 3, 92);
const UI_ABS_SETUP: u64 = ioc(1, 4, 28);
const UI_SET_EVBIT: u64 = ioc(1, 100, 4);
const UI_SET_KEYBIT: u64 = ioc(1, 101, 4);
const UI_SET_ABSBIT: u64 = ioc(1, 103, 4);
const UI_SET_PROPBIT: u64 = ioc(1, 110, 4);

#[repr(C)]
#[derive(Default)]
struct InfoEje {
    valor: i32,
    minimo: i32,
    maximo: i32,
    ruido: i32,
    plano: i32,
    resolucion: i32,
}

#[repr(C)]
struct ConfEje {
    codigo: u16,
    _relleno: u16,
    info: InfoEje,
}

#[repr(C)]
struct Configuracion {
    bus: u16,
    fabricante: u16,
    producto: u16,
    version: u16,
    nombre: [u8; 80],
    efectos_max: u32,
}

#[repr(C)]
struct Evento {
    segundos: i64,
    microsegundos: i64,
    tipo: u16,
    codigo: u16,
    valor: i32,
}

const _: () = assert!(std::mem::size_of::<Configuracion>() == 92);
const _: () = assert!(std::mem::size_of::<ConfEje>() == 28);
const _: () = assert!(std::mem::size_of::<Evento>() == 24);

struct Pantalla {
    archivo: File,
    nodo: String,
    ancho: u16,
    alto: u16,
    /// Qué dedo de ZYKRO ocupa cada ranura de la pantalla.
    ranuras: [Option<u64>; DEDOS],
    seguimiento: i32,
    /// Lo que se va juntando hasta el próximo SYN_REPORT.
    lote: Vec<Evento>,
}

static PANTALLA: Mutex<Option<Pantalla>> = Mutex::new(None);
/// Se está creando (en otro hilo): mientras, los toques se inyectan.
static CREANDO: AtomicBool = AtomicBool::new(false);
/// No se pudo (sin la regla de udev, o sin uinput): no se vuelve a intentar hasta reiniciar ZYKRO.
static NO_SIRVE: AtomicBool = AtomicBool::new(false);

/// Manda el toque por la pantalla táctil, si sirve para esta resolución. Si devuelve `false`, el
/// toque hay que inyectarlo como siempre.
pub fn toque(accion: u8, dedo: u64, x: i32, y: i32, ancho: u16, alto: u16) -> bool {
    // Las pruebas no crean dispositivos de verdad.
    if cfg!(test) {
        return false;
    }
    let mut guardada = PANTALLA.lock().unwrap();
    match guardada.as_mut() {
        Some(p) if p.ancho == ancho && p.alto == alto => {
            // Un dedo que bajó antes de que existiera la pantalla termina por donde empezó.
            if accion != BAJAR && !p.ranuras.contains(&Some(dedo)) {
                return false;
            }
            p.toque(accion, dedo, x, y);
            true
        }
        Some(_) => {
            // Cambió la resolución o Android giró: se suelta todo y se vuelve a inyectar.
            if let Some(mut p) = guardada.take() {
                p.soltar_todo();
                p.destruir();
            }
            false
        }
        None => {
            drop(guardada);
            preparar(ancho, alto);
            false
        }
    }
}

/// Crea la pantalla (en otro hilo) para esta resolución, si hace falta. Se llama al llegar la imagen
/// de Android, antes de jugar: si se creaba con el primer toque, los primeros segundos se mezclaban
/// toques inyectados y de la pantalla, y la cámara no respondía (13 de diciembre).
pub fn preparar(ancho: u16, alto: u16) {
    if cfg!(test) || ancho <= alto || NO_SIRVE.load(Ordering::Relaxed) {
        return;
    }
    if PANTALLA.lock().unwrap().as_ref().is_some_and(|p| p.ancho == ancho && p.alto == alto) {
        return;
    }
    if CREANDO.swap(true, Ordering::Relaxed) {
        return;
    }
    thread::spawn(move || {
        match Pantalla::crear(ancho, alto) {
            Ok(p) => {
                eprintln!("[tactil] pantalla táctil {ancho}×{alto} en Android ({})", p.nodo);
                if let Some(mut vieja) = PANTALLA.lock().unwrap().replace(p) {
                    vieja.soltar_todo();
                    vieja.destruir();
                }
            }
            Err(e) => {
                eprintln!("[tactil] se siguen inyectando los toques: {e}");
                NO_SIRVE.store(true, Ordering::Relaxed);
            }
        }
        CREANDO.store(false, Ordering::Relaxed);
    });
}

/// Al cerrar ZYKRO: levanta los dedos y quita la pantalla.
pub fn cerrar() {
    if let Some(mut p) = PANTALLA.lock().unwrap().take() {
        p.soltar_todo();
        p.destruir();
    }
}

/// La regla de udev que hace que el escritorio la ignore.
fn regla_instalada() -> bool {
    std::fs::read_to_string(REGLA).is_ok_and(|r| r.contains(NOMBRE))
}

impl Pantalla {
    fn crear(ancho: u16, alto: u16) -> std::io::Result<Pantalla> {
        if !regla_instalada() {
            return Err(std::io::Error::other("falta el permiso del instalador (./instalar.sh)"));
        }
        let archivo = OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uinput")?;
        let fd = archivo.as_raw_fd();
        let pedir = |pedido: u64, valor: usize| unsafe { libc::ioctl(fd, pedido as libc::c_ulong, valor) };
        pedir(UI_SET_EVBIT, EV_KEY as usize);
        pedir(UI_SET_KEYBIT, BTN_TOUCH as usize);
        pedir(UI_SET_EVBIT, EV_ABS as usize);
        pedir(UI_SET_PROPBIT, INPUT_PROP_DIRECT as usize);
        for (eje, maximo) in [
            (ABS_MT_SLOT, DEDOS as i32 - 1),
            (ABS_MT_TRACKING_ID, 65535),
            (ABS_MT_POSITION_X, i32::from(ancho) - 1),
            (ABS_MT_POSITION_Y, i32::from(alto) - 1),
        ] {
            pedir(UI_SET_ABSBIT, eje as usize);
            let mut conf = ConfEje { codigo: eje, _relleno: 0, info: InfoEje { maximo, ..Default::default() } };
            unsafe { libc::ioctl(fd, UI_ABS_SETUP as libc::c_ulong, &mut conf) };
        }
        let mut conf = Configuracion { bus: BUS_VIRTUAL, fabricante: 0x5a59, producto: 0x5450, version: 1, nombre: [0; 80], efectos_max: 0 };
        conf.nombre[..NOMBRE.len()].copy_from_slice(NOMBRE.as_bytes());
        if unsafe { libc::ioctl(fd, UI_DEV_SETUP as libc::c_ulong, &mut conf) } < 0 || pedir(UI_DEV_CREATE, 0) < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let Some(nodo) = crate::gamepad::crear_nodo(fd) else {
            pedir(UI_DEV_DESTROY, 0);
            return Err(std::io::Error::other("no se pudo crear el nodo en Android"));
        };
        // Android tarda un poco en abrirla: hasta entonces no se le manda nada.
        thread::sleep(std::time::Duration::from_millis(400));
        Ok(Pantalla { archivo, nodo, ancho, alto, ranuras: [None; DEDOS], seguimiento: 0, lote: Vec::new() })
    }

    fn ev(&mut self, tipo: u16, codigo: u16, valor: i32) {
        self.lote.push(Evento { segundos: 0, microsegundos: 0, tipo, codigo, valor });
    }

    fn enviar(&mut self) {
        self.ev(EV_SYN, 0, 0);
        let bytes = unsafe {
            std::slice::from_raw_parts(self.lote.as_ptr() as *const u8, self.lote.len() * std::mem::size_of::<Evento>())
        };
        let _ = self.archivo.write_all(bytes);
        self.lote.clear();
    }

    fn toque(&mut self, accion: u8, dedo: u64, x: i32, y: i32) {
        let ranura = self.ranuras.iter().position(|r| *r == Some(dedo));
        match (accion, ranura) {
            (BAJAR, None) => {
                let Some(libre) = self.ranuras.iter().position(Option::is_none) else { return };
                let primero = self.ranuras.iter().all(Option::is_none);
                self.ranuras[libre] = Some(dedo);
                self.seguimiento = (self.seguimiento + 1) % 65535;
                self.ev(EV_ABS, ABS_MT_SLOT, libre as i32);
                self.ev(EV_ABS, ABS_MT_TRACKING_ID, self.seguimiento);
                self.ev(EV_ABS, ABS_MT_POSITION_X, x);
                self.ev(EV_ABS, ABS_MT_POSITION_Y, y);
                if primero {
                    self.ev(EV_KEY, BTN_TOUCH, 1);
                }
                self.enviar();
            }
            (BAJAR | MOVER, Some(r)) => {
                self.ev(EV_ABS, ABS_MT_SLOT, r as i32);
                self.ev(EV_ABS, ABS_MT_POSITION_X, x);
                self.ev(EV_ABS, ABS_MT_POSITION_Y, y);
                self.enviar();
            }
            (SOLTAR, Some(r)) => {
                self.ranuras[r] = None;
                self.ev(EV_ABS, ABS_MT_SLOT, r as i32);
                self.ev(EV_ABS, ABS_MT_TRACKING_ID, -1);
                if self.ranuras.iter().all(Option::is_none) {
                    self.ev(EV_KEY, BTN_TOUCH, 0);
                }
                self.enviar();
            }
            _ => {}
        }
    }

    fn soltar_todo(&mut self) {
        let dedos: Vec<u64> = self.ranuras.iter().flatten().copied().collect();
        for dedo in dedos {
            self.toque(SOLTAR, dedo, 0, 0);
        }
    }

    fn destruir(self) {
        unsafe { libc::ioctl(self.archivo.as_raw_fd(), UI_DEV_DESTROY as libc::c_ulong, 0) };
        crate::gamepad::borrar_nodo(&self.nodo);
    }
}
