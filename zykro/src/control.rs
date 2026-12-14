//! Canal de control: mensajes que ZYKRO manda a su servidor en Android por `control.sock`.
//! Tecla (0x00) y toque (0x02) son los de scrcpy. Formato completo en
//! servidor/src/com/zykro/servidor/Control.java.

use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Sender};
use std::thread;

pub const BAJAR: u8 = 0;
pub const SOLTAR: u8 = 1;
pub const MOVER: u8 = 2;

pub const META_SHIFT: u32 = 0x1;
pub const META_ALT: u32 = 0x2;
pub const META_CTRL: u32 = 0x1000;

#[derive(Clone)]
pub struct Control {
    tx: Sender<Vec<u8>>,
}

impl Control {
    pub fn conectar(ruta: &str) -> io::Result<Control> {
        let mut socket = UnixStream::connect(ruta)?;

        // Un hilo escribe para que la interfaz nunca se bloquee esperando al socket.
        let (tx, rx) = channel::<Vec<u8>>();
        thread::Builder::new().name("zykro-control".into()).spawn(move || {
            for mensaje in rx {
                if socket.write_all(&mensaje).is_err() {
                    break;
                }
            }
        })?;
        Ok(Control { tx })
    }

    fn enviar(&self, mensaje: Vec<u8>) {
        let _ = self.tx.send(mensaje);
    }

    pub fn tecla(&self, accion: u8, codigo: u32, meta: u32) {
        let mut m = Vec::with_capacity(14);
        m.push(0x00);
        m.push(accion);
        m.extend_from_slice(&codigo.to_be_bytes());
        m.extend_from_slice(&0u32.to_be_bytes()); // repeticiones
        m.extend_from_slice(&meta.to_be_bytes());
        self.enviar(m);
    }

    /// Presiona y suelta una tecla de Android (Atrás, Inicio, volumen...).
    pub fn pulsar(&self, codigo: u32) {
        self.tecla(BAJAR, codigo, 0);
        self.tecla(SOLTAR, codigo, 0);
    }

    pub fn toque(&self, accion: u8, dedo: u64, x: i32, y: i32, ancho: u16, alto: u16) {
        if crate::diagnostico::activo() && (accion != MOVER || crate::diagnostico::toca_anotar_movimiento(dedo)) {
            crate::diagnostico::anotar(format_args!("T {accion} {dedo} {x} {y}"));
        }
        // Por la pantalla táctil virtual, como BlueStacks; si no sirve, se inyecta.
        if crate::tactil::toque(accion, dedo, x, y, ancho, alto) {
            return;
        }
        let presion: u16 = if accion == SOLTAR { 0 } else { 0xFFFF };
        let mut m = Vec::with_capacity(32);
        m.push(0x02);
        m.push(accion);
        m.extend_from_slice(&dedo.to_be_bytes());
        m.extend_from_slice(&x.to_be_bytes());
        m.extend_from_slice(&y.to_be_bytes());
        m.extend_from_slice(&ancho.to_be_bytes());
        m.extend_from_slice(&alto.to_be_bytes());
        m.extend_from_slice(&presion.to_be_bytes());
        m.extend_from_slice(&0u32.to_be_bytes()); // botón de acción
        m.extend_from_slice(&0u32.to_be_bytes()); // botones
        self.enviar(m);
    }
}
