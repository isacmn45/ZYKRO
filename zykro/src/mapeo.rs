//! Mapeo de teclas: mismo formato que SwagPlayer/QtScrcpy (`keyMapNodes`, `mouseMoveMap`,
//! `switchKey`) y el motor que convierte teclado y mouse en toques de Android. Además de los de
//! QtScrcpy, tiene los controles de BlueStacks 5 (tipos `ZYKRO_*`): toques repetidos, mirada libre,
//! script, deslizar en cuatro direcciones, zoom, D-pad y habilidades MOBA, rotar, desplazamiento de
//! borde, desplazarse y rueda del mouse. Cada juego puede tener varios esquemas de controles.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, PointerButton, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::control::{Control, BAJAR, MOVER, SOLTAR};
use crate::{curva, script};

// ---------------------------------------------------------------------------------------------
// Formato del archivo
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Default, Debug)]
pub struct Punto {
    pub x: f32,
    pub y: f32,
}

impl Punto {
    pub fn nuevo(x: f32, y: f32) -> Punto {
        Punto { x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0) }
    }
}

fn si() -> bool {
    true
}
fn uno() -> f32 {
    1.0
}
fn cien() -> f32 {
    100.0
}
fn blanco() -> String {
    "#FFFFFF".into()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Overlay {
    #[serde(default = "si")]
    pub enabled: bool,
    #[serde(default = "opacidad")]
    pub opacity: f32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn opacidad() -> f32 {
    0.7
}

impl Default for Overlay {
    fn default() -> Self {
        Overlay { enabled: true, opacity: 0.7, extra: Map::new() }
    }
}

/// Puntería con el mouse (`KMT_MOUSE_MOVE`).
#[derive(Clone, Serialize, Deserialize)]
pub struct Raton {
    #[serde(rename = "startPos")]
    pub inicio: Punto,
    #[serde(rename = "sensitivityX", default = "uno")]
    pub sens: f32,
    #[serde(rename = "sensitivityRatioY", default = "uno")]
    pub ratio_y: f32,
    /// Bit 0x4000 (`MODO_ABSOLUTO`): posición desde el ancla con la curva en X, como SwagPlayer por defecto.
    #[serde(rename = "tweaks", alias = "Tweaks", default = "tweaks")]
    pub tweaks: u32,
    #[serde(rename = "shootOnClick", default = "si")]
    pub disparo_con_clic: bool,
    #[serde(rename = "shootPos", default, skip_serializing_if = "Option::is_none")]
    pub disparo: Option<Punto>,
    #[serde(rename = "suspendKey", default, skip_serializing_if = "Option::is_none")]
    pub tecla_pausa: Option<String>,
    #[serde(rename = "touchIdleTimeoutMs", default = "espera")]
    pub espera_ms: u64,
    #[serde(rename = "panLimitLeft", default = "limite")]
    pub limite_izq: f32,
    #[serde(rename = "panLimitRight", default = "limite")]
    pub limite_der: f32,
    #[serde(rename = "panLimitTop", default = "limite")]
    pub limite_arr: f32,
    #[serde(rename = "panLimitBottom", default = "limite")]
    pub limite_aba: f32,
    /// Punto de mira mientras apuntas.
    #[serde(rename = "crosshair", default)]
    pub mira: Mira,
    /// Aceleración del mouse: cuanto más rápido lo mueves, más gira la cámara (ver `acelerar`).
    #[serde(rename = "mouseAcceleration", default)]
    pub aceleracion: bool,
    /// Reducción máxima de sensibilidad horizontal al levantar la mira disparando, en %.
    #[serde(rename = "upwardAimHorizontalReduction", default = "reduccion_al_subir")]
    pub reduccion_al_subir: u8,
    /// «Mostrar teclas en pantalla» de este control (`ShowOnOverlay` de BlueStacks).
    #[serde(rename = "showOnOverlay", default = "si")]
    pub mostrar: bool,
    /// Mirar alrededor sin mover la mira («Look around mode» de BlueStacks): su tecla y el botón del ojo.
    #[serde(rename = "freeLookKey", default, skip_serializing_if = "Option::is_none")]
    pub mirada_tecla: Option<String>,
    #[serde(rename = "freeLookPos", default, skip_serializing_if = "Option::is_none")]
    pub mirada_pos: Option<Punto>,
    /// La pestaña «Gamepad».
    #[serde(rename = "gamepad", default)]
    pub mando: MandoApuntar,
    /// «Proteger el movimiento» (de ZYKRO): el dedo de la cámara no se queda donde el juego puede
    /// tomarlo por el joystick de moverse (ver `Motor::soltar_camara_para_mover`).
    #[serde(rename = "zykroProtectMovement", default)]
    pub proteger: bool,
    /// «Pantalla inteligente» (de ZYKRO, como el esquema Smart de BlueStacks): la puntería se pausa
    /// sola mientras el juego muestra un menú (ver `inteligente.rs`).
    #[serde(rename = "zykroSmartScreen", default = "si")]
    pub inteligente: bool,
    /// `speedRatio*`, `smoothAlpha*`, `velocityCurveK`, `ads*`... van aquí: SwagPlayer no los usa para
    /// mover la cámara, así que ZYKRO tampoco.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn tweaks() -> u32 {
    0x4042
}
fn espera() -> u64 {
    2000
}
fn limite() -> f32 {
    350.0
}

fn reduccion_al_subir() -> u8 {
    50
}

impl Raton {
    pub fn nuevo(inicio: Punto) -> Raton {
        let mut extra = Map::new();
        extra.insert("type".into(), "KMT_MOUSE_MOVE".into());
        Raton {
            inicio,
            sens: 1.0,
            ratio_y: 1.0,
            tweaks: tweaks(),
            disparo_con_clic: true,
            disparo: Some(Punto::nuevo(inicio.x + 0.05, inicio.y + 0.2)),
            tecla_pausa: Some("Key_Control".into()),
            espera_ms: espera(),
            limite_izq: 350.0,
            limite_der: 350.0,
            limite_arr: 350.0,
            limite_aba: 350.0,
            mira: Mira::default(),
            aceleracion: false,
            reduccion_al_subir: reduccion_al_subir(),
            mostrar: true,
            mirada_tecla: None,
            mirada_pos: None,
            mando: MandoApuntar::default(),
            proteger: false,
            inteligente: true,
            extra,
        }
    }
}

/// La pestaña «Gamepad» de la puntería, como la de BlueStacks: un joystick mueve la cámara (con su
/// propia sensibilidad) y los botones del mando hacen lo que las teclas (`KeyStartStop_alt1`…), más
/// uno para disparar. Con algo asignado, el mando lo usa el mapeo y no le llega a Android.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct MandoApuntar {
    /// `LeftStick`, `RightStick` o vacío.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stick: String,
    #[serde(rename = "sensitivity", default = "uno")]
    pub sens: f32,
    /// Zona muerta del joystick, en % de su recorrido.
    #[serde(rename = "deadzone", default = "quince")]
    pub zona_muerta: f32,
    #[serde(rename = "startStopKey", default, skip_serializing_if = "String::is_empty")]
    pub iniciar: String,
    #[serde(rename = "suspendKey", default, skip_serializing_if = "String::is_empty")]
    pub suspender: String,
    #[serde(rename = "freeLookKey", default, skip_serializing_if = "String::is_empty")]
    pub mirar: String,
    #[serde(rename = "fireKey", default, skip_serializing_if = "String::is_empty")]
    pub disparar: String,
}

fn quince() -> f32 {
    15.0
}

impl Default for MandoApuntar {
    fn default() -> Self {
        MandoApuntar {
            stick: String::new(),
            sens: 1.0,
            zona_muerta: quince(),
            iniciar: String::new(),
            suspender: String::new(),
            mirar: String::new(),
            disparar: String::new(),
        }
    }
}

impl MandoApuntar {
    /// Sin joystick ni botones: el mando llega directo a Android.
    pub fn vacio(&self) -> bool {
        self.stick.is_empty() && [&self.iniciar, &self.suspender, &self.mirar, &self.disparar].iter().all(|b| b.is_empty())
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub enum EstiloMira {
    #[default]
    Cruz,
    Punto,
    Circulo,
    CruzPunto,
    /// Una imagen propia (`Mira::image`).
    Imagen,
}

impl EstiloMira {
    /// En el orden de BlueStacks.
    pub const TODOS: [(EstiloMira, &'static str); 5] = [
        (EstiloMira::Cruz, "Cruz"),
        (EstiloMira::Punto, "Punto"),
        (EstiloMira::CruzPunto, "Cruz con punto"),
        (EstiloMira::Circulo, "Círculo"),
        (EstiloMira::Imagen, "Personalizada"),
    ];
}

/// El punto de mira: estilo, tamaño (1 o más), opacidad (0 a 100), color en hexadecimal, dónde va
/// (al centro, como `CrosshairX`/`CrosshairY` de BlueStacks) y la imagen del estilo personalizado
/// (un PNG en `carpeta_miras`).
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Mira {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub style: EstiloMira,
    #[serde(default = "uno")]
    pub size: f32,
    #[serde(default = "cien")]
    pub opacity: f32,
    #[serde(default = "blanco")]
    pub color: String,
    #[serde(default = "medio")]
    pub x: f32,
    #[serde(default = "medio")]
    pub y: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub image: String,
}

impl Default for Mira {
    fn default() -> Self {
        Mira { enabled: false, style: EstiloMira::Cruz, size: 1.0, opacity: 100.0, color: blanco(), x: 0.5, y: 0.5, image: String::new() }
    }
}

impl Mira {
    pub fn color32(&self) -> egui::Color32 {
        let hex = self.color.trim_start_matches('#');
        let canal = |i: usize| hex.get(i..i + 2).and_then(|c| u8::from_str_radix(c, 16).ok()).unwrap_or(255);
        egui::Color32::from_rgb(canal(0), canal(2), canal(4)).gamma_multiply((self.opacity / 100.0).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Clic {
    pub key: String,
    pub pos: Punto,
    #[serde(rename = "switchMap", default)]
    pub cambia_modo: bool,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PasoMulti {
    #[serde(default)]
    pub delay: u64,
    pub pos: Punto,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Multi {
    pub key: String,
    #[serde(rename = "clickNodes", default)]
    pub pasos: Vec<PasoMulti>,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Dpad {
    #[serde(rename = "centerPos")]
    pub centro: Punto,
    #[serde(rename = "upKey")]
    pub arriba: String,
    #[serde(rename = "downKey")]
    pub abajo: String,
    #[serde(rename = "leftKey")]
    pub izquierda: String,
    #[serde(rename = "rightKey")]
    pub derecha: String,
    #[serde(rename = "upOffset", default = "desplazamiento")]
    pub d_arriba: f32,
    #[serde(rename = "downOffset", default = "desplazamiento")]
    pub d_abajo: f32,
    #[serde(rename = "leftOffset", default = "desplazamiento")]
    pub d_izquierda: f32,
    #[serde(rename = "rightOffset", default = "desplazamiento")]
    pub d_derecha: f32,
    /// Modificadores de velocidad: mientras se presiona su tecla, el D-pad usa ese radio (por
    /// ejemplo, Shift para correr). Radio 0 = sin modificador.
    #[serde(rename = "modifier1Key", default, skip_serializing_if = "String::is_empty")]
    pub tecla1: String,
    #[serde(rename = "modifier1Radius", default)]
    pub radio1: f32,
    #[serde(rename = "modifier2Key", default, skip_serializing_if = "String::is_empty")]
    pub tecla2: String,
    #[serde(rename = "modifier2Radius", default)]
    pub radio2: f32,
    /// Velocidad del deslizamiento del dedo (pantallas por segundo); 0 = de golpe.
    #[serde(rename = "swipeSpeed", default)]
    pub velocidad: f32,
    /// Espera desde que presionas hasta que el D-pad se mueve, y velocidad de ese primer movimiento.
    #[serde(rename = "activationTime", default)]
    pub activacion_ms: u64,
    #[serde(rename = "activationSpeed", default)]
    pub velocidad_inicial: f32,
    /// Hasta este radio el dedo salta de golpe; desde ahí desliza.
    #[serde(rename = "deadZone", default)]
    pub zona_muerta: f32,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    /// El joystick del mando que lo mueve (`LeftStick` o `RightStick`), como en BlueStacks: cuanto más
    /// lo inclinas, más lejos va el dedo.
    #[serde(rename = "gamepadStick", default, skip_serializing_if = "String::is_empty")]
    pub stick: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn desplazamiento() -> f32 {
    0.05
}

impl Dpad {
    pub fn radio(&self) -> f32 {
        self.d_arriba.max(self.d_abajo).max(self.d_izquierda).max(self.d_derecha)
    }

    pub fn fijar_radio(&mut self, r: f32) {
        let r = r.clamp(0.015, 0.25);
        (self.d_arriba, self.d_abajo, self.d_izquierda, self.d_derecha) = (r, r, r, r);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Arrastre {
    pub key: String,
    #[serde(rename = "startPos")]
    pub inicio: Punto,
    #[serde(rename = "endPos")]
    pub fin: Punto,
    #[serde(rename = "dragSpeed", default = "uno")]
    pub velocidad: f32,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn cinco() -> u32 {
    5
}
fn diez() -> f32 {
    10.0
}
fn radio() -> f32 {
    0.08
}
fn velocidad() -> f32 {
    1.0
}
fn trescientos() -> u64 {
    300
}

/// Toques repetidos: `veces` toques al presionar, o sin parar mientras la tecla siga presionada.
#[derive(Clone, Serialize, Deserialize)]
pub struct Repetido {
    pub key: String,
    pub pos: Punto,
    #[serde(rename = "count", default = "cinco")]
    pub veces: u32,
    #[serde(rename = "untilKeyUp", default)]
    pub hasta_soltar: bool,
    #[serde(rename = "tapsPerSecond", default = "diez")]
    pub por_segundo: f32,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Mirada libre: mientras se presiona la tecla, el dedo queda en el botón del ojo y el mouse (o las
/// flechas) lo arrastran para mirar alrededor.
#[derive(Clone, Serialize, Deserialize)]
pub struct MiradaLibre {
    pub key: String,
    pub pos: Punto,
    /// Con el teclado (las cuatro teclas) en vez del mouse.
    #[serde(rename = "keyboard", default)]
    pub teclado: bool,
    #[serde(rename = "upKey", default)]
    pub arriba: String,
    #[serde(rename = "downKey", default)]
    pub abajo: String,
    #[serde(rename = "leftKey", default)]
    pub izquierda: String,
    #[serde(rename = "rightKey", default)]
    pub derecha: String,
    /// Sensibilidad con el mouse, o velocidad (pantallas por segundo) con el teclado.
    #[serde(rename = "swipeSpeed", default = "velocidad")]
    pub velocidad: f32,
    /// Al llegar a la orilla, el dedo se levanta y vuelve al ojo tras esta espera.
    #[serde(rename = "edgeResetDelay", default = "trescientos")]
    pub espera_orilla_ms: u64,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Script: comandos de BlueStacks (ver script.rs) que corren con una tecla.
#[derive(Clone, Serialize, Deserialize)]
pub struct ScriptNodo {
    pub key: String,
    pub pos: Punto,
    #[serde(rename = "script", default)]
    pub texto: String,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Deslizar en cuatro direcciones desde `pos`, con su tecla cada una.
#[derive(Clone, Serialize, Deserialize)]
pub struct Deslizar {
    pub pos: Punto,
    #[serde(rename = "upKey", default)]
    pub arriba: String,
    #[serde(rename = "downKey", default)]
    pub abajo: String,
    #[serde(rename = "leftKey", default)]
    pub izquierda: String,
    #[serde(rename = "rightKey", default)]
    pub derecha: String,
    /// Largo del deslizamiento (en altos de pantalla).
    #[serde(rename = "radius", default = "radio")]
    pub radio: f32,
    /// Pantallas por segundo.
    #[serde(rename = "speed", default = "velocidad")]
    pub velocidad: f32,
    /// El dedo se queda al final mientras la tecla siga presionada.
    #[serde(rename = "swipeHold", default)]
    pub mantener: bool,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Zoom con dos dedos (pellizcar) en `pos`: con sus teclas o con la rueda del mouse.
#[derive(Clone, Serialize, Deserialize)]
pub struct Zoom {
    pub pos: Punto,
    #[serde(rename = "zoomInKey", default)]
    pub acercar: String,
    #[serde(rename = "zoomOutKey", default)]
    pub alejar: String,
    /// Si tiene, el zoom solo funciona con esta tecla también presionada.
    #[serde(rename = "modifierKey", default, skip_serializing_if = "String::is_empty")]
    pub modificador: String,
    /// Cuánto se separan o juntan los dedos con cada paso de la rueda (en altos de pantalla).
    #[serde(rename = "amplitude", default = "radio")]
    pub amplitud: f32,
    /// Con la tecla presionada, el zoom se acelera hasta este múltiplo.
    #[serde(rename = "acceleration", default = "velocidad")]
    pub aceleracion: f32,
    /// Pantallas por segundo.
    #[serde(rename = "speed", default = "velocidad")]
    pub velocidad: f32,
    /// Modo 1: un dedo se mueve más rápido que el otro (como hace una mano).
    #[serde(rename = "mode", default)]
    pub modo: u8,
    /// Espera antes de levantar los dedos.
    #[serde(rename = "resetDelay", default = "trescientos")]
    pub espera_ms: u64,
    /// Solo sus teclas; si no, también Ctrl + = y Ctrl + -.
    #[serde(rename = "override", default)]
    pub exclusivo: bool,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// D-pad MOBA: clic derecho mueve al personaje hacia el cursor (como en un MOBA de PC).
#[derive(Clone, Serialize, Deserialize)]
pub struct MobaDpad {
    pub pos: Punto,
    #[serde(rename = "radius", default = "radio")]
    pub radio: f32,
    /// Dónde está el personaje en la pantalla (para saber hacia dónde moverlo).
    #[serde(rename = "heroPos")]
    pub heroe: Punto,
    /// Pantallas por segundo que recorre el personaje: decide cuánto dura cada movimiento.
    #[serde(rename = "heroSpeed", default = "velocidad")]
    pub velocidad_heroe: f32,
    /// Tecla para detener el movimiento (vacía = sin ella).
    #[serde(rename = "cancelKey", default, skip_serializing_if = "String::is_empty")]
    pub cancelar: String,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Habilidad MOBA: lanza la habilidad de `pos` hacia el cursor.
#[derive(Clone, Serialize, Deserialize)]
pub struct MobaHabilidad {
    pub key: String,
    pub pos: Punto,
    #[serde(rename = "radius", default = "radio")]
    pub radio: f32,
    /// 0: rápido (apunta con el mouse y lanza al soltar la tecla); 1: automático (un toque); 2: manual
    /// (apunta con el mouse y lanza con clic izquierdo).
    #[serde(rename = "castMode", default)]
    pub modo: u8,
    /// Al lanzar, el D-pad MOBA deja de mover al personaje.
    #[serde(rename = "stopMobaDpad", default)]
    pub detener_dpad: bool,
    /// Tecla y botón para cancelar la habilidad mientras apuntas (vacía = sin ella).
    #[serde(rename = "cancelKey", default, skip_serializing_if = "String::is_empty")]
    pub cancelar: String,
    #[serde(rename = "cancelPos", default, skip_serializing_if = "Option::is_none")]
    pub cancelar_pos: Option<Punto>,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Rotar: un dedo gira alrededor de `pos` mientras se presiona su tecla (un volante, una rueda).
#[derive(Clone, Serialize, Deserialize)]
pub struct Rotar {
    pub pos: Punto,
    #[serde(rename = "clockwiseKey", default)]
    pub horario: String,
    #[serde(rename = "anticlockwiseKey", default)]
    pub antihorario: String,
    #[serde(rename = "radius", default = "radio")]
    pub radio: f32,
    /// Ángulo donde empieza (grados; 0 = a la derecha, 90 = abajo).
    #[serde(rename = "startAngle", default)]
    pub angulo: f32,
    /// Grados por segundo.
    #[serde(rename = "speed", default = "noventa")]
    pub velocidad: f32,
    #[serde(rename = "activationTime", default)]
    pub activacion_ms: u64,
    /// El botón (o combinación) del mando de cada tecla, en el orden de `Nodo::teclas`.
    #[serde(rename = "gamepadKeys", default, skip_serializing_if = "Vec::is_empty")]
    pub mando: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn noventa() -> f32 {
    90.0
}

/// Desplazamiento de borde: con el cursor en una orilla de la imagen, un dedo arrastra el mapa
/// hacia allá (juegos de estrategia).
#[derive(Clone, Serialize, Deserialize)]
pub struct Borde {
    pub pos: Punto,
    /// Pantallas por segundo en cada eje.
    #[serde(rename = "xVelocity", default = "medio")]
    pub vel_x: f32,
    #[serde(rename = "yVelocity", default = "medio")]
    pub vel_y: f32,
    /// Ancho de la orilla activa (partes de la imagen).
    #[serde(rename = "xActiveMargin", default = "margen")]
    pub margen_x: f32,
    #[serde(rename = "yActiveMargin", default = "margen")]
    pub margen_y: f32,
    /// Tras `acelerar_ms` en la orilla, la velocidad se multiplica por esto.
    #[serde(rename = "speedUpFactor", default = "dos")]
    pub factor: f32,
    #[serde(rename = "speedUpWaitTime", default = "mil")]
    pub acelerar_ms: u64,
    /// Espera entre un arrastre y el siguiente.
    #[serde(rename = "resetDelay", default = "cincuenta")]
    pub espera_ms: u64,
    #[serde(default = "si")]
    pub enabled: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn medio() -> f32 {
    0.5
}
fn margen() -> f32 {
    0.03
}
fn dos() -> f32 {
    2.0
}
fn mil() -> u64 {
    1000
}
fn cincuenta() -> u64 {
    50
}

/// Desplazarse: la rueda del mouse arrastra en `pos` (listas, inventarios).
#[derive(Clone, Serialize, Deserialize)]
pub struct Desplazar {
    pub pos: Punto,
    /// Pantallas por segundo.
    #[serde(rename = "speed", default = "dos")]
    pub velocidad: f32,
    /// Largo de cada arrastre (altos de pantalla).
    #[serde(rename = "amplitude", default = "radio")]
    pub amplitud: f32,
    /// Solo este control usa la rueda (si no, la rueda también desplaza donde está el cursor).
    #[serde(rename = "override", default = "si")]
    pub exclusivo: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Rueda del mouse: un toque arriba y otro abajo (cambiar de arma, por ejemplo).
#[derive(Clone, Serialize, Deserialize)]
pub struct RuedaNodo {
    #[serde(rename = "upPos")]
    pub arriba: Punto,
    #[serde(rename = "downPos")]
    pub abajo: Punto,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone)]
pub enum Nodo {
    /// `KMT_CLICK` (o `KMT_CLICK_TWICE` si `doble`).
    Clic(Clic, bool),
    Multi(Multi),
    Dpad(Dpad),
    /// `KMT_DRAG` de QtScrcpy: de un punto a otro con una tecla.
    Arrastre(Arrastre),
    Repetido(Repetido),
    MiradaLibre(MiradaLibre),
    Script(ScriptNodo),
    Deslizar(Deslizar),
    Zoom(Zoom),
    MobaDpad(MobaDpad),
    MobaHabilidad(MobaHabilidad),
    Rotar(Rotar),
    Borde(Borde),
    Desplazar(Desplazar),
    Rueda(RuedaNodo),
    /// Tipos que ZYKRO todavía no maneja: se conservan tal cual al guardar.
    Otro(Value),
}

impl Nodo {
    /// Las teclas del control, en orden (las mismas casillas que el editor).
    pub fn teclas(&self) -> Vec<&String> {
        match self {
            Nodo::Clic(c, _) => vec![&c.key],
            Nodo::Multi(m) => vec![&m.key],
            Nodo::Dpad(d) => vec![&d.arriba, &d.abajo, &d.izquierda, &d.derecha, &d.tecla1, &d.tecla2],
            Nodo::Arrastre(a) => vec![&a.key],
            Nodo::Repetido(r) => vec![&r.key],
            Nodo::MiradaLibre(m) => vec![&m.key, &m.arriba, &m.abajo, &m.izquierda, &m.derecha],
            Nodo::Script(s) => vec![&s.key],
            Nodo::Deslizar(d) => vec![&d.arriba, &d.abajo, &d.izquierda, &d.derecha],
            Nodo::Zoom(z) => vec![&z.acercar, &z.alejar, &z.modificador],
            Nodo::MobaDpad(m) => vec![&m.cancelar],
            Nodo::MobaHabilidad(h) => vec![&h.key, &h.cancelar],
            Nodo::Rotar(r) => vec![&r.horario, &r.antihorario],
            Nodo::Borde(_) | Nodo::Desplazar(_) | Nodo::Rueda(_) | Nodo::Otro(_) => Vec::new(),
        }
    }

    pub fn tecla_mut(&mut self, k: usize) -> Option<&mut String> {
        Some(match (self, k) {
            (Nodo::Clic(c, _), 0) => &mut c.key,
            (Nodo::Multi(m), 0) => &mut m.key,
            (Nodo::Arrastre(a), 0) => &mut a.key,
            (Nodo::Repetido(r), 0) => &mut r.key,
            (Nodo::Script(s), 0) => &mut s.key,
            (Nodo::Dpad(d), k) => [&mut d.arriba, &mut d.abajo, &mut d.izquierda, &mut d.derecha, &mut d.tecla1, &mut d.tecla2].into_iter().nth(k)?,
            (Nodo::MiradaLibre(m), k) => [&mut m.key, &mut m.arriba, &mut m.abajo, &mut m.izquierda, &mut m.derecha].into_iter().nth(k)?,
            (Nodo::Deslizar(d), k) => [&mut d.arriba, &mut d.abajo, &mut d.izquierda, &mut d.derecha].into_iter().nth(k)?,
            (Nodo::Zoom(z), k) => [&mut z.acercar, &mut z.alejar, &mut z.modificador].into_iter().nth(k)?,
            (Nodo::MobaDpad(m), 0) => &mut m.cancelar,
            (Nodo::MobaHabilidad(h), k) => [&mut h.key, &mut h.cancelar].into_iter().nth(k)?,
            (Nodo::Rotar(r), k) => [&mut r.horario, &mut r.antihorario].into_iter().nth(k)?,
            _ => return None,
        })
    }

    /// Pone la tecla del teclado de la casilla `k` (vacía = quitarla). Si el control no tenía tecla y
    /// en la casilla estaba su botón del mando, el botón pasa a `gamepadKeys`; al quitar la tecla,
    /// vuelve a la casilla (ver `mando_de`).
    pub fn poner_tecla(&mut self, k: usize, tecla: String) {
        let boton = self.mando_de(k).to_string();
        let Some(casilla) = self.tecla_mut(k) else { return };
        match (tecla.is_empty(), es_mando(casilla)) {
            (true, true) => {}
            (true, false) => {
                *casilla = boton;
                self.poner_en_lista(k, String::new());
            }
            (false, true) => {
                *casilla = tecla;
                self.poner_en_lista(k, boton);
            }
            (false, false) => *casilla = tecla,
        }
    }

    /// Pone el botón (o combinación) del mando de la casilla `k` (vacío = quitarlo).
    pub fn poner_mando(&mut self, k: usize, boton: String) {
        let Some(casilla) = self.tecla_mut(k) else { return };
        if casilla.is_empty() || es_mando(casilla) {
            *casilla = boton;
            self.poner_en_lista(k, String::new());
        } else {
            self.poner_en_lista(k, boton);
        }
    }

    fn poner_en_lista(&mut self, k: usize, boton: String) {
        let Some(lista) = self.mando_mut() else { return };
        if lista.len() <= k {
            if boton.is_empty() {
                return;
            }
            lista.resize(k + 1, String::new());
        }
        lista[k] = boton;
        while lista.last().is_some_and(|b| b.is_empty()) {
            lista.pop();
        }
    }

    /// Los botones del mando de cada tecla (`gamepadKeys`), si el control tiene teclas.
    pub fn mando(&self) -> Option<&Vec<String>> {
        Some(match self {
            Nodo::Clic(c, _) => &c.mando,
            Nodo::Multi(m) => &m.mando,
            Nodo::Dpad(d) => &d.mando,
            Nodo::Arrastre(a) => &a.mando,
            Nodo::Repetido(r) => &r.mando,
            Nodo::MiradaLibre(m) => &m.mando,
            Nodo::Script(s) => &s.mando,
            Nodo::Deslizar(d) => &d.mando,
            Nodo::Zoom(z) => &z.mando,
            Nodo::MobaDpad(m) => &m.mando,
            Nodo::MobaHabilidad(h) => &h.mando,
            Nodo::Rotar(r) => &r.mando,
            Nodo::Borde(_) | Nodo::Desplazar(_) | Nodo::Rueda(_) | Nodo::Otro(_) => return None,
        })
    }

    pub fn mando_mut(&mut self) -> Option<&mut Vec<String>> {
        Some(match self {
            Nodo::Clic(c, _) => &mut c.mando,
            Nodo::Multi(m) => &mut m.mando,
            Nodo::Dpad(d) => &mut d.mando,
            Nodo::Arrastre(a) => &mut a.mando,
            Nodo::Repetido(r) => &mut r.mando,
            Nodo::MiradaLibre(m) => &mut m.mando,
            Nodo::Script(s) => &mut s.mando,
            Nodo::Deslizar(d) => &mut d.mando,
            Nodo::Zoom(z) => &mut z.mando,
            Nodo::MobaDpad(m) => &mut m.mando,
            Nodo::MobaHabilidad(h) => &mut h.mando,
            Nodo::Rotar(r) => &mut r.mando,
            Nodo::Borde(_) | Nodo::Desplazar(_) | Nodo::Rueda(_) | Nodo::Otro(_) => return None,
        })
    }

    /// El botón del mando de la tecla `k`. Si el control no tiene tecla del teclado ahí, el botón va en
    /// la tecla misma (así el motor lo encuentra igual que una tecla).
    pub fn mando_de(&self, k: usize) -> &str {
        match self.teclas().get(k) {
            Some(tecla) if es_mando(tecla) => tecla,
            _ => self.mando().and_then(|m| m.get(k)).map_or("", |s| s.as_str()),
        }
    }

    fn desde_json(v: Value) -> Nodo {
        let tipo = v["type"].as_str().unwrap_or("").to_string();
        let r = match tipo.as_str() {
            "KMT_CLICK" => serde_json::from_value(v.clone()).map(|c| Nodo::Clic(c, false)),
            "KMT_CLICK_TWICE" => serde_json::from_value(v.clone()).map(|c| Nodo::Clic(c, true)),
            "KMT_CLICK_MULTI" => serde_json::from_value(v.clone()).map(Nodo::Multi),
            "KMT_STEER_WHEEL" => serde_json::from_value(v.clone()).map(Nodo::Dpad),
            "KMT_DRAG" => serde_json::from_value(v.clone()).map(Nodo::Arrastre),
            "ZYKRO_REPEAT" => serde_json::from_value(v.clone()).map(Nodo::Repetido),
            "ZYKRO_FREE_LOOK" => serde_json::from_value(v.clone()).map(Nodo::MiradaLibre),
            "ZYKRO_SCRIPT" => serde_json::from_value(v.clone()).map(Nodo::Script),
            "ZYKRO_SWIPE" => serde_json::from_value(v.clone()).map(Nodo::Deslizar),
            "ZYKRO_ZOOM" => serde_json::from_value(v.clone()).map(Nodo::Zoom),
            "ZYKRO_MOBA_DPAD" => serde_json::from_value(v.clone()).map(Nodo::MobaDpad),
            "ZYKRO_MOBA_SKILL" => serde_json::from_value(v.clone()).map(Nodo::MobaHabilidad),
            "ZYKRO_ROTATE" => serde_json::from_value(v.clone()).map(Nodo::Rotar),
            "ZYKRO_EDGE_SCROLL" => serde_json::from_value(v.clone()).map(Nodo::Borde),
            "ZYKRO_SCROLL" => serde_json::from_value(v.clone()).map(Nodo::Desplazar),
            "ZYKRO_MOUSE_WHEEL" => serde_json::from_value(v.clone()).map(Nodo::Rueda),
            _ => return Nodo::Otro(v),
        };
        r.unwrap_or(Nodo::Otro(v))
    }

    fn a_json(&self) -> Value {
        let (tipo, mut v) = match self {
            Nodo::Clic(c, doble) => (if *doble { "KMT_CLICK_TWICE" } else { "KMT_CLICK" }, serde_json::to_value(c)),
            Nodo::Multi(m) => ("KMT_CLICK_MULTI", serde_json::to_value(m)),
            Nodo::Dpad(d) => ("KMT_STEER_WHEEL", serde_json::to_value(d)),
            Nodo::Arrastre(a) => ("KMT_DRAG", serde_json::to_value(a)),
            Nodo::Repetido(n) => ("ZYKRO_REPEAT", serde_json::to_value(n)),
            Nodo::MiradaLibre(n) => ("ZYKRO_FREE_LOOK", serde_json::to_value(n)),
            Nodo::Script(n) => ("ZYKRO_SCRIPT", serde_json::to_value(n)),
            Nodo::Deslizar(n) => ("ZYKRO_SWIPE", serde_json::to_value(n)),
            Nodo::Zoom(n) => ("ZYKRO_ZOOM", serde_json::to_value(n)),
            Nodo::MobaDpad(n) => ("ZYKRO_MOBA_DPAD", serde_json::to_value(n)),
            Nodo::MobaHabilidad(n) => ("ZYKRO_MOBA_SKILL", serde_json::to_value(n)),
            Nodo::Rotar(n) => ("ZYKRO_ROTATE", serde_json::to_value(n)),
            Nodo::Borde(n) => ("ZYKRO_EDGE_SCROLL", serde_json::to_value(n)),
            Nodo::Desplazar(n) => ("ZYKRO_SCROLL", serde_json::to_value(n)),
            Nodo::Rueda(n) => ("ZYKRO_MOUSE_WHEEL", serde_json::to_value(n)),
            Nodo::Otro(v) => return v.clone(),
        };
        if let Ok(Value::Object(o)) = &mut v {
            o.insert("type".into(), tipo.into());
        }
        v.unwrap_or(Value::Null)
    }
}

#[derive(Clone)]
pub struct Mapa {
    pub cambio: String,
    pub raton: Option<Raton>,
    pub nodos: Vec<Nodo>,
    pub overlay: Overlay,
    extra: Map<String, Value>,
}

impl Default for Mapa {
    fn default() -> Self {
        Mapa { cambio: "Key_QuoteLeft".into(), raton: None, nodos: Vec::new(), overlay: Overlay::default(), extra: Map::new() }
    }
}

fn carpeta(app: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join(app).join("keymap")
}

/// Las imágenes de los puntos de mira personalizados (`Mira::image` es el nombre del archivo).
pub fn carpeta_miras() -> PathBuf {
    carpeta("zykro").join("miras")
}

impl Mapa {
    fn desde_json(v: Value) -> Option<Mapa> {
        let Value::Object(mut o) = v else { return None };
        let cambio = o.remove("switchKey").and_then(|v| v.as_str().map(String::from)).unwrap_or("Key_QuoteLeft".into());
        let raton = o.remove("mouseMoveMap").and_then(|v| serde_json::from_value(v).ok());
        let nodos = match o.remove("keyMapNodes") {
            Some(Value::Array(a)) => a.into_iter().map(Nodo::desde_json).collect(),
            _ => Vec::new(),
        };
        let overlay = o.remove("overlaySettings").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        Some(Mapa { cambio, raton, nodos, overlay, extra: o })
    }

    fn a_json(&self) -> Value {
        let mut o = self.extra.clone();
        o.entry("width").or_insert(1920.into());
        o.entry("height").or_insert(1080.into());
        o.insert("switchKey".into(), self.cambio.clone().into());
        if let Some(r) = &self.raton {
            o.insert("mouseMoveMap".into(), serde_json::to_value(r).unwrap_or(Value::Null));
        }
        o.insert("keyMapNodes".into(), Value::Array(self.nodos.iter().map(Nodo::a_json).collect()));
        o.insert("overlaySettings".into(), serde_json::to_value(&self.overlay).unwrap_or(Value::Null));
        Value::Object(o)
    }

    /// Carga el mapeo de una app: primero el de ZYKRO y si no existe, el de SwagPlayer.
    pub fn cargar(paquete: &str) -> Option<Mapa> {
        ["zykro", "swagplayer"].iter().find_map(|app| {
            let datos = std::fs::read(carpeta(app).join(format!("{paquete}.json"))).ok()?;
            Mapa::desde_json(serde_json::from_slice(&datos).ok()?)
        })
    }

    /// Guarda el mapeo como el de la app y como su esquema (`<app>.schemes/<esquema>.json`).
    pub fn guardar(&self, paquete: &str) -> std::io::Result<()> {
        let dir = carpeta("zykro");
        std::fs::create_dir_all(&dir)?;
        let datos = serde_json::to_vec_pretty(&self.a_json()).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(format!("{paquete}.json")), &datos)?;
        let esquemas = carpeta_esquemas(paquete);
        std::fs::create_dir_all(&esquemas)?;
        std::fs::write(esquemas.join(format!("{}.json", archivo_esquema(&self.esquema()))), datos)
    }

    /// Una copia para mostrar en pantalla con los botones del mando en vez de las teclas (los controles
    /// sin botón muestran su tecla).
    pub fn vista_mando(&self) -> Mapa {
        let mut vista = self.clone();
        for n in &mut vista.nodos {
            for k in 0..n.teclas().len() {
                let boton = n.mando_de(k).to_string();
                if let Some(casilla) = n.tecla_mut(k).filter(|_| !boton.is_empty()) {
                    *casilla = boton;
                }
            }
        }
        if let Some(r) = &mut vista.raton {
            if !r.mando.iniciar.is_empty() {
                vista.cambio = r.mando.iniciar.clone();
            }
            if !r.mando.mirar.is_empty() {
                r.mirada_tecla = Some(r.mando.mirar.clone());
            }
        }
        vista
    }

    /// El esquema de controles al que pertenece (se guarda dentro del archivo).
    pub fn esquema(&self) -> String {
        self.extra.get("zykroScheme").and_then(|v| v.as_str()).unwrap_or(PREDETERMINADO).to_string()
    }

    pub fn poner_esquema(&mut self, nombre: &str) {
        self.extra.insert("zykroScheme".into(), nombre.into());
    }

    pub fn exportar(&self, ruta: &std::path::Path) -> std::io::Result<()> {
        std::fs::write(ruta, serde_json::to_vec_pretty(&self.a_json()).map_err(std::io::Error::other)?)
    }

    pub fn importar(ruta: &std::path::Path) -> Option<Mapa> {
        Mapa::desde_json(serde_json::from_slice(&std::fs::read(ruta).ok()?).ok()?)
    }
}

/// Nombre del esquema de siempre de cada juego.
pub const PREDETERMINADO: &str = "Predeterminado";

fn carpeta_esquemas(paquete: &str) -> PathBuf {
    carpeta("zykro").join(format!("{paquete}.schemes"))
}

/// El nombre de un esquema como nombre de archivo (sin barras).
fn archivo_esquema(nombre: &str) -> String {
    nombre.chars().map(|c| if c == '/' || c == '\\' || c == '\0' { '-' } else { c }).collect()
}

/// Los esquemas de controles guardados de una app (el predeterminado primero).
pub fn esquemas(paquete: &str) -> Vec<String> {
    let mut lista: Vec<String> = std::fs::read_dir(carpeta_esquemas(paquete))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(String::from))
        .collect();
    lista.sort_by_key(|n| (n != PREDETERMINADO, n.to_lowercase()));
    lista
}

pub fn cargar_esquema(paquete: &str, nombre: &str) -> Option<Mapa> {
    let ruta = carpeta_esquemas(paquete).join(format!("{}.json", archivo_esquema(nombre)));
    let mut mapa = Mapa::importar(&ruta)?;
    mapa.poner_esquema(nombre);
    Some(mapa)
}

pub fn borrar_esquema(paquete: &str, nombre: &str) {
    let _ = std::fs::remove_file(carpeta_esquemas(paquete).join(format!("{}.json", archivo_esquema(nombre))));
}

// ---------------------------------------------------------------------------------------------
// Nombres de teclas (formato Qt que usa el archivo)
// ---------------------------------------------------------------------------------------------

pub fn nombre_tecla(k: egui::Key) -> Option<String> {
    use egui::Key::*;
    let nombre = k.name();
    if nombre.len() == 1 && nombre.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(nombre.to_ascii_uppercase());
    }
    Some(
        match k {
            Space => "Key_Space",
            Tab => "Key_Tab",
            Backtick => "Key_QuoteLeft",
            Escape => "Key_Escape",
            Enter => "Key_Return",
            Backspace => "Key_Backspace",
            Delete => "Key_Delete",
            Insert => "Key_Insert",
            Home => "Key_Home",
            End => "Key_End",
            PageUp => "Key_PageUp",
            PageDown => "Key_PageDown",
            ArrowUp => "Key_Up",
            ArrowDown => "Key_Down",
            ArrowLeft => "Key_Left",
            ArrowRight => "Key_Right",
            Minus => "Key_Minus",
            Equals => "Key_Equal",
            Comma => "Key_Comma",
            Period => "Key_Period",
            Slash => "Key_Slash",
            Backslash => "Key_Backslash",
            Semicolon => "Key_Semicolon",
            Quote => "Key_Apostrophe",
            OpenBracket => "Key_BracketLeft",
            CloseBracket => "Key_BracketRight",
            F1 => "Key_F1",
            F2 => "Key_F2",
            F3 => "Key_F3",
            F4 => "Key_F4",
            F5 => "Key_F5",
            F6 => "Key_F6",
            F7 => "Key_F7",
            F8 => "Key_F8",
            F9 => "Key_F9",
            F10 => "Key_F10",
            F12 => "Key_F12",
            _ => return None,
        }
        .to_string(),
    )
}

/// La tecla física sobre Tab conserva el nombre del mapeo aunque el teclado produzca otro símbolo.
pub fn nombre_tecla_evento(logica: egui::Key, fisica: Option<egui::Key>) -> Option<String> {
    let tecla = if fisica == Some(egui::Key::Backtick) { egui::Key::Backtick } else { logica };
    nombre_tecla(tecla)
}

pub fn nombre_boton(b: PointerButton) -> &'static str {
    match b {
        PointerButton::Primary => "LeftButton",
        PointerButton::Secondary => "RightButton",
        PointerButton::Middle => "MiddleButton",
        PointerButton::Extra1 => "XButton1",
        PointerButton::Extra2 => "XButton2",
    }
}

/// Los botones del mando con sus nombres de BlueStacks (los del archivo) y como se muestran. Además
/// están la cruceta y las direcciones de los joysticks, que también cuentan como botones (ver
/// `etiqueta_boton`).
pub const BOTONES_MANDO: [(&str, &str); 12] = [
    ("GamepadA", "A"),
    ("GamepadB", "B"),
    ("GamepadX", "X"),
    ("GamepadY", "Y"),
    ("GamepadLeftShoulder", "LB"),
    ("GamepadRightShoulder", "RB"),
    ("GamepadLTrigger", "LT"),
    ("GamepadRTrigger", "RT"),
    ("GamepadBack", "Back"),
    ("GamepadStart", "Start"),
    ("GamepadLeftThumb", "L3"),
    ("GamepadRightThumb", "R3"),
];

/// Los mismos botones como se llaman en un mando de PlayStation (✕ ○ □ △ con los íconos de Phosphor).
const BOTONES_PLAYSTATION: [(&str, &str); 12] = [
    ("GamepadA", egui_phosphor::regular::X),
    ("GamepadB", egui_phosphor::regular::CIRCLE),
    ("GamepadX", egui_phosphor::regular::SQUARE),
    ("GamepadY", egui_phosphor::regular::TRIANGLE),
    ("GamepadLeftShoulder", "L1"),
    ("GamepadRightShoulder", "R1"),
    ("GamepadLTrigger", "L2"),
    ("GamepadRTrigger", "R2"),
    ("GamepadBack", "Share"),
    ("GamepadStart", "Options"),
    ("GamepadLeftThumb", "L3"),
    ("GamepadRightThumb", "R3"),
];

/// El último mando que se conectó es de PlayStation: los botones se muestran con sus nombres.
pub static ESTILO_PLAYSTATION: AtomicBool = AtomicBool::new(false);

/// Un botón del mando como se muestra: «A», «LB», «Cruceta ↑», «Joystick izq. ←» (o «L1»… en uno de
/// PlayStation).
fn etiqueta_boton(boton: &str) -> String {
    use egui_phosphor::regular::{ARROW_DOWN, ARROW_LEFT, ARROW_RIGHT, ARROW_UP};
    let flecha = |d: &str| match d {
        "Up" => ARROW_UP,
        "Down" => ARROW_DOWN,
        "Left" => ARROW_LEFT,
        _ => ARROW_RIGHT,
    };
    for (prefijo, nombre) in [("GamepadDpad", "Cruceta"), ("GamepadLStick", "Joystick izq."), ("GamepadRStick", "Joystick der.")] {
        if let Some(direccion) = boton.strip_prefix(prefijo) {
            return format!("{nombre} {}", flecha(direccion));
        }
    }
    let nombres = if ESTILO_PLAYSTATION.load(Ordering::Relaxed) { &BOTONES_PLAYSTATION } else { &BOTONES_MANDO };
    nombres.iter().find(|(n, _)| *n == boton).map_or_else(|| boton.trim_start_matches("Gamepad").to_string(), |(_, e)| e.to_string())
}

/// Un botón o una combinación del mando (`GamepadA`, `GamepadLeftShoulder + GamepadX`).
pub fn es_mando(tecla: &str) -> bool {
    tecla.starts_with("Gamepad")
}

/// Los botones de una combinación del mando.
fn partes(combinacion: &str) -> Vec<&str> {
    combinacion.split('+').map(str::trim).filter(|b| !b.is_empty()).collect()
}

/// Texto corto para mostrar la tecla en pantalla.
pub fn etiqueta(nombre: &str) -> String {
    if es_mando(nombre) {
        return partes(nombre).into_iter().map(etiqueta_boton).collect::<Vec<_>>().join(" + ");
    }
    match nombre {
        "Key_Space" => "Espacio".into(),
        "Key_Shift" => "Shift".into(),
        "Key_Control" => "Ctrl".into(),
        "Key_Alt" => "Alt".into(),
        "Key_QuoteLeft" => "`".into(),
        "Key_Return" => "Enter".into(),
        "Key_Escape" => "Esc".into(),
        "Key_Backspace" => "Borrar".into(),
        "LeftButton" => "Clic izq".into(),
        "RightButton" => "Clic der".into(),
        "MiddleButton" => "Rueda".into(),
        "XButton1" => "Lateral 1".into(),
        "XButton2" => "Lateral 2".into(),
        // Las fuentes de egui no traen las flechas (↑↓←→): se usan las de Phosphor.
        "Key_Up" => egui_phosphor::regular::ARROW_UP.into(),
        "Key_Down" => egui_phosphor::regular::ARROW_DOWN.into(),
        "Key_Left" => egui_phosphor::regular::ARROW_LEFT.into(),
        "Key_Right" => egui_phosphor::regular::ARROW_RIGHT.into(),
        "" => "?".into(),
        otro => otro.strip_prefix("Key_").unwrap_or(otro).to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Motor: teclado y mouse -> toques
// ---------------------------------------------------------------------------------------------

const ID_APUNTAR: u64 = 2;
const ID_DISPARO: u64 = 3;
const ID_MIRADA: u64 = 5;
/// El ojo de «Mirar alrededor» de la puntería.
const ID_OJO: u64 = 6;
const ID_NODO: u64 = 100;
/// Hasta dónde (en % del ancho) puede ir hacia la izquierda el dedo de la cámara sin que Free Fire lo
/// tome por el joystick de moverse: ese joystick responde a los dedos de la mitad izquierda, sin
/// importar dónde empezaron. 55 % como el ajuste «solo derecha» de BlueStacks. Si el ojo de la cámara
/// no está a la derecha, solo el borde de la pantalla.
fn limite_izquierdo(ancla_x: f64) -> f64 {
    if ancla_x >= 65.0 {
        55.0
    } else {
        0.0
    }
}

/// Dónde (en % del ancho) vuelve a bajar el dedo de la cámara tras pasar el límite de la izquierda:
/// cerca de la orilla derecha, para tener todo el ancho por delante.
const ANCLA_TRAS_IZQUIERDA: f64 = 92.0;

/// Con «Proteger el movimiento»: un dedo de cámara puesto más que esto se vuelve a poner al empezar a
/// moverse, y uno en riesgo, tras este rato sin mover el mouse.
const CAMARA_VIEJA: Duration = Duration::from_secs(2);
const CAMARA_QUIETA: Duration = Duration::from_millis(300);
/// Bit de `tweaks`: la posición se calcula desde el ancla con el total acumulado y la curva en X.
const MODO_ABSOLUTO: u32 = 0x4000;
/// Los demás bits de `tweaks` («Ajustes» de BlueStacks) que ZYKRO hace como BlueStacks 5.22
/// (`ImapRtPan`, ver docs/investigacion.md). Sin ninguno, el dedo vuelve a empezar en X, Y al salirse
/// de la pantalla.
const RECENTRAR_SIEMPRE: u32 = 0x1;
const SIN_RECENTRAR: u32 = 0x2;
const SOLO_DERECHA: u32 = 0x4;
const LIMITAR_ENVIOS: u32 = 0x8;
const RANGO_POR_ORILLA: u32 = 0x10;
/// A píxeles enteros de la ventana de BlueStacks.
const REDONDEAR: u32 = 0x40;
const RECENTRAR_QUIETO: u32 = 0x80;
const SOLO_ABAJO: u32 = 0x400;
const PAUSA_RECENTRAR: u32 = 0x800;
const LIMITES: u32 = 0x2000;
/// Alto de la imagen de BlueStacks maximizado en una pantalla de 1920×1080. BlueStacks mide el
/// movimiento del mouse en píxeles de su ventana y lo pasa a porcentaje de la pantalla de Android:
/// con este tamaño fijo la cámara va como allá, sin depender de la resolución de Android ni del
/// tamaño de la ventana de ZYKRO (en BlueStacks va más lenta cuanto más grande es la ventana).
const ALTO_BLUESTACKS: f64 = 1000.0;
/// Con el cursor a esta distancia del personaje (en altos de pantalla), la habilidad MOBA apunta al
/// máximo de su radio.
const ALCANCE_HABILIDAD: f32 = 0.35;

/// Los dedos de cada control: el control `i` usa `ID_NODO + i·32 + k`.
fn dedo(i: usize, k: u64) -> u64 {
    ID_NODO + i as u64 * 32 + k
}

/// Dedo de la cámara, como BlueStacks: se baja en `startPos`, cada movimiento recalcula la posición
/// desde ahí con todo lo que se movió el mouse y queda puesto mientras dure la puntería. Mirando
/// alrededor es el dedo del ojo.
struct Apunte {
    dedo: u64,
    /// Donde se bajó el dedo, en % de la pantalla.
    ancla: (f64, f64),
    /// Cuentas del mouse (o del joystick) desde que se bajó el dedo o volvió a empezar, ya por la
    /// sensibilidad de cada uno: así se pueden mezclar sin saltos.
    acumulado: (f64, f64),
    /// Último punto mandado, en píxeles de Android.
    punto: (i32, i32),
    /// `false` mientras espera para volver a bajar (`PAUSA_RECENTRAR`).
    abajo: bool,
    /// Cuándo bajó o volvió a empezar por última vez.
    desde: Instant,
    /// Último envío (`LIMITAR_ENVIOS`).
    envio: Instant,
    /// Desde cuándo y cuánto se movió el mouse (`RECENTRAR_QUIETO`).
    quieto: (Instant, f64),
}

impl Apunte {
    fn nuevo(dedo: u64, ancla: (f64, f64), punto: (i32, i32)) -> Apunte {
        let ahora = Instant::now();
        Apunte { dedo, ancla, acumulado: (0.0, 0.0), punto, abajo: true, desde: ahora, envio: ahora, quieto: (ahora, 0.0) }
    }
}

struct Disparo {
    punto: Vec2,
    ultimo_ascenso: Option<Instant>,
}

impl Disparo {
    /// La reducción se desvanece hasta una diagonal de 45°. Un reporte de una sola cuenta lateral
    /// inmediatamente después de subir también puede ser parte del mismo arrastre.
    fn factor_horizontal(&mut self, delta: Vec2, intensidad: f64, ahora: Instant) -> f64 {
        let subida = -delta.y;
        let lateral = delta.x.abs();
        if subida > lateral {
            self.ultimo_ascenso = Some(ahora);
            return 1.0 - intensidad * (1.0 - f64::from(lateral / subida));
        }
        if subida == 0.0 && lateral <= 1.0
            && self.ultimo_ascenso.is_some_and(|ascenso| ahora - ascenso <= Duration::from_millis(8))
        {
            return 1.0 - intensidad;
        }
        self.ultimo_ascenso = None;
        1.0
    }
}

/// La cámara de BlueStacks (ver `Motor::mover`).
struct Camara {
    curva: bool,
    ancho_bs: f64,
}

impl Camara {
    /// Dónde va el dedo (en % de la pantalla) con `acumulado` (cuentas por sensibilidad) desde `ancla`.
    fn posicion(&self, ancla: (f64, f64), acumulado: (f64, f64)) -> (f64, f64) {
        let dx = if self.curva { curva::horizontal(acumulado.0) } else { acumulado.0 };
        (ancla.0 + dx / self.ancho_bs * 100.0, ancla.1 + acumulado.1 / ALTO_BLUESTACKS * 100.0)
    }
}

/// De % de la pantalla a píxeles de Android, truncando hacia cero como SwagPlayer.
fn a_pixeles(p: (f64, f64), w: f32, h: f32) -> (i32, i32) {
    ((p.0 / 100.0 * w as f64) as i32, (p.1 / 100.0 * h as f64) as i32)
}

/// Si el dedo en `p` (en %) puede seguir donde está; si no, vuelve a empezar en el ancla. Como
/// BlueStacks: con `SOLO_DERECHA` no pasa del 55 % hacia la izquierda y con `SOLO_ABAJO` del 50 %
/// hacia arriba; con `RANGO_POR_ORILLA` llega a 1.2 veces la distancia a la orilla más lejana (solo
/// a lo ancho); sin nada, hasta las orillas de la pantalla, y con `SIN_RECENTRAR`, adonde sea.
fn en_pantalla(tweaks: u32, p: (f64, f64), ancla: (f64, f64)) -> bool {
    if tweaks & (SOLO_DERECHA | SOLO_ABAJO) != 0 {
        let x_min = if tweaks & SOLO_DERECHA != 0 { 55.0 } else { 0.0 };
        let y_min = if tweaks & SOLO_ABAJO != 0 { 50.0 } else { 0.0 };
        (x_min..=100.0).contains(&p.0) && (y_min..=100.0).contains(&p.1)
    } else if tweaks & RANGO_POR_ORILLA != 0 {
        let lejos = if ancla.0 <= 50.0 { 100.0 - ancla.0 } else { ancla.0 };
        (p.0 - ancla.0).abs() <= lejos * 1.2
    } else {
        tweaks & SIN_RECENTRAR != 0 || ((0.0..=100.0).contains(&p.0) && (0.0..=100.0).contains(&p.1))
    }
}

/// «Aceleración del mouse» de BlueStacks (`getPointerFromMouseData`): imita «Mejorar la precisión
/// del puntero» de Windows con su curva (`SmoothMouseXCurve`/`SmoothMouseYCurve` del registro; aquí,
/// la de fábrica de Windows 7 en adelante). Va eje por eje con cada reporte del mouse:
/// `v = |cuentas| / 3.5`, se interpola en la curva y sale `⌈f(v) · 96 / 150⌉` con el mismo signo.
/// Pasado el último punto (más de 140 cuentas en un reporte) BlueStacks devuelve 0; aquí sigue la
/// última recta.
fn acelerar(cuentas: f32) -> f32 {
    const X: [f64; 5] = [0.0, 28181.0 / 65536.0, 1.25, 252969.0 / 65536.0, 40.0];
    const Y: [f64; 5] = [0.0, 70141.0 / 65536.0, 4.140625, 18.984375, 443.75];
    let v = (cuentas as f64).abs() / 3.5;
    if v == 0.0 {
        return 0.0;
    }
    let i = (1..X.len()).find(|&i| v <= X[i]).unwrap_or(X.len() - 1);
    let f = Y[i - 1] + (Y[i] - Y[i - 1]) / (X[i] - X[i - 1]) * (v - X[i - 1]);
    ((f * 96.0 / 150.0).ceil() as f32).copysign(cuentas)
}

/// Lo que hace una combinación del mando.
#[derive(Clone, PartialEq)]
enum Destino {
    /// Presionar la tecla de un control (o el botón del mando que tiene en vez de tecla).
    Tecla(String),
    Iniciar,
    Suspender,
    Mirar,
    Disparar,
}

/// Zona muerta del joystick de un D-pad (de 0 a 1).
const ZONA_MUERTA_DPAD: f32 = 0.15;

/// El joystick sin la zona muerta (radial): de 0 en su orilla a 1 en el tope.
fn sin_zona_muerta(p: Vec2, zona: f32) -> Vec2 {
    let zona = zona.clamp(0.0, 0.95);
    let largo = p.length();
    if largo <= zona {
        return Vec2::ZERO;
    }
    p / largo * ((largo - zona) / (1.0 - zona)).min(1.0)
}

/// «Mirar alrededor» de la puntería, como BlueStacks: al presionar su tecla se levanta el dedo de la
/// cámara y 100 ms después baja otro en el ojo, que el mouse arrastra; al soltarla se levanta y la
/// cámara vuelve a bajar con el primer movimiento pasados 50 ms.
#[derive(Clone, Copy, PartialEq)]
enum Mirar {
    Bajando(Instant),
    Mirando,
    Volviendo(Instant),
}

/// Toque programado (doble toque, varios toques, deslizar).
struct Pendiente {
    cuando: Instant,
    accion: u8,
    dedo: u64,
    x: i32,
    y: i32,
}

/// Un D-pad con dedo: dónde está y hacia dónde va.
struct MovDpad {
    actual: (f32, f32),
    objetivo: (f32, f32),
    /// Hasta cuándo espera (tiempo de activación).
    desde: Instant,
    /// Todavía no llegó la primera vez (usa la velocidad de activación).
    primero: bool,
}

/// La mirada libre en curso (control «Mirada libre»): su control y el dedo.
struct Mirada {
    nodo: usize,
    ancla: (f32, f32),
    punto: (f32, f32),
    /// Llegó a la orilla: el dedo vuelve al ojo a esta hora.
    vuelve: Option<Instant>,
}

struct MovDeslizar {
    actual: (f32, f32),
    objetivo: (f32, f32),
}

struct MovZoom {
    nodo: usize,
    /// Media distancia entre los dos dedos (píxeles).
    separacion: f32,
    /// +1 acercar, −1 alejar, 0 quieto (con las teclas).
    direccion: f32,
    /// Hacia dónde va con la rueda.
    objetivo: Option<f32>,
    desde: Instant,
    soltar: Option<Instant>,
}

struct MovMoba {
    nodo: usize,
    /// Cuándo se levanta el dedo (`None` mientras el clic derecho siga presionado).
    hasta: Option<Instant>,
}

struct MovRotar {
    angulo: f32,
    direccion: f32,
    desde: Instant,
}

#[derive(Default)]
struct MovBorde {
    actual: Option<(f32, f32)>,
    en_orilla: Option<Instant>,
    espera: Option<Instant>,
}

/// Una parte de un script corriendo.
struct Ejecucion {
    nodo: usize,
    comandos: Vec<script::Comando>,
    pc: usize,
    espera: Instant,
    /// Inicio y vueltas que faltan de cada `loop` abierto (`None` = hasta soltar la tecla).
    bucles: Vec<(usize, Option<u32>)>,
}

pub struct Motor {
    pub mapa: Option<Mapa>,
    pub paquete: String,
    /// Modo puntería: el mouse mueve la cámara con el cursor bloqueado.
    apuntando: bool,
    aviso_punteria: Option<String>,
    pausa: bool,
    /// El juego muestra un menú (la mochila, los ajustes…): la puntería espera (`inteligente.rs`).
    pausa_pantalla: bool,
    /// El usuario tocó la puntería a mano: el detector de pantalla tiene que dejar de mandar.
    anular_pantalla: bool,
    presionadas: HashMap<String, bool>,
    apunte: Option<Apunte>,
    /// Dedo en el botón de disparo mientras se mantiene presionado.
    disparo: Option<Disparo>,
    activos: HashMap<u64, (i32, i32)>,
    pendientes: Vec<Pendiente>,
    /// Canal de control y tamaño de pantalla, para el hilo que lee el mouse directo.
    salida: Option<(Control, f32, f32)>,
    dpads: HashMap<usize, MovDpad>,
    /// Próximo toque de los «toques repetidos» que siguen mientras la tecla esté presionada.
    repetidos: HashMap<usize, Instant>,
    mirada: Option<Mirada>,
    mirar: Option<Mirar>,
    /// Botones del mando presionados y las combinaciones que están haciendo algo.
    mando: HashSet<String>,
    combos: Vec<String>,
    /// Dónde está el joystick de cada D-pad que se mueve con uno (ya sin la zona muerta).
    palancas: HashMap<usize, Vec2>,
    scripts: Vec<Ejecucion>,
    /// Dedos que tiene puestos cada script con `touch` (y si tiene el del mouse).
    dedos_script: HashMap<usize, usize>,
    deslizar: HashMap<usize, MovDeslizar>,
    zoom: Option<MovZoom>,
    moba: Option<MovMoba>,
    /// Habilidad MOBA apuntando (rápida o manual).
    habilidad: Option<usize>,
    rotar: HashMap<usize, MovRotar>,
    borde: MovBorde,
    /// Dónde está el cursor libre, en píxeles de Android.
    puntero: Option<(f32, f32)>,
    ultimo_tick: Instant,
}

impl Motor {
    pub fn new() -> Motor {
        Motor {
            mapa: None,
            paquete: String::new(),
            apuntando: false,
            aviso_punteria: None,
            pausa: false,
            pausa_pantalla: false,
            anular_pantalla: false,
            presionadas: HashMap::new(),
            apunte: None,
            disparo: None,
            activos: HashMap::new(),
            pendientes: Vec::new(),
            salida: None,
            dpads: HashMap::new(),
            repetidos: HashMap::new(),
            mirada: None,
            mirar: None,
            mando: HashSet::new(),
            combos: Vec::new(),
            palancas: HashMap::new(),
            scripts: Vec::new(),
            dedos_script: HashMap::new(),
            deslizar: HashMap::new(),
            zoom: None,
            moba: None,
            habilidad: None,
            rotar: HashMap::new(),
            borde: MovBorde::default(),
            puntero: None,
            ultimo_tick: Instant::now(),
        }
    }

    pub fn fijar_salida(&mut self, ctl: Option<Control>, w: f32, h: f32) {
        self.salida = ctl.map(|c| (c, w, h));
    }

    /// Movimiento leído directo del mouse (hilo de raton.rs): un mensaje por cada reporte del mouse.
    pub fn mover_directo(&mut self, delta: Vec2) {
        if let Some((c, w, h)) = self.salida.clone() {
            self.mover(delta, &c, w, h);
        }
    }

    /// Clic leído directo del mouse (hilo de raton.rs).
    pub fn boton_directo(&mut self, boton: PointerButton, presionado: bool) {
        if let Some((c, w, h)) = self.salida.clone() {
            self.boton(boton, presionado, &c, w, h);
        }
    }

    pub fn cambiar_app(&mut self, paquete: &str, ctl: Option<&Control>, w: f32, h: f32) {
        if paquete == self.paquete {
            return;
        }
        if let Some(c) = ctl {
            self.soltar_todo(c, w, h);
        }
        self.paquete = paquete.to_string();
        self.mapa = Mapa::cargar(paquete);
        self.apuntando = false;
        self.aviso_punteria = None;
    }

    /// El cursor tiene que estar bloqueado: puntería activa y sin pausa, o mirada libre con el mouse.
    pub fn cursor_bloqueado(&self) -> bool {
        let mirando = self.mirada.as_ref().is_some_and(|m| !self.mirada_con_teclado(m));
        mirando || self.punteria_bloquea_cursor()
    }

    /// La puntería está en pausa: con la tecla de suspender, o porque el juego muestra un menú.
    fn en_pausa(&self) -> bool {
        self.pausa || self.pausa_pantalla
    }

    /// Si el usuario activó o desactivó la puntería a mano desde la última vez (una sola vez).
    pub fn tomar_anulacion_pantalla(&mut self) -> bool {
        std::mem::take(&mut self.anular_pantalla)
    }

    /// «Pantalla inteligente» activada en este juego.
    pub fn inteligente_activada(&self) -> bool {
        self.mapa.as_ref().and_then(|m| m.raton.as_ref()).is_some_and(|r| r.inteligente)
    }

    /// El juego muestra (o dejó de mostrar) un menú: la puntería se pausa y el cursor queda libre.
    pub fn pantalla_de_menu(&mut self, en_menu: bool, ctl: &Control, w: f32, h: f32) {
        if self.pausa_pantalla == en_menu {
            return;
        }
        self.pausa_pantalla = en_menu;
        crate::diagnostico::anotar(format_args!("P {}", en_menu as u8));
        if en_menu && self.apuntando {
            self.soltar_apunte(ctl, w, h);
        }
    }

    pub fn punteria_bloquea_cursor(&self) -> bool {
        self.apuntando && !self.en_pausa() && self.mapa.as_ref().is_some_and(|m| m.raton.is_some())
    }

    fn mirada_con_teclado(&self, m: &Mirada) -> bool {
        let nodo = self.mapa.as_ref().and_then(|mapa| mapa.nodos.get(m.nodo));
        matches!(nodo, Some(Nodo::MiradaLibre(n)) if n.teclado)
    }

    /// Una habilidad MOBA manual está apuntando: el próximo clic izquierdo es para lanzarla.
    pub fn captura_clic(&self) -> bool {
        let modo = self.habilidad.and_then(|i| match self.mapa.as_ref()?.nodos.get(i) {
            Some(Nodo::MobaHabilidad(h)) => Some(h.modo),
            _ => None,
        });
        modo == Some(2)
    }

    /// El punto de mira a dibujar, si se está apuntando y lo tiene activado.
    pub fn mira(&self) -> Option<Mira> {
        let raton = self.mapa.as_ref()?.raton.as_ref()?;
        (self.apuntando && !self.en_pausa() && raton.mira.enabled).then(|| raton.mira.clone())
    }

    fn tocar(&mut self, ctl: &Control, accion: u8, dedo: u64, x: i32, y: i32, w: f32, h: f32) {
        ctl.toque(accion, dedo, x, y, w as u16, h as u16);
        if accion == SOLTAR {
            self.activos.remove(&dedo);
        } else {
            self.activos.insert(dedo, (x, y));
        }
    }

    fn tocar_f(&mut self, ctl: &Control, accion: u8, dedo: u64, p: (f32, f32), w: f32, h: f32) {
        self.tocar(ctl, accion, dedo, p.0 as i32, p.1 as i32, w, h);
    }

    /// Levanta un dedo si está puesto.
    fn levantar(&mut self, ctl: &Control, dedo: u64, w: f32, h: f32) {
        if let Some((x, y)) = self.activos.get(&dedo).copied() {
            self.tocar(ctl, SOLTAR, dedo, x, y, w, h);
        }
    }

    /// Un toque corto (baja ya y sube en 30 ms).
    fn toque_corto(&mut self, ctl: &Control, dedo: u64, p: (f32, f32), w: f32, h: f32) {
        self.tocar_f(ctl, BAJAR, dedo, p, w, h);
        self.programar(Instant::now() + Duration::from_millis(30), SOLTAR, dedo, p.0 as i32, p.1 as i32);
    }

    /// Suelta todos los dedos (al apagar el mapeo, abrir el editor o perder el foco).
    pub fn soltar_todo(&mut self, ctl: &Control, w: f32, h: f32) {
        for (dedo, (x, y)) in std::mem::take(&mut self.activos) {
            ctl.toque(SOLTAR, dedo, x, y, w as u16, h as u16);
        }
        self.presionadas.clear();
        self.apunte = None;
        self.disparo = None;
        self.pendientes.clear();
        self.pausa = false;
        self.pausa_pantalla = false;
        self.dpads.clear();
        self.repetidos.clear();
        self.mirada = None;
        self.mirar = None;
        self.mando.clear();
        self.combos.clear();
        self.palancas.clear();
        self.scripts.clear();
        self.dedos_script.clear();
        self.deslizar.clear();
        self.zoom = None;
        self.moba = None;
        self.habilidad = None;
        self.rotar.clear();
        self.borde = MovBorde::default();
    }

    /// Procesa una tecla (o botón del mouse). Devuelve `true` si está mapeada.
    pub fn tecla(&mut self, nombre: &str, presionada: bool, repeticion: bool, ctl: &Control, w: f32, h: f32) -> bool {
        self.tecla_mapeada(nombre, nombre, presionada, repeticion, ctl, w, h)
    }

    fn tecla_mapeada(&mut self, nombre: &str, origen: &str, presionada: bool, repeticion: bool, ctl: &Control, w: f32, h: f32) -> bool {
        let Some(mapa) = self.mapa.clone() else { return false };
        if repeticion {
            return self.presionadas.contains_key(nombre) || nombre == mapa.cambio;
        }
        crate::diagnostico::anotar(format_args!("K {nombre} {}", presionada as u8));
        if presionada {
            self.presionadas.insert(nombre.to_string(), true);
        } else {
            self.presionadas.remove(nombre);
        }
        let px = |p: Punto| ((p.x * w) as i32, (p.y * h) as i32);
        let pf = |p: Punto| (p.x * w, p.y * h);
        let mut usada = false;

        if nombre == mapa.cambio && mapa.raton.is_some() {
            if presionada {
                self.alternar_punteria(Some(origen), ctl, w, h);
            }
            return true;
        }
        if let Some(r) = &mapa.raton {
            // Suspender mientras se mantiene presionada (BlueStacks la ignora mirando alrededor).
            if r.tecla_pausa.as_deref() == Some(nombre) {
                if !matches!(self.mirar, Some(Mirar::Bajando(_) | Mirar::Mirando)) {
                    self.pausa = presionada && self.apuntando;
                    if self.pausa {
                        self.soltar_apunte(ctl, w, h);
                    }
                }
                usada = true;
            }
            // Mirar alrededor dentro de la puntería: mientras se mantiene presionada, el mouse
            // arrastra el ojo en vez de la cámara.
            if r.mirada_tecla.as_deref() == Some(nombre) && r.mirada_pos.is_some() {
                if self.apuntando && !self.en_pausa() {
                    if presionada {
                        self.empezar_mirar(ctl, w, h);
                    } else {
                        self.terminar_mirar(ctl, w, h);
                    }
                }
                usada = true;
            }
        }
        let ctrl = self.presionadas.contains_key("Key_Control");

        for (i, nodo) in mapa.nodos.iter().enumerate() {
            match nodo {
                Nodo::Clic(c, doble) if c.key == nombre => {
                    usada = true;
                    let (x, y) = px(c.pos);
                    if presionada {
                        // Los botones de la izquierda (correr) están sobre la zona de moverse.
                        let volver = c.pos.x < 0.5 && self.soltar_camara_para_mover(ctl, w, h);
                        self.tocar(ctl, BAJAR, dedo(i, 0), x, y, w, h);
                        if volver {
                            self.volver_camara(ctl, w, h);
                        }
                        if *doble {
                            self.tocar(ctl, SOLTAR, dedo(i, 0), x, y, w, h);
                            let t = Instant::now() + Duration::from_millis(70);
                            self.programar(t, BAJAR, dedo(i, 0), x, y);
                            self.programar(t + Duration::from_millis(40), SOLTAR, dedo(i, 0), x, y);
                        }
                        if c.cambia_modo {
                            self.alternar_punteria(Some(origen), ctl, w, h);
                        }
                    } else if !*doble {
                        self.tocar(ctl, SOLTAR, dedo(i, 0), x, y, w, h);
                    }
                }
                Nodo::Multi(m) if m.key == nombre => {
                    usada = true;
                    if presionada {
                        let mut t = Instant::now();
                        for paso in &m.pasos {
                            t += Duration::from_millis(paso.delay);
                            let (x, y) = px(paso.pos);
                            self.programar(t, BAJAR, dedo(i, 0), x, y);
                            self.programar(t + Duration::from_millis(30), SOLTAR, dedo(i, 0), x, y);
                        }
                    }
                }
                Nodo::Dpad(d) if [&d.arriba, &d.abajo, &d.izquierda, &d.derecha, &d.tecla1, &d.tecla2].iter().any(|k| !k.is_empty() && k.as_str() == nombre) => {
                    usada = true;
                    self.actualizar_dpad(i, d, ctl, w, h);
                }
                Nodo::Arrastre(a) if a.key == nombre => {
                    usada = true;
                    if presionada {
                        let (x0, y0) = px(a.inicio);
                        let (x1, y1) = px(a.fin);
                        self.tocar(ctl, BAJAR, dedo(i, 0), x0, y0, w, h);
                        let pasos = 10;
                        let total = (180.0 / a.velocidad.max(0.1)) as u64;
                        for k in 1..=pasos {
                            let f = k as f32 / pasos as f32;
                            let x = x0 + ((x1 - x0) as f32 * f) as i32;
                            let y = y0 + ((y1 - y0) as f32 * f) as i32;
                            let t = Instant::now() + Duration::from_millis(total * k / pasos);
                            self.programar(t, if k == pasos { SOLTAR } else { MOVER }, dedo(i, 0), x, y);
                        }
                    }
                }
                Nodo::Repetido(n) if n.key == nombre => {
                    usada = true;
                    let intervalo = Duration::from_secs_f32(1.0 / n.por_segundo.clamp(1.0, 30.0));
                    if presionada {
                        self.toque_corto(ctl, dedo(i, 0), pf(n.pos), w, h);
                        if n.hasta_soltar {
                            self.repetidos.insert(i, Instant::now() + intervalo);
                        } else {
                            let (x, y) = px(n.pos);
                            for k in 1..n.veces.max(1) {
                                let t = Instant::now() + intervalo * k;
                                self.programar(t, BAJAR, dedo(i, 0), x, y);
                                self.programar(t + Duration::from_millis(30), SOLTAR, dedo(i, 0), x, y);
                            }
                        }
                    } else {
                        self.repetidos.remove(&i);
                    }
                }
                Nodo::MiradaLibre(m) if m.key == nombre => {
                    usada = true;
                    if presionada {
                        self.empezar_mirada(i, pf(m.pos), ctl, w, h);
                    } else if self.mirada.as_ref().is_some_and(|x| x.nodo == i) {
                        self.terminar_mirada(ctl, w, h);
                    }
                }
                Nodo::MiradaLibre(m) if m.teclado && [&m.arriba, &m.abajo, &m.izquierda, &m.derecha].iter().any(|k| k.as_str() == nombre) => {
                    usada |= self.mirada.as_ref().is_some_and(|x| x.nodo == i);
                }
                Nodo::Script(sn) if sn.key == nombre => {
                    usada = true;
                    let (s, _) = script::leer(&sn.texto);
                    if presionada {
                        self.correr(i, s.presionar);
                    } else {
                        self.correr(i, s.soltar);
                    }
                }
                Nodo::Deslizar(d) if [&d.arriba, &d.abajo, &d.izquierda, &d.derecha].iter().any(|k| !k.is_empty() && k.as_str() == nombre) => {
                    usada = true;
                    if presionada {
                        let dir = if nombre == d.arriba {
                            (0.0, -1.0)
                        } else if nombre == d.abajo {
                            (0.0, 1.0)
                        } else if nombre == d.izquierda {
                            (-1.0, 0.0)
                        } else {
                            (1.0, 0.0)
                        };
                        let inicio = pf(d.pos);
                        self.levantar(ctl, dedo(i, 0), w, h);
                        self.tocar_f(ctl, BAJAR, dedo(i, 0), inicio, w, h);
                        let objetivo = (inicio.0 + dir.0 * d.radio * h, inicio.1 + dir.1 * d.radio * h);
                        self.deslizar.insert(i, MovDeslizar { actual: inicio, objetivo });
                    } else if self.deslizar.remove(&i).is_some() || d.mantener {
                        self.levantar(ctl, dedo(i, 0), w, h);
                    }
                }
                Nodo::Zoom(z) => {
                    let mod_ok = z.modificador.is_empty() || self.presionadas.contains_key(z.modificador.as_str());
                    let acercar = nombre == z.acercar || (!z.exclusivo && ctrl && nombre == "Key_Equal");
                    let alejar = nombre == z.alejar || (!z.exclusivo && ctrl && nombre == "Key_Minus");
                    if (acercar || alejar) && mod_ok {
                        usada = true;
                        if presionada {
                            self.empezar_zoom(i, z, ctl, w, h);
                            if let Some(zm) = &mut self.zoom {
                                zm.direccion = if acercar { 1.0 } else { -1.0 };
                                zm.objetivo = None;
                                zm.desde = Instant::now();
                                zm.soltar = None;
                            }
                        } else if let Some(zm) = &mut self.zoom {
                            zm.direccion = 0.0;
                            zm.soltar = Some(Instant::now() + Duration::from_millis(z.espera_ms));
                        }
                    }
                }
                Nodo::MobaDpad(m) if nombre == "RightButton" => {
                    usada = true;
                    if presionada {
                        self.moba = Some(MovMoba { nodo: i, hasta: None });
                        self.mover_moba(i, m, ctl, w, h);
                    } else if let Some(mv) = &mut self.moba {
                        // Sigue andando lo que tardaría el personaje en llegar al punto del clic.
                        let (hx, hy) = pf(m.heroe);
                        let (cx, cy) = self.puntero.unwrap_or((hx, hy));
                        let segundos = ((cx - hx).hypot(cy - hy) / (m.velocidad_heroe.max(0.05) * h)).clamp(0.05, 5.0);
                        mv.hasta = Some(Instant::now() + Duration::from_secs_f32(segundos));
                    }
                }
                Nodo::MobaDpad(m) if !m.cancelar.is_empty() && nombre == m.cancelar => {
                    usada = true;
                    if presionada {
                        self.parar_moba(ctl, w, h);
                    }
                }
                Nodo::MobaHabilidad(hb) if hb.key == nombre => {
                    usada = true;
                    match (hb.modo, presionada) {
                        (1, true) => {
                            self.toque_corto(ctl, dedo(i, 0), pf(hb.pos), w, h);
                            if hb.detener_dpad {
                                self.parar_moba(ctl, w, h);
                            }
                        }
                        (0 | 2, true) => {
                            self.levantar(ctl, dedo(i, 0), w, h);
                            self.tocar_f(ctl, BAJAR, dedo(i, 0), pf(hb.pos), w, h);
                            self.habilidad = Some(i);
                            self.apuntar_habilidad(i, hb, ctl, w, h);
                        }
                        // Rápida: se lanza al soltar la tecla.
                        (0, false) if self.habilidad == Some(i) => self.lanzar(i, hb.detener_dpad, ctl, w, h),
                        _ => {}
                    }
                }
                Nodo::MobaHabilidad(hb) if !hb.cancelar.is_empty() && nombre == hb.cancelar && self.habilidad == Some(i) => {
                    usada = true;
                    if presionada {
                        // Se arrastra la habilidad al botón de cancelar del juego antes de soltarla.
                        if let Some(c) = hb.cancelar_pos {
                            self.tocar_f(ctl, MOVER, dedo(i, 0), pf(c), w, h);
                        }
                        self.levantar(ctl, dedo(i, 0), w, h);
                        self.habilidad = None;
                    }
                }
                Nodo::Rotar(r) if nombre == r.horario || nombre == r.antihorario => {
                    usada = true;
                    if presionada {
                        let direccion = if nombre == r.horario { 1.0 } else { -1.0 };
                        let angulo = self.rotar.get(&i).map_or(r.angulo, |m| m.angulo);
                        let p = punto_circulo(pf(r.pos), r.radio * h, angulo);
                        if !self.activos.contains_key(&dedo(i, 0)) {
                            self.tocar_f(ctl, BAJAR, dedo(i, 0), p, w, h);
                        }
                        self.rotar.insert(i, MovRotar { angulo, direccion, desde: Instant::now() + Duration::from_millis(r.activacion_ms) });
                    } else if self.rotar.remove(&i).is_some() {
                        self.levantar(ctl, dedo(i, 0), w, h);
                    }
                }
                _ => {}
            }
        }
        usada
    }

    /// Botones del mouse. Con la puntería activa, el clic izquierdo dispara; con una habilidad MOBA
    /// manual apuntando, la lanza.
    pub fn boton(&mut self, boton: PointerButton, presionado: bool, ctl: &Control, w: f32, h: f32) -> bool {
        let nombre = nombre_boton(boton);
        if boton == PointerButton::Primary && self.disparar(presionado, ctl, w, h) {
            return true;
        }
        if boton == PointerButton::Primary && self.captura_clic() {
            if presionado {
                if let Some(i) = self.habilidad {
                    let detener = matches!(self.mapa.as_ref().and_then(|m| m.nodos.get(i)), Some(Nodo::MobaHabilidad(hb)) if hb.detener_dpad);
                    self.lanzar(i, detener, ctl, w, h);
                }
            }
            return true;
        }
        self.tecla(nombre, presionado, false, ctl, w, h)
    }

    /// El dedo de disparo de la puntería (clic izquierdo o el botón del mando). Devuelve si lo usó.
    fn disparar(&mut self, presionado: bool, ctl: &Control, w: f32, h: f32) -> bool {
        let bajando_ojo = matches!(self.mirar, Some(Mirar::Bajando(_)));
        if !self.cursor_bloqueado() || self.mirada.is_some() || bajando_ojo {
            return false;
        }
        let disparo = self.mapa.as_ref().and_then(|m| m.raton.as_ref()).filter(|r| r.disparo_con_clic).and_then(|r| r.disparo);
        let Some(p) = disparo else { return false };
        crate::diagnostico::anotar(format_args!("F {}", presionado as u8));
        if presionado && self.disparo.is_none() {
            // Como SwagPlayer: el dedo de disparo se queda quieto y la cámara sigue moviéndose (subir
            // el mouse mientras disparas levanta la mira).
            let pos = Vec2::new(p.x * w, p.y * h);
            self.tocar(ctl, BAJAR, ID_DISPARO, pos.x as i32, pos.y as i32, w, h);
            self.disparo = Some(Disparo { punto: pos, ultimo_ascenso: None });
        } else if !presionado {
            if let Some(Disparo { punto: pos, .. }) = self.disparo.take() {
                self.tocar(ctl, SOLTAR, ID_DISPARO, pos.x as i32, pos.y as i32, w, h);
            }
        }
        true
    }

    /// El mapa usa el mando (botones en sus controles, el joystick del D-pad o la pestaña «Gamepad» de
    /// la puntería): entonces el mando es del mapeo y no le llega a Android.
    pub fn usa_mando(&self) -> bool {
        let Some(mapa) = self.mapa.as_ref() else { return false };
        mapa.raton.as_ref().is_some_and(|r| !r.mando.vacio())
            || mapa.nodos.iter().any(|n| {
                matches!(n, Nodo::Dpad(d) if !d.stick.is_empty()) || (0..n.teclas().len()).any(|k| !n.mando_de(k).is_empty())
            })
    }

    /// Algún joystick mueve algo (la cámara o un D-pad): el hilo del mando avisa cada 10 ms.
    pub fn usa_joystick(&self) -> bool {
        let Some(mapa) = self.mapa.as_ref() else { return false };
        mapa.raton.as_ref().is_some_and(|r| !r.mando.stick.is_empty()) || mapa.nodos.iter().any(|n| matches!(n, Nodo::Dpad(d) if !d.stick.is_empty()))
    }

    /// Las combinaciones del mando que tiene el mapa.
    fn combinaciones(&self) -> Vec<String> {
        let Some(mapa) = self.mapa.as_ref() else { return Vec::new() };
        let mut lista: Vec<String> = Vec::new();
        if let Some(m) = mapa.raton.as_ref().map(|r| &r.mando) {
            lista.extend([&m.iniciar, &m.suspender, &m.mirar, &m.disparar].into_iter().cloned());
        }
        for n in &mapa.nodos {
            lista.extend((0..n.teclas().len()).map(|k| n.mando_de(k).to_string()));
        }
        lista.retain(|c| !c.is_empty());
        lista.sort();
        lista.dedup();
        lista
    }

    /// Lo que hace una combinación del mando: las teclas de los controles que la tienen (con
    /// `tecla`, como si se presionaran) y lo de la pestaña «Gamepad» de la puntería.
    fn destinos(&self, combinacion: &str) -> Vec<Destino> {
        let Some(mapa) = self.mapa.as_ref() else { return Vec::new() };
        let mut lista = Vec::new();
        if let Some(m) = mapa.raton.as_ref().map(|r| &r.mando) {
            for (boton, destino) in [(&m.iniciar, Destino::Iniciar), (&m.suspender, Destino::Suspender), (&m.mirar, Destino::Mirar), (&m.disparar, Destino::Disparar)] {
                if boton == combinacion {
                    lista.push(destino);
                }
            }
        }
        for n in &mapa.nodos {
            for (k, tecla) in n.teclas().into_iter().enumerate() {
                let destino = Destino::Tecla(tecla.clone());
                if !tecla.is_empty() && n.mando_de(k) == combinacion && !lista.contains(&destino) {
                    lista.push(destino);
                }
            }
        }
        lista
    }

    fn hacer(&mut self, destino: Destino, combinacion: &str, presionado: bool, ctl: &Control, w: f32, h: f32) {
        match destino {
            Destino::Tecla(tecla) => {
                self.tecla_mapeada(&tecla, combinacion, presionado, false, ctl, w, h);
            }
            Destino::Iniciar => {
                if presionado {
                    self.alternar_punteria(Some(combinacion), ctl, w, h);
                }
            }
            Destino::Suspender => {
                if !matches!(self.mirar, Some(Mirar::Bajando(_) | Mirar::Mirando)) {
                    self.pausa = presionado && self.apuntando;
                    if self.pausa {
                        self.soltar_apunte(ctl, w, h);
                    }
                }
            }
            Destino::Mirar => {
                let hay_ojo = self.mapa.as_ref().and_then(|m| m.raton.as_ref()).is_some_and(|r| r.mirada_pos.is_some());
                if hay_ojo && self.apuntando && !self.en_pausa() {
                    if presionado {
                        self.empezar_mirar(ctl, w, h);
                    } else {
                        self.terminar_mirar(ctl, w, h);
                    }
                }
            }
            Destino::Disparar => {
                self.disparar(presionado, ctl, w, h);
            }
        }
    }

    /// Un botón del mando (`GamepadA`, `GamepadRightThumb`… como en BlueStacks). Al presionarlo, hace
    /// lo de las combinaciones que tienen ese botón y ya están completas, solo las más largas: con LB
    /// presionado, X hace lo de «LB + X» y no lo de «X». Al soltarlo, se sueltan las que lo tenían.
    pub fn boton_mando(&mut self, nombre: &str, presionado: bool) {
        let Some((ctl, w, h)) = self.salida.clone() else { return };
        if presionado {
            if !self.mando.insert(nombre.to_string()) {
                return;
            }
            let completas: Vec<String> = self
                .combinaciones()
                .into_iter()
                .filter(|c| {
                    let botones = partes(c);
                    botones.contains(&nombre) && botones.iter().all(|b| self.mando.contains(*b))
                })
                .collect();
            let largo = completas.iter().map(|c| partes(c).len()).max();
            for c in completas.into_iter().filter(|c| Some(partes(c).len()) == largo) {
                if !self.combos.contains(&c) {
                    for destino in self.destinos(&c) {
                        self.hacer(destino, &c, true, &ctl, w, h);
                    }
                    self.combos.push(c);
                }
            }
        } else {
            self.mando.remove(nombre);
            let (sueltas, siguen): (Vec<String>, Vec<String>) = std::mem::take(&mut self.combos).into_iter().partition(|c| partes(c).contains(&nombre));
            self.combos = siguen;
            for c in sueltas {
                for destino in self.destinos(&c) {
                    self.hacer(destino, &c, false, &ctl, w, h);
                }
            }
        }
    }

    /// Los dos joysticks del mando, cada 10 ms (de −1 a 1, Y hacia abajo, sin zona muerta). El de la
    /// pestaña «Gamepad» de la puntería gira la cámara como BlueStacks: como mover el mouse
    /// `palanca × 20` cuentas, con la sensibilidad del mando. El de un D-pad pone su dedo tan lejos
    /// como lo inclines.
    pub fn joysticks(&mut self, izquierdo: Vec2, derecho: Vec2) {
        let Some((ctl, w, h)) = self.salida.clone() else { return };
        let Some(mapa) = self.mapa.as_ref() else { return };
        // Solo lo que usa joystick (se llama cada 10 ms).
        let camara = mapa.raton.as_ref().filter(|r| !r.mando.stick.is_empty()).map(|r| (r.mando.clone(), r.ratio_y as f64));
        let dpads: Vec<(usize, Dpad)> = mapa
            .nodos
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match n {
                Nodo::Dpad(d) if !d.stick.is_empty() => Some((i, d.clone())),
                _ => None,
            })
            .collect();
        let palanca = |cual: &str| match cual {
            "LeftStick" => izquierdo,
            "RightStick" => derecho,
            _ => Vec2::ZERO,
        };
        if let Some((m, ratio_y)) = camara {
            let p = sin_zona_muerta(palanca(&m.stick), m.zona_muerta / 100.0);
            let delta = Vec2::new((p.x * 20.0).trunc(), (p.y * 20.0).trunc());
            if delta != Vec2::ZERO && self.apuntando && !self.en_pausa() {
                let sens = m.sens as f64;
                self.mover_camara(delta, (sens, sens * ratio_y), &ctl, w, h);
            }
        }
        for (i, d) in dpads {
            let p = sin_zona_muerta(palanca(&d.stick), ZONA_MUERTA_DPAD);
            if self.palancas.get(&i).copied().unwrap_or(Vec2::ZERO) != p {
                self.palancas.insert(i, p);
                self.actualizar_dpad(i, &d, &ctl, w, h);
            }
        }
    }

    /// Rueda del mouse (`pasos` > 0 hacia arriba). Devuelve si un control la usó (si no, desplaza
    /// donde está el cursor, como siempre).
    pub fn rueda(&mut self, pasos: f32, ctl: &Control, w: f32, h: f32) -> bool {
        let Some(mapa) = self.mapa.clone() else { return false };
        if pasos == 0.0 {
            return false;
        }
        for (i, nodo) in mapa.nodos.iter().enumerate() {
            match nodo {
                Nodo::Rueda(r) => {
                    let p = if pasos > 0.0 { r.arriba } else { r.abajo };
                    self.levantar(ctl, dedo(i, 0), w, h);
                    self.toque_corto(ctl, dedo(i, 0), (p.x * w, p.y * h), w, h);
                    return true;
                }
                Nodo::Desplazar(d) => {
                    // Rueda hacia arriba = el contenido baja = el dedo baja.
                    let inicio = (d.pos.x * w, d.pos.y * h);
                    let fin = (inicio.0, inicio.1 + pasos.signum() * d.amplitud * h);
                    let ms = (d.amplitud / d.velocidad.max(0.05) * 1000.0).clamp(30.0, 2000.0) as u64;
                    self.levantar(ctl, dedo(i, 0), w, h);
                    self.gesto(ctl, dedo(i, 0), &[inicio, fin], ms, w, h);
                    if d.exclusivo {
                        return true;
                    }
                }
                Nodo::Zoom(z) => {
                    if !z.modificador.is_empty() && !self.presionadas.contains_key(z.modificador.as_str()) {
                        continue;
                    }
                    self.empezar_zoom(i, z, ctl, w, h);
                    if let Some(zm) = &mut self.zoom {
                        let base = zm.objetivo.unwrap_or(zm.separacion);
                        zm.objetivo = Some((base + pasos.signum() * z.amplitud * h).clamp(0.02 * h, 0.45 * h));
                        zm.direccion = 0.0;
                        zm.soltar = None;
                    }
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Hay controles que usan la rueda del mouse.
    pub fn usa_rueda(&self) -> bool {
        self.mapa.as_ref().is_some_and(|m| m.nodos.iter().any(|n| matches!(n, Nodo::Rueda(_) | Nodo::Desplazar(_) | Nodo::Zoom(_))))
    }

    /// La rueda es solo para el mapeo (no desplaza donde está el cursor).
    pub fn rueda_exclusiva(&self) -> bool {
        self.mapa.as_ref().is_some_and(|m| {
            m.nodos.iter().any(|n| matches!(n, Nodo::Rueda(_) | Nodo::Zoom(_)) || matches!(n, Nodo::Desplazar(d) if d.exclusivo))
        })
    }

    /// Dónde está el cursor libre (en píxeles de Android), para los controles MOBA, el
    /// desplazamiento de borde y los scripts con `onMouseMove`.
    pub fn puntero(&mut self, pos: Option<(f32, f32)>, ctl: &Control, w: f32, h: f32) {
        let cambio = pos.is_some() && pos != self.puntero;
        self.puntero = pos;
        if cambio {
            self.mouse_movido(ctl, w, h);
        }
    }

    /// Con la tecla de un script con `onMouseMove` presionada, mover el mouse corre esa parte.
    fn mouse_movido(&mut self, _ctl: &Control, _w: f32, _h: f32) {
        let Some(mapa) = self.mapa.clone() else { return };
        for (i, nodo) in mapa.nodos.iter().enumerate() {
            if let Nodo::Script(sn) = nodo {
                if self.presionadas.contains_key(sn.key.as_str()) && !self.scripts.iter().any(|e| e.nodo == i && e.pc < e.comandos.len()) {
                    let (s, _) = script::leer(&sn.texto);
                    if !s.mover.is_empty() {
                        self.correr(i, s.mover);
                    }
                }
            }
        }
    }

    /// Movimiento del mouse con el cursor bloqueado: mueve la mirada libre si hay una, o si no la
    /// cámara, con la fórmula de BlueStacks (`delta` en cuentas crudas; detalles en
    /// docs/investigacion.md, «Cámara de BlueStacks»):
    ///
    /// ```text
    /// x = ancla_x + S(sensX · acumulado_x) / ancho_bs · W      S = curva::horizontal (sin MODO_ABSOLUTO, lineal)
    /// y = ancla_y + sensX · ratioY · acumulado_y / ALTO_BLUESTACKS · H
    /// ```
    ///
    /// SwagPlayer copió esta fórmula pero toma el resultado como píxeles de Android; BlueStacks, como
    /// píxeles de su ventana (`ancho_bs` × `ALTO_BLUESTACKS`, con la forma de la pantalla de Android).
    /// La curva `S` solo va en Free Fire, como en BlueStacks.
    ///
    /// Como en BlueStacks, el dedo no se levanta aunque el mouse se quede quieto (SwagPlayer lo
    /// levantaba tras `touchIdleTimeoutMs`, que aquí se ignora). Al salirse de la pantalla vuelve a
    /// empezar en el ancla, salvo con `SIN_RECENTRAR` (el 16450 de Free Fire lo tiene): ahí el dedo
    /// sigue fuera y Android lo acepta igual. Los demás bits de `tweaks` cambian cuándo vuelve a
    /// empezar (ver `en_pantalla`).
    pub fn mover(&mut self, delta: Vec2, ctl: &Control, w: f32, h: f32) {
        if delta == Vec2::ZERO {
            return;
        }
        if let Some(m) = &self.mirada {
            if !self.mirada_con_teclado(m) {
                let sens = match self.mapa.as_ref().and_then(|mapa| mapa.nodos.get(m.nodo)) {
                    Some(Nodo::MiradaLibre(n)) => n.velocidad,
                    _ => 1.0,
                };
                let escala = sens * h / ALTO_BLUESTACKS as f32;
                self.mover_mirada((delta.x * escala, delta.y * escala), ctl, w, h);
                self.mouse_movido(ctl, w, h);
                return;
            }
        }
        let Some(r) = self.mapa.as_ref().and_then(|m| m.raton.as_ref()) else { return };
        let mut sens = (r.sens as f64, r.sens as f64 * r.ratio_y as f64);
        if r.reduccion_al_subir != 0 && self.mirar.is_none() {
            if let Some(disparo) = &mut self.disparo {
                let intensidad = f64::from(r.reduccion_al_subir.min(100)) / 100.0;
                sens.0 *= disparo.factor_horizontal(delta, intensidad, Instant::now());
            }
        }
        self.mover_camara(delta, sens, ctl, w, h);
    }

    /// La cámara (o el ojo) con `delta` cuentas del mouse o del joystick y su sensibilidad en X e Y.
    fn mover_camara(&mut self, delta: Vec2, sens: (f64, f64), ctl: &Control, w: f32, h: f32) {
        let Some(r) = self.mapa.as_ref().and_then(|m| m.raton.as_ref()) else { return };
        if !self.cursor_bloqueado() {
            return;
        }
        let ahora = Instant::now();
        match self.mirar {
            // Mientras baja el dedo del ojo, y los 50 ms antes de que vuelva la cámara, el mouse no
            // mueve nada (BlueStacks tampoco).
            Some(Mirar::Bajando(_)) => return,
            Some(Mirar::Volviendo(desde)) if ahora < desde => return,
            Some(Mirar::Volviendo(_)) => self.mirar = None,
            _ => {}
        }
        let t = r.tweaks;
        let mirando = self.mirar == Some(Mirar::Mirando);
        let delta = if r.aceleracion { Vec2::new(acelerar(delta.x), acelerar(delta.y)) } else { delta };
        let ancho_bs = ALTO_BLUESTACKS * w as f64 / h as f64;
        let camara = Camara { curva: t & MODO_ABSOLUTO != 0 && self.paquete.starts_with("com.dts.freefire"), ancho_bs };
        let apunte = self.apunte.get_or_insert_with(|| {
            let ancla = (r.inicio.x as f64 * 100.0, r.inicio.y as f64 * 100.0);
            let punto = a_pixeles(ancla, w, h);
            ctl.toque(BAJAR, ID_APUNTAR, punto.0, punto.1, w as u16, h as u16);
            self.activos.insert(ID_APUNTAR, punto);
            Apunte::nuevo(ID_APUNTAR, ancla, punto)
        });
        let d = (delta.x as f64 * sens.0, delta.y as f64 * sens.1);
        apunte.acumulado.0 += d.0;
        apunte.acumulado.1 += d.1;
        apunte.quieto.1 += (delta.x.abs() + delta.y.abs()) as f64;
        // Tras volver a empezar con `PAUSA_RECENTRAR`, el dedo baja otra vez en el ancla 20 ms después.
        if !apunte.abajo {
            if ahora < apunte.desde + Duration::from_millis(20) {
                return;
            }
            apunte.abajo = true;
            apunte.punto = a_pixeles(apunte.ancla, w, h);
            ctl.toque(BAJAR, apunte.dedo, apunte.punto.0, apunte.punto.1, w as u16, h as u16);
            self.activos.insert(apunte.dedo, apunte.punto);
            return;
        }
        // Lo que se mueva antes se manda junto en el envío siguiente.
        if t & LIMITAR_ENVIOS != 0 && ahora < apunte.envio + Duration::from_millis(8) {
            return;
        }
        let mut p = camara.posicion(apunte.ancla, apunte.acumulado);
        let dentro = en_pantalla(t, p, apunte.ancla);
        if !dentro && mirando {
            // Mirando alrededor, el ojo se queda en la orilla.
            return;
        }
        let mut recentrar = !dentro;
        if !mirando {
            if t & RECENTRAR_QUIETO != 0 && ahora >= apunte.quieto.0 + Duration::from_millis(200) {
                let lejos = (p.0 - apunte.ancla.0).abs() > 10.0 || (p.1 - apunte.ancla.1).abs() > 10.0;
                recentrar |= lejos && apunte.quieto.1 < 50.0;
                apunte.quieto = (ahora, 0.0);
            }
            recentrar |= t & RECENTRAR_SIEMPRE != 0 && ahora >= apunte.desde + Duration::from_millis(200);
            if t & LIMITES != 0 {
                // En píxeles de la ventana de BlueStacks, a cada lado del ancla.
                let (dx, dy) = (p.0 - apunte.ancla.0, p.1 - apunte.ancla.1);
                let (ancho, alto) = (100.0 / ancho_bs, 100.0 / ALTO_BLUESTACKS);
                recentrar |= -dx > r.limite_izq as f64 * ancho
                    || dx > r.limite_der as f64 * ancho
                    || -dy > r.limite_arr as f64 * alto
                    || dy > r.limite_aba as f64 * alto;
            }
        }
        // A lo ancho no pasa a la izquierda del límite ni se sale de la pantalla (a lo alto sí: subir la
        // mira disparando). Al volver a empezar baja lejos de ese lado, del otro: así tarda en volver a
        // llegar (antes de esto volvía al ojo cada ~100 ms y la mira se sentía pegada).
        // El límite sale del ojo de la cámara, no del ancla: tras volver a empezar cerca del límite el
        // ancla queda por debajo de 65 % y, contándola, la protección de la izquierda se apagaba.
        let limite = limite_izquierdo(r.inicio.x as f64 * 100.0);
        // Disparando no se levanta el dedo de la cámara: con el botón de disparo todavía puesto, Free
        // Fire deja la cámara en ese dedo quieto y la mira se queda pegada hasta soltar el disparo (así
        // lo hacía SwagPlayer: la cámara no se levantaba nunca). El dedo puede salirse un momento.
        let protegido = r.proteger && !mirando && self.disparo.is_none();
        let (por_izquierda, por_derecha) = (protegido && p.0 < limite, protegido && p.0 > 100.0);
        // También arriba y abajo: un dedo fuera de la pantalla no mueve la cámara (se siente pegada).
        // Vuelve a empezar en el mismo ancla, sin cambiarla.
        let por_alto = protegido && !(0.0..=100.0).contains(&p.1);
        if (por_izquierda || por_derecha) && r.inicio.x as f64 * 100.0 >= 65.0 {
            apunte.ancla.0 = if por_izquierda { ANCLA_TRAS_IZQUIERDA } else { limite + 5.0 };
        }
        recentrar |= por_izquierda || por_derecha || por_alto;
        if recentrar {
            // Vuelve a empezar: el dedo se levanta, baja otra vez en el ancla y sigue con lo que se
            // movió el mouse ahora.
            ctl.toque(SOLTAR, apunte.dedo, apunte.punto.0, apunte.punto.1, w as u16, h as u16);
            self.activos.remove(&apunte.dedo);
            apunte.acumulado = d;
            apunte.desde = ahora;
            if t & PAUSA_RECENTRAR != 0 {
                apunte.abajo = false;
                return;
            }
            let ancla = a_pixeles(apunte.ancla, w, h);
            ctl.toque(BAJAR, apunte.dedo, ancla.0, ancla.1, w as u16, h as u16);
            p = camara.posicion(apunte.ancla, apunte.acumulado);
        }
        if t & REDONDEAR != 0 {
            // A píxeles enteros de la ventana de BlueStacks, truncando hacia cero como allá.
            p = ((p.0 / 100.0 * ancho_bs).trunc() / ancho_bs * 100.0, (p.1 / 100.0 * ALTO_BLUESTACKS).trunc() / ALTO_BLUESTACKS * 100.0);
        }
        let punto = a_pixeles(p, w, h);
        apunte.punto = punto;
        apunte.envio = ahora;
        ctl.toque(MOVER, apunte.dedo, punto.0, punto.1, w as u16, h as u16);
        self.activos.insert(apunte.dedo, punto);
    }

    /// Temporizador: toques programados y todo lo que se mueve solo (D-pad con velocidad, zoom,
    /// rotar, scripts…).
    pub fn tick(&mut self, ctl: &Control, w: f32, h: f32) {
        let ahora = Instant::now();
        let dt = (ahora - self.ultimo_tick).as_secs_f32().min(0.05);
        self.ultimo_tick = ahora;
        if !self.ocupado() {
            return;
        }
        let (listos, faltan): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pendientes).into_iter().partition(|p| p.cuando <= ahora);
        self.pendientes = faltan;
        for p in listos {
            self.tocar(ctl, p.accion, p.dedo, p.x, p.y, w, h);
        }
        // Sin mover el mouse, el dedo de la cámara no se queda en un sitio de riesgo.
        if self.camara_en_riesgo(w, h).is_some_and(|a| a.envio + CAMARA_QUIETA <= ahora) && self.disparo.is_none() {
            self.soltar_camara(ctl, w, h);
            self.volver_camara(ctl, w, h);
        }
        // Mirar alrededor: el dedo del ojo baja 100 ms después de levantarse el de la cámara.
        if matches!(self.mirar, Some(Mirar::Bajando(t)) if ahora >= t) {
            self.bajar_ojo(ctl, w, h);
        }
        let Some(mapa) = self.mapa.clone() else { return };
        let nodo = |i: usize| mapa.nodos.get(i);

        // D-pad: el dedo se desliza hacia donde apuntan las teclas.
        for i in self.dpads.keys().copied().collect::<Vec<_>>() {
            let Some(Nodo::Dpad(d)) = nodo(i) else { continue };
            let Some(m) = self.dpads.get_mut(&i) else { continue };
            if ahora < m.desde || m.actual == m.objetivo {
                continue;
            }
            let velocidad = if m.primero && d.velocidad_inicial > 0.0 { d.velocidad_inicial } else { d.velocidad };
            m.actual = acercar(m.actual, m.objetivo, if velocidad > 0.0 { velocidad * h * dt } else { f32::INFINITY });
            if m.actual == m.objetivo {
                m.primero = false;
            }
            let p = m.actual;
            self.tocar_f(ctl, MOVER, dedo(i, 0), p, w, h);
        }

        // Toques repetidos mientras la tecla siga presionada.
        for (i, proximo) in self.repetidos.clone() {
            let Some(Nodo::Repetido(n)) = nodo(i) else { continue };
            if ahora >= proximo {
                self.toque_corto(ctl, dedo(i, 0), (n.pos.x * w, n.pos.y * h), w, h);
                self.repetidos.insert(i, proximo + Duration::from_secs_f32(1.0 / n.por_segundo.clamp(1.0, 30.0)));
            }
        }

        // Mirada libre: vuelve al ojo tras llegar a la orilla; con teclado, se mueve con las teclas.
        if let Some(m) = &mut self.mirada {
            if m.vuelve.is_some_and(|t| ahora >= t) {
                m.vuelve = None;
                m.punto = m.ancla;
                let p = m.ancla;
                self.tocar_f(ctl, BAJAR, ID_MIRADA, p, w, h);
            }
        }
        if let Some(Some(Nodo::MiradaLibre(n))) = self.mirada.as_ref().map(|m| nodo(m.nodo)) {
            if n.teclado {
                let p = |k: &str| self.presionadas.contains_key(k) as i32 as f32;
                let dir = (p(&n.derecha) - p(&n.izquierda), p(&n.abajo) - p(&n.arriba));
                if dir != (0.0, 0.0) {
                    let paso = n.velocidad * h * dt;
                    self.mover_mirada((dir.0 * paso, dir.1 * paso), ctl, w, h);
                }
            }
        }

        self.avanzar_scripts(ctl, w, h);

        // Deslizar en cuatro direcciones.
        for i in self.deslizar.keys().copied().collect::<Vec<_>>() {
            let Some(Nodo::Deslizar(d)) = nodo(i) else { continue };
            let Some(m) = self.deslizar.get_mut(&i) else { continue };
            if m.actual == m.objetivo {
                continue;
            }
            m.actual = acercar(m.actual, m.objetivo, if d.velocidad > 0.0 { d.velocidad * h * dt } else { f32::INFINITY });
            let (p, llego) = (m.actual, m.actual == m.objetivo);
            self.tocar_f(ctl, MOVER, dedo(i, 0), p, w, h);
            // Sin «mantener», el dedo se levanta al terminar el deslizamiento.
            if llego && !d.mantener {
                self.deslizar.remove(&i);
                self.levantar(ctl, dedo(i, 0), w, h);
            }
        }

        // Zoom: los dos dedos se separan o se juntan.
        if let Some(zm) = &mut self.zoom {
            if let Some(Nodo::Zoom(z)) = nodo(zm.nodo) {
                let rapidez = z.velocidad.max(0.05) * h * dt;
                if zm.direccion != 0.0 {
                    // Mientras se mantiene la tecla, acelera hasta `aceleracion` en un segundo.
                    let t = (ahora - zm.desde).as_secs_f32().min(1.0);
                    let factor = 1.0 + (z.aceleracion.max(1.0) - 1.0) * t;
                    zm.separacion = (zm.separacion + zm.direccion * rapidez * factor).clamp(0.02 * h, 0.45 * h);
                } else if let Some(objetivo) = zm.objetivo {
                    zm.separacion += (objetivo - zm.separacion).clamp(-rapidez, rapidez);
                    if zm.separacion == objetivo {
                        zm.objetivo = None;
                        zm.soltar = Some(ahora + Duration::from_millis(z.espera_ms));
                    }
                }
                let (i, sep, modo, soltar) = (zm.nodo, zm.separacion, z.modo, zm.soltar);
                let c = (z.pos.x * w, z.pos.y * h);
                // Modo 1: un dedo hace casi todo el recorrido, como una mano.
                let (a, b) = if modo == 1 { (sep * 1.7, sep * 0.3) } else { (sep, sep) };
                self.tocar_f(ctl, MOVER, dedo(i, 0), (c.0 - a, c.1), w, h);
                self.tocar_f(ctl, MOVER, dedo(i, 1), (c.0 + b, c.1), w, h);
                if soltar.is_some_and(|t| ahora >= t) {
                    self.levantar(ctl, dedo(i, 0), w, h);
                    self.levantar(ctl, dedo(i, 1), w, h);
                    self.zoom = None;
                }
            }
        }

        // D-pad MOBA: sigue al cursor mientras el clic derecho esté presionado.
        if let Some(mv) = &self.moba {
            let (i, hasta) = (mv.nodo, mv.hasta);
            if let Some(Nodo::MobaDpad(m)) = nodo(i) {
                match hasta {
                    None => self.mover_moba(i, m, ctl, w, h),
                    Some(t) if ahora >= t => self.parar_moba(ctl, w, h),
                    _ => {}
                }
            }
        }

        // Habilidad MOBA apuntando con el cursor.
        if let Some(i) = self.habilidad {
            if let Some(Nodo::MobaHabilidad(hb)) = nodo(i) {
                self.apuntar_habilidad(i, hb, ctl, w, h);
            }
        }

        // Rotar.
        for i in self.rotar.keys().copied().collect::<Vec<_>>() {
            let Some(Nodo::Rotar(r)) = nodo(i) else { continue };
            let Some(m) = self.rotar.get_mut(&i) else { continue };
            if ahora < m.desde {
                continue;
            }
            m.angulo += m.direccion * r.velocidad * dt;
            let p = punto_circulo((r.pos.x * w, r.pos.y * h), r.radio * h, m.angulo);
            self.tocar_f(ctl, MOVER, dedo(i, 0), p, w, h);
        }

        self.desplazar_borde(&mapa, dt, ctl, w, h);
    }

    /// Desplazamiento de borde: con el cursor en una orilla, un dedo arrastra el mapa hacia allá.
    fn desplazar_borde(&mut self, mapa: &Mapa, dt: f32, ctl: &Control, w: f32, h: f32) {
        let control = mapa.nodos.iter().enumerate().find_map(|(i, n)| match n {
            Nodo::Borde(b) if b.enabled => Some((i, b.clone())),
            _ => None,
        });
        let Some((i, b)) = control else { return };
        let ahora = Instant::now();
        let direccion = match self.puntero.filter(|_| !self.cursor_bloqueado()) {
            Some((x, y)) => {
                let lado = |v: f32, total: f32, margen: f32| {
                    if v < margen * total {
                        -1.0
                    } else if v > total - margen * total {
                        1.0
                    } else {
                        0.0
                    }
                };
                (lado(x, w, b.margen_x), lado(y, h, b.margen_y))
            }
            None => (0.0, 0.0),
        };
        if direccion == (0.0, 0.0) {
            if self.borde.actual.take().is_some() {
                self.levantar(ctl, dedo(i, 0), w, h);
            }
            self.borde.en_orilla = None;
            return;
        }
        if self.borde.espera.is_some_and(|t| ahora < t) {
            return;
        }
        let inicio = (b.pos.x * w, b.pos.y * h);
        let desde = *self.borde.en_orilla.get_or_insert(ahora);
        let actual = match self.borde.actual {
            Some(p) => p,
            None => {
                self.tocar_f(ctl, BAJAR, dedo(i, 0), inicio, w, h);
                inicio
            }
        };
        let factor = if ahora - desde > Duration::from_millis(b.acelerar_ms) { b.factor.max(1.0) } else { 1.0 };
        // Para ver lo que hay a la derecha, el mapa se arrastra hacia la izquierda.
        let nuevo = (actual.0 - direccion.0 * b.vel_x * h * dt * factor, actual.1 - direccion.1 * b.vel_y * h * dt * factor);
        self.tocar_f(ctl, MOVER, dedo(i, 0), nuevo, w, h);
        self.borde.actual = Some(nuevo);
        // Tras un buen trecho, el dedo se levanta y vuelve a empezar desde `pos`.
        if (nuevo.0 - inicio.0).hypot(nuevo.1 - inicio.1) > 0.3 * h {
            self.levantar(ctl, dedo(i, 0), w, h);
            self.borde.actual = None;
            self.borde.espera = Some(ahora + Duration::from_millis(b.espera_ms));
        }
    }

    /// Hay algo pendiente que necesita que la interfaz siga refrescando.
    pub fn ocupado(&self) -> bool {
        let borde = self.mapa.as_ref().is_some_and(|m| m.nodos.iter().any(|n| matches!(n, Nodo::Borde(b) if b.enabled))) && self.puntero.is_some();
        !self.pendientes.is_empty()
            || self.dpads.values().any(|m| m.actual != m.objetivo)
            || !self.repetidos.is_empty()
            || self.mirada.is_some()
            || matches!(self.mirar, Some(Mirar::Bajando(_)))
            || !self.scripts.is_empty()
            || !self.deslizar.is_empty()
            || self.zoom.is_some()
            || self.moba.is_some()
            || self.habilidad.is_some()
            || !self.rotar.is_empty()
            || borde
            // Si el cursor sale de la imagen con el dedo de borde abajo, el tick lo tiene que levantar.
            || self.borde.en_orilla.is_some()
            || self.mapa.as_ref().and_then(|m| m.raton.as_ref()).is_some_and(|r| r.proteger) && self.apunte.is_some()
    }

    fn programar(&mut self, cuando: Instant, accion: u8, dedo: u64, x: i32, y: i32) {
        self.pendientes.push(Pendiente { cuando, accion, dedo, x, y });
    }

    /// Un gesto programado por varios puntos: baja en el primero, pasa por todos y sube en `ms`.
    fn gesto(&mut self, ctl: &Control, dedo: u64, puntos: &[(f32, f32)], ms: u64, w: f32, h: f32) {
        let Some(&primero) = puntos.first() else { return };
        self.tocar_f(ctl, BAJAR, dedo, primero, w, h);
        let pasos = ((ms / 16).max(1) as usize).max(puntos.len());
        let inicio = Instant::now();
        let tramos = puntos.len().saturating_sub(1).max(1);
        for k in 1..=pasos {
            let f = k as f32 / pasos as f32 * tramos as f32;
            let tramo = (f.floor() as usize).min(tramos - 1);
            let resto = f - tramo as f32;
            let (a, b) = (puntos[tramo.min(puntos.len() - 1)], puntos[(tramo + 1).min(puntos.len() - 1)]);
            let p = (a.0 + (b.0 - a.0) * resto, a.1 + (b.1 - a.1) * resto);
            let t = inicio + Duration::from_millis(ms * k as u64 / pasos as u64);
            self.programar(t, MOVER, dedo, p.0 as i32, p.1 as i32);
            if k == pasos {
                self.programar(t, SOLTAR, dedo, p.0 as i32, p.1 as i32);
            }
        }
    }

    /// Suelta la puntería (el mouse vuelve a ser un cursor), si estaba activa.
    pub fn soltar_punteria(&mut self, ctl: &Control, w: f32, h: f32) {
        if self.apuntando {
            self.alternar_punteria(None, ctl, w, h);
        }
    }

    fn alternar_punteria(&mut self, origen: Option<&str>, ctl: &Control, w: f32, h: f32) {
        self.apuntando = !self.apuntando;
        crate::diagnostico::anotar(format_args!("A {}", self.apuntando as u8));
        // Lo que decide el usuario manda sobre lo que crea ver la pantalla.
        if origen.is_some() && self.pausa_pantalla {
            self.pausa_pantalla = false;
            self.anular_pantalla = true;
        }
        if !self.apuntando {
            self.soltar_apunte(ctl, w, h);
        }
        let tecla = origen.or_else(|| self.mapa.as_ref().map(|m| m.cambio.as_str())).unwrap_or_default();
        let (estado, accion) = if self.apuntando {
            ("Puntería activada", "para soltar el cursor")
        } else {
            ("Cursor libre", "para apuntar")
        };
        self.aviso_punteria = Some(if tecla.is_empty() {
            estado.to_string()
        } else {
            format!("{estado} · {} {accion}", etiqueta(tecla))
        });
    }

    pub fn tomar_aviso_punteria(&mut self) -> Option<String> {
        self.aviso_punteria.take()
    }

    /// Levanta los dedos de la puntería: el de la cámara (o el del ojo) y el de disparo.
    fn soltar_apunte(&mut self, ctl: &Control, w: f32, h: f32) {
        self.levantar_apunte(ctl, w, h);
        self.mirar = None;
        if let Some(Disparo { punto: pos, .. }) = self.disparo.take() {
            self.tocar(ctl, SOLTAR, ID_DISPARO, pos.x as i32, pos.y as i32, w, h);
        }
    }

    /// El dedo de la cámara que se puede volver a poner: apuntando, abajo y sin mirar alrededor, con
    /// «Proteger el movimiento».
    fn camara_puesta(&self) -> Option<(&Raton, &Apunte)> {
        let r = self.mapa.as_ref()?.raton.as_ref().filter(|r| r.proteger)?;
        let a = self.apunte.as_ref().filter(|a| a.abajo && a.dedo == ID_APUNTAR)?;
        (self.apuntando && !self.en_pausa() && self.mirar.is_none()).then_some((r, a))
    }

    /// El dedo de la cámara, si quedó donde Free Fire puede tomarlo por el joystick de moverse: la
    /// izquierda del límite (con su ojo en la derecha) o fuera de la pantalla.
    fn camara_en_riesgo(&self, w: f32, h: f32) -> Option<&Apunte> {
        let (r, a) = self.camara_puesta()?;
        let (x, y) = (a.punto.0 as f32, a.punto.1 as f32);
        let izquierda = x < limite_izquierdo(r.inicio.x as f64 * 100.0) as f32 / 100.0 * w;
        (izquierda || x < 0.0 || x > w || y < 0.0 || y > h).then_some(a)
    }

    fn soltar_camara(&mut self, ctl: &Control, w: f32, h: f32) {
        if let Some((dedo, p)) = self.apunte.as_ref().map(|a| (a.dedo, a.punto)) {
            self.tocar(ctl, SOLTAR, dedo, p.0, p.1, w, h);
        }
    }

    /// Después de `soltar_camara`: el dedo baja otra vez en el ojo de la puntería.
    fn volver_camara(&mut self, ctl: &Control, w: f32, h: f32) {
        let Some(inicio) = self.mapa.as_ref().and_then(|m| m.raton.as_ref()).map(|r| (r.inicio.x as f64 * 100.0, r.inicio.y as f64 * 100.0)) else { return };
        let Some(a) = &mut self.apunte else { return };
        *a = Apunte::nuevo(a.dedo, inicio, a_pixeles(inicio, w, h));
        let (dedo, p) = (a.dedo, a.punto);
        self.tocar(ctl, BAJAR, dedo, p.0, p.1, w, h);
    }

    /// Antes de un toque de movimiento (D-pad o un botón de la izquierda). Free Fire a veces toma el
    /// dedo de la cámara, que sigue puesto desde antes de revivir o de que cargara la partida, por el
    /// joystick, y el personaje camina solo. Si lleva rato puesto o está en riesgo se levanta; hay que
    /// llamar a `volver_camara` después del toque nuevo, para que el juego le dé a cada dedo lo suyo.
    /// No mientras se dispara.
    fn soltar_camara_para_mover(&mut self, ctl: &Control, w: f32, h: f32) -> bool {
        let vieja = self.camara_puesta().is_some_and(|(_, a)| a.desde.elapsed() >= CAMARA_VIEJA);
        if self.disparo.is_some() || !(vieja || self.camara_en_riesgo(w, h).is_some()) {
            return false;
        }
        self.soltar_camara(ctl, w, h);
        true
    }

    fn levantar_apunte(&mut self, ctl: &Control, w: f32, h: f32) {
        if let Some(a) = self.apunte.take().filter(|a| a.abajo) {
            self.tocar(ctl, SOLTAR, a.dedo, a.punto.0, a.punto.1, w, h);
        }
    }

    /// Tecla de «Mirar alrededor» presionada: se levanta la cámara y el ojo baja en 100 ms (`tick`);
    /// si la cámara todavía no había vuelto, el ojo baja ya.
    fn empezar_mirar(&mut self, ctl: &Control, w: f32, h: f32) {
        match self.mirar {
            Some(Mirar::Bajando(_) | Mirar::Mirando) => {}
            Some(Mirar::Volviendo(_)) => self.bajar_ojo(ctl, w, h),
            None => {
                self.levantar_apunte(ctl, w, h);
                self.mirar = Some(Mirar::Bajando(Instant::now() + Duration::from_millis(100)));
            }
        }
    }

    /// Tecla de «Mirar alrededor» soltada: se levanta el ojo y la cámara vuelve con el primer
    /// movimiento pasados 50 ms.
    fn terminar_mirar(&mut self, ctl: &Control, w: f32, h: f32) {
        if matches!(self.mirar, Some(Mirar::Bajando(_) | Mirar::Mirando)) {
            self.levantar_apunte(ctl, w, h);
            self.mirar = Some(Mirar::Volviendo(Instant::now() + Duration::from_millis(50)));
        }
    }

    /// El dedo del ojo baja en «Posición de mirada libre» y desde ahí lo arrastra el mouse, con la
    /// misma fórmula que la cámara.
    fn bajar_ojo(&mut self, ctl: &Control, w: f32, h: f32) {
        let Some(pos) = self.mapa.as_ref().and_then(|m| m.raton.as_ref()).and_then(|r| r.mirada_pos) else {
            self.mirar = None;
            return;
        };
        let ancla = (pos.x as f64 * 100.0, pos.y as f64 * 100.0);
        let punto = a_pixeles(ancla, w, h);
        self.tocar(ctl, BAJAR, ID_OJO, punto.0, punto.1, w, h);
        self.apunte = Some(Apunte::nuevo(ID_OJO, ancla, punto));
        self.mirar = Some(Mirar::Mirando);
    }

    /// Recalcula hacia dónde va el D-pad según sus teclas (y el modificador de velocidad).
    fn actualizar_dpad(&mut self, i: usize, d: &Dpad, ctl: &Control, w: f32, h: f32) {
        let p = |k: &str| !k.is_empty() && self.presionadas.contains_key(k);
        let dx = p(&d.derecha) as i32 as f32 - p(&d.izquierda) as i32 as f32;
        let dy = p(&d.abajo) as i32 as f32 - p(&d.arriba) as i32 as f32;
        // Sin teclas, manda su joystick (si tiene): tan lejos como esté inclinado.
        let (dx, dy) = match self.palancas.get(&i) {
            Some(j) if dx == 0.0 && dy == 0.0 => (j.x, j.y),
            _ => (dx, dy),
        };
        let centro = (d.centro.x * w, d.centro.y * h);
        if dx == 0.0 && dy == 0.0 {
            if self.dpads.remove(&i).is_some() {
                self.levantar(ctl, dedo(i, 0), w, h);
            }
            return;
        }
        let (rx, ry) = if p(&d.tecla1) && d.radio1 > 0.0 {
            (d.radio1, d.radio1)
        } else if p(&d.tecla2) && d.radio2 > 0.0 {
            (d.radio2, d.radio2)
        } else {
            (if dx > 0.0 { d.d_derecha } else { d.d_izquierda }, if dy > 0.0 { d.d_abajo } else { d.d_arriba })
        };
        // Como en QtScrcpy: desplazamiento horizontal relativo al ancho y vertical al alto.
        let objetivo = (centro.0 + dx * rx * w, centro.1 + dy * ry * h);
        let ahora = Instant::now();
        let volver = !self.dpads.contains_key(&i) && self.soltar_camara_para_mover(ctl, w, h);
        let m = self.dpads.entry(i).or_insert_with(|| {
            ctl.toque(BAJAR, dedo(i, 0), centro.0 as i32, centro.1 as i32, w as u16, h as u16);
            // La zona muerta se salta de golpe; desde ahí desliza.
            let largo = dx.hypot(dy);
            let salto = (centro.0 + dx / largo * d.zona_muerta * h, centro.1 + dy / largo * d.zona_muerta * h);
            MovDpad { actual: if d.zona_muerta > 0.0 { salto } else { centro }, objetivo, desde: ahora + Duration::from_millis(d.activacion_ms), primero: true }
        });
        m.objetivo = objetivo;
        self.activos.insert(dedo(i, 0), (m.actual.0 as i32, m.actual.1 as i32));
        // Sin velocidad ni activación, el dedo salta ya, como en QtScrcpy.
        if d.velocidad <= 0.0 && d.velocidad_inicial <= 0.0 && d.activacion_ms == 0 {
            m.actual = objetivo;
            m.primero = false;
            self.tocar_f(ctl, MOVER, dedo(i, 0), objetivo, w, h);
        }
        if volver {
            self.volver_camara(ctl, w, h);
        }
    }

    fn empezar_mirada(&mut self, nodo: usize, ancla: (f32, f32), ctl: &Control, w: f32, h: f32) {
        if self.mirada.is_some() {
            self.terminar_mirada(ctl, w, h);
        }
        self.tocar_f(ctl, BAJAR, ID_MIRADA, ancla, w, h);
        self.mirada = Some(Mirada { nodo, ancla, punto: ancla, vuelve: None });
    }

    fn terminar_mirada(&mut self, ctl: &Control, w: f32, h: f32) {
        if self.mirada.take().is_some() {
            self.levantar(ctl, ID_MIRADA, w, h);
        }
    }

    fn mover_mirada(&mut self, d: (f32, f32), ctl: &Control, w: f32, h: f32) {
        let espera = match self.mirada.as_ref().and_then(|m| self.mapa.as_ref()?.nodos.get(m.nodo)) {
            Some(Nodo::MiradaLibre(n)) => n.espera_orilla_ms,
            _ => 300,
        };
        let Some(m) = &mut self.mirada else { return };
        if m.vuelve.is_some() {
            return;
        }
        m.punto = (m.punto.0 + d.0, m.punto.1 + d.1);
        let p = m.punto;
        if p.0 < 0.0 || p.1 < 0.0 || p.0 > w || p.1 > h {
            // En la orilla: se levanta y vuelve al ojo un momento después, como BlueStacks.
            m.vuelve = Some(Instant::now() + Duration::from_millis(espera));
            self.levantar(ctl, ID_MIRADA, w, h);
        } else {
            self.tocar_f(ctl, MOVER, ID_MIRADA, p, w, h);
        }
    }

    /// Pone (o mueve) el dedo del D-pad MOBA hacia el cursor, desde el personaje.
    fn mover_moba(&mut self, i: usize, m: &MobaDpad, ctl: &Control, w: f32, h: f32) {
        let heroe = (m.heroe.x * w, m.heroe.y * h);
        let cursor = self.puntero.unwrap_or(heroe);
        let (dx, dy) = (cursor.0 - heroe.0, cursor.1 - heroe.1);
        let largo = dx.hypot(dy);
        let centro = (m.pos.x * w, m.pos.y * h);
        if !self.activos.contains_key(&dedo(i, 0)) {
            self.tocar_f(ctl, BAJAR, dedo(i, 0), centro, w, h);
        }
        if largo > 1.0 {
            let r = m.radio * h;
            self.tocar_f(ctl, MOVER, dedo(i, 0), (centro.0 + dx / largo * r, centro.1 + dy / largo * r), w, h);
        }
    }

    fn parar_moba(&mut self, ctl: &Control, w: f32, h: f32) {
        if let Some(mv) = self.moba.take() {
            self.levantar(ctl, dedo(mv.nodo, 0), w, h);
        }
    }

    /// La habilidad apunta hacia el cursor, desde el personaje (el del D-pad MOBA, o el centro).
    fn apuntar_habilidad(&mut self, i: usize, hb: &MobaHabilidad, ctl: &Control, w: f32, h: f32) {
        let heroe = self
            .mapa
            .as_ref()
            .and_then(|m| m.nodos.iter().find_map(|n| if let Nodo::MobaDpad(d) = n { Some((d.heroe.x * w, d.heroe.y * h)) } else { None }))
            .unwrap_or((w / 2.0, h / 2.0));
        let cursor = self.puntero.unwrap_or(heroe);
        let (dx, dy) = (cursor.0 - heroe.0, cursor.1 - heroe.1);
        let largo = dx.hypot(dy);
        let centro = (hb.pos.x * w, hb.pos.y * h);
        let destino = if largo > 1.0 {
            let alcance = (largo / (ALCANCE_HABILIDAD * h)).min(1.0) * hb.radio * h;
            (centro.0 + dx / largo * alcance, centro.1 + dy / largo * alcance)
        } else {
            centro
        };
        self.tocar_f(ctl, MOVER, dedo(i, 0), destino, w, h);
    }

    fn lanzar(&mut self, i: usize, detener_dpad: bool, ctl: &Control, w: f32, h: f32) {
        self.levantar(ctl, dedo(i, 0), w, h);
        self.habilidad = None;
        if detener_dpad {
            self.parar_moba(ctl, w, h);
        }
    }

    fn empezar_zoom(&mut self, i: usize, z: &Zoom, ctl: &Control, w: f32, h: f32) {
        if self.zoom.as_ref().is_some_and(|zm| zm.nodo == i) {
            return;
        }
        let separacion = 0.1 * h;
        let c = (z.pos.x * w, z.pos.y * h);
        self.tocar_f(ctl, BAJAR, dedo(i, 0), (c.0 - separacion, c.1), w, h);
        self.tocar_f(ctl, BAJAR, dedo(i, 1), (c.0 + separacion, c.1), w, h);
        self.zoom = Some(MovZoom { nodo: i, separacion, direccion: 0.0, objetivo: None, desde: Instant::now(), soltar: None });
    }

    // -----------------------------------------------------------------------------------------
    // Scripts
    // -----------------------------------------------------------------------------------------

    fn correr(&mut self, nodo: usize, comandos: Vec<script::Comando>) {
        if !comandos.is_empty() {
            self.scripts.push(Ejecucion { nodo, comandos, pc: 0, espera: Instant::now(), bucles: Vec::new() });
        }
    }

    fn avanzar_scripts(&mut self, ctl: &Control, w: f32, h: f32) {
        let mut k = 0;
        while k < self.scripts.len() {
            // Un tope por cuadro, por si un `loop` no tiene `wait`.
            let mut presupuesto = 200;
            let mut terminado = false;
            while presupuesto > 0 {
                presupuesto -= 1;
                let e = &mut self.scripts[k];
                if Instant::now() < e.espera {
                    break;
                }
                let Some(comando) = e.comandos.get(e.pc).cloned() else {
                    terminado = true;
                    break;
                };
                e.pc += 1;
                let nodo = e.nodo;
                if !self.ejecutar(k, nodo, comando, ctl, w, h) {
                    terminado = true;
                    break;
                }
                if k >= self.scripts.len() || self.scripts[k].nodo != nodo {
                    // `abort` quitó esta ejecución.
                    terminado = false;
                    break;
                }
            }
            if terminado && k < self.scripts.len() {
                self.scripts.remove(k);
            } else {
                k += 1;
            }
        }
    }

    /// Ejecuta un comando del script `k` (del control `nodo`). Devuelve `false` si el script terminó.
    fn ejecutar(&mut self, k: usize, nodo: usize, comando: script::Comando, ctl: &Control, w: f32, h: f32) -> bool {
        use script::Comando as C;
        let pct = |x: f32, y: f32| (x / 100.0 * w, y / 100.0 * h);
        let ahora = Instant::now();
        match comando {
            C::Esperar(ms) => self.scripts[k].espera = ahora + Duration::from_millis(ms),
            C::Tocar { puntos, ms } => {
                for (j, (x, y)) in puntos.iter().enumerate().take(16) {
                    let p = pct(*x, *y);
                    self.tocar_f(ctl, BAJAR, dedo(nodo, 20 + j as u64 % 8), p, w, h);
                    self.programar(ahora + Duration::from_millis(ms), SOLTAR, dedo(nodo, 20 + j as u64 % 8), p.0 as i32, p.1 as i32);
                }
                self.scripts[k].espera = ahora + Duration::from_millis(ms + 10);
            }
            C::Deslizar { puntos, ms } => {
                let puntos: Vec<(f32, f32)> = puntos.iter().map(|(x, y)| pct(*x, *y)).collect();
                self.gesto(ctl, dedo(nodo, 28), &puntos, ms, w, h);
                self.scripts[k].espera = ahora + Duration::from_millis(ms + 10);
            }
            C::Dedos(puntos) => {
                let puntos: Vec<(f32, f32)> = puntos.iter().map(|(x, y)| pct(*x, *y)).collect();
                self.poner_dedos(nodo, &puntos, ctl, w, h);
            }
            C::DedosMouse(valores) => {
                let (mx, my) = self.puntero.map_or((50.0, 50.0), |(x, y)| (x / w * 100.0, y / h * 100.0));
                let valor = |v: script::Valor, base: f32| match v {
                    script::Valor::Fijo(n) => n,
                    script::Valor::Mouse(d) => base + d,
                };
                let puntos: Vec<(f32, f32)> = valores.iter().map(|(x, y)| pct(valor(*x, mx), valor(*y, my))).collect();
                self.poner_dedos(nodo, &puntos, ctl, w, h);
            }
            C::MouseAbajo(x, y) => self.tocar_f(ctl, BAJAR, dedo(nodo, 17), pct(x, y), w, h),
            C::MouseMover(x, y) => {
                if self.activos.contains_key(&dedo(nodo, 17)) {
                    self.tocar_f(ctl, MOVER, dedo(nodo, 17), pct(x, y), w, h);
                }
            }
            C::MouseArriba => self.levantar(ctl, dedo(nodo, 17), w, h),
            C::Tecla { nombre, presionada, directo } => {
                if directo {
                    if let Some(codigo) = codigo_android(&nombre) {
                        ctl.tecla(if presionada { BAJAR } else { SOLTAR }, codigo, 0);
                    }
                } else if !self.tecla(&nombre, presionada, false, ctl, w, h) {
                    // Sin mapeo para esa tecla, llega a Android.
                    if let Some(codigo) = codigo_android(&nombre) {
                        ctl.tecla(if presionada { BAJAR } else { SOLTAR }, codigo, 0);
                    }
                }
            }
            C::Texto(texto) => {
                let texto = texto.replace('\'', "").replace(' ', "%s");
                std::thread::spawn(move || crate::android::shell(&format!("input text '{texto}'")));
            }
            C::Borrar(veces) => {
                for _ in 0..veces.min(200) {
                    ctl.pulsar(67); // KEYCODE_DEL
                }
            }
            C::Rueda(_, _, d) => {
                self.rueda(d, ctl, w, h);
            }
            C::Bucle(veces) => {
                let pc = self.scripts[k].pc;
                self.scripts[k].bucles.push((pc, veces));
            }
            C::FinBucle => {
                let tecla_presionada = match self.mapa.as_ref().and_then(|m| m.nodos.get(nodo)) {
                    Some(Nodo::Script(sn)) => self.presionadas.contains_key(sn.key.as_str()),
                    _ => false,
                };
                let e = &mut self.scripts[k];
                match e.bucles.last_mut() {
                    Some((inicio, Some(veces))) if *veces > 1 => {
                        *veces -= 1;
                        e.pc = *inicio;
                    }
                    Some((inicio, None)) if tecla_presionada => e.pc = *inicio,
                    Some(_) => {
                        e.bucles.pop();
                    }
                    None => {}
                }
            }
            C::Abortar => {
                self.scripts.retain(|e| e.nodo != nodo);
                for j in 0..32 {
                    self.levantar(ctl, dedo(nodo, j), w, h);
                }
                self.dedos_script.remove(&nodo);
                return true;
            }
            C::Disparo(modo) => {
                if self.mapa.as_ref().is_some_and(|m| m.raton.is_some()) {
                    let quiero = modo.unwrap_or(!self.apuntando);
                    if quiero != self.apuntando {
                        self.alternar_punteria(None, ctl, w, h);
                    }
                }
            }
        }
        true
    }

    /// `touch`: deja puestos exactamente esos dedos (los que sobran se levantan).
    fn poner_dedos(&mut self, nodo: usize, puntos: &[(f32, f32)], ctl: &Control, w: f32, h: f32) {
        let antes = self.dedos_script.get(&nodo).copied().unwrap_or(0);
        for (j, p) in puntos.iter().enumerate().take(16) {
            let accion = if j < antes { MOVER } else { BAJAR };
            self.tocar_f(ctl, accion, dedo(nodo, j as u64), *p, w, h);
        }
        for j in puntos.len().min(16)..antes {
            self.levantar(ctl, dedo(nodo, j as u64), w, h);
        }
        self.dedos_script.insert(nodo, puntos.len().min(16));
    }
}

/// Mueve `de` hacia `a` como mucho `paso` (llega exacto).
fn acercar(de: (f32, f32), a: (f32, f32), paso: f32) -> (f32, f32) {
    let (dx, dy) = (a.0 - de.0, a.1 - de.1);
    let largo = dx.hypot(dy);
    if largo <= paso || largo == 0.0 {
        a
    } else {
        (de.0 + dx / largo * paso, de.1 + dy / largo * paso)
    }
}

/// Un punto del círculo (grados: 0 = a la derecha, 90 = abajo).
fn punto_circulo(centro: (f32, f32), radio: f32, grados: f32) -> (f32, f32) {
    let a = grados.to_radians();
    (centro.0 + a.cos() * radio, centro.1 + a.sin() * radio)
}

/// Código de Android de una tecla del mapeo (para los scripts).
fn codigo_android(nombre: &str) -> Option<u32> {
    egui::Key::ALL.iter().find(|k| nombre_tecla(**k).as_deref() == Some(nombre)).and_then(|k| crate::android::tecla_android(*k))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn backquote_de_evdev_activa_un_switchkey_existente() {
        use egui::Key;
        use winit::keyboard::{KeyCode, PhysicalKey};
        use winit::platform::scancode::PhysicalKeyExtScancode;

        assert_eq!(PhysicalKey::from_scancode(41), PhysicalKey::Code(KeyCode::Backquote));
        assert_eq!(PhysicalKey::from_scancode(2), PhysicalKey::Code(KeyCode::Digit1));
        assert_eq!(nombre_tecla_evento(Key::Pipe, Some(Key::Num1)), None);
        assert_eq!(nombre_tecla_evento(Key::Pipe, None), None);
        assert_eq!(nombre_tecla_evento(Key::Num1, Some(Key::Num1)).as_deref(), Some("1"));

        let arriba_de_tab = Some(Key::Backtick);
        let latam = nombre_tecla_evento(Key::Pipe, arriba_de_tab).unwrap();
        let us = nombre_tecla_evento(Key::Backtick, arriba_de_tab).unwrap();
        assert_eq!(latam, us);
        assert_eq!(nombre_tecla_evento(Key::Backtick, None).as_deref(), Some(us.as_str()));

        let json = serde_json::from_str(include_str!("../../config/keymap/com.dts.freefireth.json")).unwrap();
        let mapa = Mapa::desde_json(json).unwrap();
        assert_eq!(mapa.cambio, latam);
        assert_eq!(mapa.a_json()["switchKey"], "Key_QuoteLeft");
        assert_eq!(codigo_android(&latam), Some(68));
        toques(mapa, |motor, ctl| {
            assert!(motor.tecla(&latam, true, false, ctl, W, H));
            assert!(motor.apuntando);
            assert!(motor.tecla(&latam, true, true, ctl, W, H));
            assert!(motor.tecla(&latam, false, false, ctl, W, H));
            assert!(motor.apuntando);
            assert!(motor.tecla(&us, true, false, ctl, W, H));
            assert!(!motor.apuntando);
        });
    }

    #[test]
    fn el_aviso_de_punteria_muestra_el_control_que_la_alterno() {
        let combinacion = "GamepadLeftShoulder + GamepadRightThumb";
        let mapa = Mapa::desde_json(serde_json::json!({
            "switchKey": "F",
            "mouseMoveMap": {
                "startPos": {"x": 0.5, "y": 0.5},
                "gamepad": {"startStopKey": combinacion}
            },
            "keyMapNodes": [{
                "type": "KMT_CLICK",
                "key": "XButton1",
                "pos": {"x": 0.2, "y": 0.4},
                "switchMap": true,
                "gamepadKeys": ["GamepadA"]
            }]
        })).unwrap();
        toques(mapa, |motor, ctl| {
            assert!(motor.tecla("F", true, false, ctl, W, H));
            assert_eq!(motor.tomar_aviso_punteria().as_deref(), Some("Puntería activada · F para soltar el cursor"));
            assert!(motor.tecla("F", true, true, ctl, W, H));
            assert_eq!(motor.tomar_aviso_punteria(), None);
            assert!(motor.tecla("F", false, false, ctl, W, H));
            assert_eq!(motor.tomar_aviso_punteria(), None);

            assert!(motor.boton(PointerButton::Extra1, true, ctl, W, H));
            assert_eq!(motor.tomar_aviso_punteria().as_deref(), Some("Cursor libre · Lateral 1 para apuntar"));
            motor.boton(PointerButton::Extra1, false, ctl, W, H);

            motor.fijar_salida(Some(ctl.clone()), W, H);
            motor.boton_mando("GamepadLeftShoulder", true);
            assert_eq!(motor.tomar_aviso_punteria(), None);
            motor.boton_mando("GamepadRightThumb", true);
            assert_eq!(motor.tomar_aviso_punteria(), Some(format!("Puntería activada · {} para soltar el cursor", etiqueta(combinacion))));
            motor.boton_mando("GamepadRightThumb", false);
            motor.boton_mando("GamepadLeftShoulder", false);
            motor.boton_mando("GamepadA", true);
            assert_eq!(motor.tomar_aviso_punteria(), Some(format!("Cursor libre · {} para apuntar", etiqueta("GamepadA"))));
            motor.boton_mando("GamepadA", false);
            motor.fijar_salida(None, W, H);
        });
    }

    /// La puntería manda lo mismo que BlueStacks: bajar en `startPos` y luego la posición calculada
    /// desde el ancla con el total acumulado (curva en X, lineal en Y), un toque por movimiento.
    #[test]
    fn punteria_como_bluestacks() {
        use std::io::Read;
        use std::os::unix::net::UnixListener;

        let ruta = std::env::temp_dir().join(format!("zykro-prueba-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let servidor = UnixListener::bind(&ruta).unwrap();
        let ctl = Control::conectar(ruta.to_str().unwrap()).unwrap();
        let (mut socket, _) = servidor.accept().unwrap();
        let _ = std::fs::remove_file(&ruta);

        let mut r = Raton::nuevo(Punto::nuevo(0.79366535, 0.48994160));
        (r.sens, r.ratio_y) = (1.35, 1.15);
        let mut motor = Motor::new();
        motor.mapa = Some(Mapa { raton: Some(r), ..Mapa::default() });
        motor.paquete = "com.dts.freefireth".into();
        motor.apuntando = true;
        let (w, h) = (1280.0, 720.0);
        for d in [Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0), Vec2::new(-400.0, 3.0)] {
            motor.mover(d, &ctl, w, h);
        }
        drop(ctl);

        let mut datos = Vec::new();
        socket.read_to_end(&mut datos).unwrap();
        let toques: Vec<(u8, i32, i32)> = datos
            .chunks_exact(32)
            .map(|m| {
                assert_eq!(m[0], 0x02);
                let i32_en = |i: usize| i32::from_be_bytes(m[i..i + 4].try_into().unwrap());
                (m[1], i32_en(10), i32_en(14))
            })
            .collect();
        // Calculado aparte en Python con el spline: x = 1015.9 + S(1.35·acum_x) · 1280/1777.8,
        // y = 352.8 + 1.5525·acum_y · 720/1000, acumulando (10, 0), (10, 10) y (−390, 13), y
        // truncado a píxeles de la ventana de BlueStacks (el 64 de 16450): 1187.8 → 1187 → 854.
        assert_eq!(toques, vec![(BAJAR, 1015, 352), (MOVER, 1024, 352), (MOVER, 1024, 363), (MOVER, 854, 367)]);
    }

    /// Corre `pasos` con un control falso y devuelve los toques que habría mandado: (acción, x, y).
    fn toques(mapa: Mapa, pasos: impl FnOnce(&mut Motor, &Control)) -> Vec<(u8, i32, i32)> {
        use std::io::Read;
        use std::os::unix::net::UnixListener;
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let ruta = std::env::temp_dir().join(format!("zykro-prueba-{}-{n}.sock", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let servidor = UnixListener::bind(&ruta).unwrap();
        let ctl = Control::conectar(ruta.to_str().unwrap()).unwrap();
        let (mut socket, _) = servidor.accept().unwrap();
        let _ = std::fs::remove_file(&ruta);
        let mut motor = Motor::new();
        motor.mapa = Some(mapa);
        pasos(&mut motor, &ctl);
        drop(ctl);
        let mut datos = Vec::new();
        socket.read_to_end(&mut datos).unwrap();
        datos
            .chunks_exact(32)
            .filter(|m| m[0] == 0x02)
            .map(|m| {
                let i32_en = |i: usize| i32::from_be_bytes(m[i..i + 4].try_into().unwrap());
                (m[1], i32_en(10), i32_en(14))
            })
            .collect()
    }

    /// Hace correr el temporizador durante `ms`.
    fn esperar(motor: &mut Motor, ctl: &Control, ms: u64) {
        let fin = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < fin {
            motor.tick(ctl, 1280.0, 720.0);
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn con(nodo: Nodo) -> Mapa {
        Mapa { nodos: vec![nodo], ..Mapa::default() }
    }

    const W: f32 = 1280.0;
    const H: f32 = 720.0;

    /// La aceleración de BlueStacks con la curva de fábrica de Windows (calculada a mano).
    #[test]
    fn aceleracion_como_bluestacks() {
        let casos = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 2.0), (4.0, 3.0), (5.0, 4.0), (10.0, 9.0), (20.0, 27.0), (50.0, 91.0), (-5.0, -4.0)];
        for (cuentas, esperado) in casos {
            assert_eq!(acelerar(cuentas), esperado, "{cuentas} cuentas");
        }
        // Pasado el último punto sigue creciendo (BlueStacks daba 0).
        assert!(acelerar(200.0) > acelerar(140.0));
    }

    fn puntero(ancla: (f32, f32), tweaks: u32) -> Raton {
        let mut r = Raton::nuevo(Punto::nuevo(ancla.0, ancla.1));
        (r.sens, r.ratio_y, r.tweaks) = (1.0, 1.0, tweaks);
        r.proteger = false;
        r
    }

    #[test]
    fn una_cuenta_lateral_del_mismo_arrastre_se_reduce_sin_acumularla() {
        let mut disparo = Disparo { punto: Vec2::ZERO, ultimo_ascenso: None };
        let inicio = Instant::now();
        assert_eq!(disparo.factor_horizontal(Vec2::new(1.0, -4.0), 0.5, inicio), 0.625);
        let cerca = inicio + Duration::from_millis(3);
        assert_eq!(disparo.factor_horizontal(Vec2::new(-1.0, 0.0), 0.5, cerca), 0.5);
        assert_eq!(disparo.factor_horizontal(Vec2::new(1.0, 0.0), 0.5, inicio + Duration::from_millis(9)), 1.0);
        disparo.factor_horizontal(Vec2::new(0.0, -4.0), 0.5, cerca);
        assert_eq!(disparo.factor_horizontal(Vec2::new(2.0, 0.0), 0.5, cerca), 1.0);
        assert_eq!(disparo.factor_horizontal(Vec2::new(1.0, 0.0), 0.5, cerca), 1.0);
    }

    #[test]
    fn estabilizar_el_arrastre_conserva_el_eje_vertical_y_los_giros() {
        let mut r = puntero((0.5, 0.5), SIN_RECENTRAR);
        r.sens = 2.0;
        r.ratio_y = 1.25;
        r.reduccion_al_subir = 50;
        r.aceleracion = true;
        let mapa = Mapa { raton: Some(r), ..Mapa::default() };
        toques(mapa, |motor, ctl| {
            let ascenso = Vec2::new(1.0, -4.0);
            let y = f64::from(acelerar(ascenso.y)) * 2.5;
            motor.apuntando = true;
            motor.mover(ascenso, ctl, W, H);
            assert_eq!(motor.apunte.as_ref().unwrap().acumulado, (2.0, y));
            assert!(motor.boton(PointerButton::Primary, true, ctl, W, H));
            motor.mover(ascenso, ctl, W, H);
            assert_eq!(motor.apunte.as_ref().unwrap().acumulado, (3.25, y * 2.0));

            let diagonal = Vec2::new(4.0, -4.0);
            let x = 3.25 + f64::from(acelerar(diagonal.x)) * 2.0;
            motor.mover(diagonal, ctl, W, H);
            assert_eq!(motor.apunte.as_ref().unwrap().acumulado, (x, y * 3.0));
            motor.mapa.as_mut().unwrap().raton.as_mut().unwrap().reduccion_al_subir = 0;
            motor.mover(ascenso, ctl, W, H);
            assert_eq!(motor.apunte.as_ref().unwrap().acumulado, (x + 2.0, y * 4.0));

            assert!(motor.boton(PointerButton::Primary, false, ctl, W, H));
            motor.mapa.as_mut().unwrap().raton.as_mut().unwrap().reduccion_al_subir = 50;
            motor.mover(ascenso, ctl, W, H);
            assert_eq!(motor.apunte.as_ref().unwrap().acumulado, (x + 4.0, y * 5.0));
        });
    }

    #[test]
    fn suspende_y_reanuda_aunque_ctrl_baje_y_suba_en_el_mismo_cuadro() {
        let mut raton = puntero((0.5, 0.5), 0);
        raton.tecla_pausa = Some("Key_Control".into());
        raton.disparo = Some(Punto::nuevo(0.8, 0.8));
        raton.disparo_con_clic = true;
        let mapa = Mapa { raton: Some(raton), ..Mapa::default() };
        let toques = toques(mapa, |motor, ctl| {
            let movimiento = Vec2::new(10.0, 0.0);
            motor.apuntando = true;
            motor.mover(movimiento, ctl, W, H);
            assert!(motor.boton(PointerButton::Primary, true, ctl, W, H));

            let mut previos = egui::Modifiers::NONE;
            let mut cambiar = |motor: &mut Motor, mods| {
                for (nombre, presionada) in crate::cambios_modificadores(&mut previos, mods) {
                    assert!(motor.tecla(nombre, presionada, false, ctl, W, H));
                }
            };
            cambiar(motor, egui::Modifiers::CTRL);
            assert!(!motor.cursor_bloqueado());
            motor.mover(movimiento, ctl, W, H);
            assert!(!motor.boton(PointerButton::Primary, true, ctl, W, H));

            cambiar(motor, egui::Modifiers::NONE);
            cambiar(motor, egui::Modifiers::NONE);
            assert!(motor.cursor_bloqueado());
            motor.mover(movimiento, ctl, W, H);
        });
        let acciones: Vec<_> = toques.into_iter().map(|(accion, _, _)| accion).collect();
        assert_eq!(acciones, [BAJAR, MOVER, BAJAR, SOLTAR, SOLTAR, BAJAR, MOVER]);
    }

    /// Sin «Ajustes», al salirse de la pantalla el dedo se levanta, baja otra vez en el ancla y sigue
    /// con el movimiento de ese momento; con `SIN_RECENTRAR`, sigue afuera.
    #[test]
    fn recentra_al_salirse_de_la_pantalla() {
        // 101 cuentas = 5.68125 % del ancho en una pantalla de 16:9; el ancla en 93.75 %.
        let mover_dos_veces = |motor: &mut Motor, ctl: &Control| {
            motor.apuntando = true;
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
        };
        let eventos = toques(Mapa { raton: Some(puntero((0.9375, 0.5), 0)), ..Mapa::default() }, mover_dos_veces);
        assert_eq!(eventos, vec![(BAJAR, 1200, 360), (MOVER, 1272, 360), (SOLTAR, 1272, 360), (BAJAR, 1200, 360), (MOVER, 1272, 360)]);
        let eventos = toques(Mapa { raton: Some(puntero((0.9375, 0.5), SIN_RECENTRAR)), ..Mapa::default() }, mover_dos_veces);
        assert_eq!(eventos, vec![(BAJAR, 1200, 360), (MOVER, 1272, 360), (MOVER, 1345, 360)]);
    }

    /// La pestaña «Gamepad»: un botón entra a la puntería, el joystick gira la cámara con su propia
    /// sensibilidad (como mover el mouse `palanca × 20` cuentas), se mezcla con el mouse sin saltos y
    /// el gatillo dispara.
    #[test]
    fn mando_como_bluestacks() {
        let mut r = puntero((0.75, 0.5), SIN_RECENTRAR);
        r.sens = 2.0;
        r.disparo = Some(Punto::nuevo(0.875, 0.75));
        r.mando = MandoApuntar {
            stick: "RightStick".into(),
            iniciar: "GamepadRightThumb".into(),
            disparar: "GamepadRTrigger".into(),
            ..MandoApuntar::default()
        };
        let eventos = toques(Mapa { raton: Some(r), ..Mapa::default() }, |motor, ctl| {
            motor.fijar_salida(Some(ctl.clone()), W, H);
            assert!(motor.usa_mando());
            motor.joysticks(Vec2::ZERO, Vec2::new(1.0, 0.0));
            assert!(!motor.apuntando, "sin entrar a la puntería, el joystick no hace nada");
            motor.boton_mando("GamepadRightThumb", true);
            motor.boton_mando("GamepadRightThumb", false);
            assert!(motor.apuntando);
            // Dentro de la zona muerta (15 %) no se mueve.
            motor.joysticks(Vec2::ZERO, Vec2::new(0.1, 0.0));
            motor.joysticks(Vec2::ZERO, Vec2::new(1.0, 0.0));
            motor.mover(Vec2::new(10.0, 0.0), ctl, W, H);
            motor.boton_mando("GamepadRTrigger", true);
            motor.boton_mando("GamepadRTrigger", false);
            // Si el motor se queda con su copia del canal, la prueba no termina de leerlo.
            motor.fijar_salida(None, W, H);
        });
        // 20 cuentas × 1 (mando) = 1.125 % del ancho → 974; luego 10 × 2 (mouse) → 40 en total → 988.
        assert_eq!(eventos, vec![(BAJAR, 960, 360), (MOVER, 974, 360), (MOVER, 988, 360), (BAJAR, 1120, 540), (SOLTAR, 1120, 540)]);
    }

    fn toque_con_mando(tecla: &str, boton: &str, x: f32) -> Nodo {
        let mut c: Clic = serde_json::from_value(serde_json::json!({ "key": tecla, "pos": { "x": x, "y": 0.5 } })).unwrap();
        if !boton.is_empty() {
            c.mando = vec![boton.into()];
        }
        Nodo::Clic(c, false)
    }

    /// Los botones del mando presionan la tecla de su control; con LB presionado, B hace lo de
    /// «LB + B» y no lo de «B»; un control sin tecla del teclado responde a su botón.
    #[test]
    fn botones_y_combinaciones_del_mando() {
        let mapa = Mapa {
            nodos: vec![
                toque_con_mando("C", "GamepadB", 0.25),
                toque_con_mando("Z", "GamepadLeftShoulder + GamepadB", 0.5),
                toque_con_mando("GamepadX", "", 0.75),
            ],
            ..Mapa::default()
        };
        let eventos = toques(mapa, |motor, ctl| {
            motor.fijar_salida(Some(ctl.clone()), W, H);
            assert!(motor.usa_mando());
            motor.boton_mando("GamepadB", true);
            motor.boton_mando("GamepadB", false);
            motor.boton_mando("GamepadLeftShoulder", true);
            motor.boton_mando("GamepadB", true);
            motor.boton_mando("GamepadB", false);
            motor.boton_mando("GamepadLeftShoulder", false);
            motor.boton_mando("GamepadX", true);
            motor.boton_mando("GamepadX", false);
            motor.fijar_salida(None, W, H);
        });
        assert_eq!(
            eventos,
            vec![(BAJAR, 320, 360), (SOLTAR, 320, 360), (BAJAR, 640, 360), (SOLTAR, 640, 360), (BAJAR, 960, 360), (SOLTAR, 960, 360)]
        );
    }

    fn con_proteccion(ancla: (f32, f32), tweaks: u32) -> Mapa {
        let mut r = puntero(ancla, tweaks);
        r.proteger = true;
        let d: Dpad = serde_json::from_value(serde_json::json!({
            "centerPos": { "x": 0.25, "y": 0.75 }, "upKey": "W", "downKey": "S", "leftKey": "A", "rightKey": "D",
            "upOffset": 0.1, "downOffset": 0.1, "leftOffset": 0.1, "rightOffset": 0.1
        }))
        .unwrap();
        Mapa { raton: Some(r), nodos: vec![Nodo::Dpad(d)], ..Mapa::default() }
    }

    /// Con un menú encima del juego, la puntería se pausa: el dedo de la cámara se levanta, el cursor
    /// queda libre y al volver el combate la cámara vuelve a bajar con el primer movimiento.
    #[test]
    fn un_menu_pausa_la_punteria_y_al_volver_se_reanuda() {
        let eventos = toques(Mapa { raton: Some(puntero((0.75, 0.5), SIN_RECENTRAR)), ..Mapa::default() }, |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(10.0, 0.0), ctl, W, H);
            assert!(motor.cursor_bloqueado());
            motor.pantalla_de_menu(true, ctl, W, H);
            assert!(!motor.cursor_bloqueado(), "con el menú, el cursor queda libre");
            motor.mover(Vec2::new(10.0, 0.0), ctl, W, H);
            motor.pantalla_de_menu(false, ctl, W, H);
            assert!(motor.cursor_bloqueado());
            motor.mover(Vec2::new(10.0, 0.0), ctl, W, H);
        });
        assert_eq!(eventos, vec![(BAJAR, 960, 360), (MOVER, 967, 360), (SOLTAR, 967, 360), (BAJAR, 960, 360), (MOVER, 967, 360)]);
    }

    /// Si la pausa de pantalla se queda pegada, activar o desactivar la puntería con la tecla la quita.
    #[test]
    fn la_tecla_de_punteria_manda_sobre_la_pausa_de_pantalla() {
        toques(Mapa { raton: Some(puntero((0.75, 0.5), SIN_RECENTRAR)), ..Mapa::default() }, |motor, ctl| {
            motor.apuntando = true;
            motor.pantalla_de_menu(true, ctl, W, H);
            assert!(!motor.cursor_bloqueado());
            motor.alternar_punteria(Some("Key_QuoteLeft"), ctl, W, H);
            assert!(!motor.apuntando);
            motor.alternar_punteria(Some("Key_QuoteLeft"), ctl, W, H);
            assert!(motor.apuntando && motor.cursor_bloqueado(), "la puntería vuelve a bloquear el cursor");
            assert!(motor.tomar_anulacion_pantalla());
            assert!(!motor.tomar_anulacion_pantalla());
        });
    }

    /// Al empezar a caminar, un dedo de cámara que lleva rato puesto se levanta y vuelve a bajar
    /// después del de moverse; uno recién puesto sigue igual.
    #[test]
    fn moverse_vuelve_a_poner_una_camara_vieja() {
        let eventos = toques(con_proteccion((0.75, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(16.0, 0.0), ctl, W, H);
            motor.tecla("W", true, false, ctl, W, H);
            motor.tecla("W", false, false, ctl, W, H);
            motor.apunte.as_mut().unwrap().desde -= CAMARA_VIEJA;
            motor.tecla("W", true, false, ctl, W, H);
        });
        let (camara, dpad) = ((960, 360), (320, 540));
        let tras = eventos.iter().position(|e| *e == (SOLTAR, 971, 360)).expect("la cámara se levanta");
        assert_eq!(eventos[0], (BAJAR, camara.0, camara.1));
        // Primero solo el D-pad (la cámara era nueva).
        assert_eq!(eventos[2], (BAJAR, dpad.0, dpad.1));
        assert_eq!(eventos[tras + 1], (BAJAR, dpad.0, dpad.1));
        assert_eq!(eventos.last(), Some(&(BAJAR, camara.0, camara.1)));
        assert_eq!(eventos.iter().filter(|e| e.0 == SOLTAR && e.1 == 971).count(), 1);
    }

    /// El dedo de la cámara no sale de la pantalla a lo ancho ni se queda quieto en la mitad izquierda.
    #[test]
    fn la_camara_no_se_queda_donde_se_camina() {
        let eventos = toques(con_proteccion((0.9375, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
        });
        // Por la derecha vuelve a bajar en el 60 %, para tener ancho por delante.
        assert_eq!(eventos, vec![(BAJAR, 1200, 360), (MOVER, 1272, 360), (SOLTAR, 1272, 360), (BAJAR, 768, 360), (MOVER, 840, 360)]);
        // Pasado el 55 % del ancho hacia la izquierda (el joystick de moverse), el dedo vuelve al ojo y
        // sigue con lo que se movió el mouse ahora, pero lejos del límite (al 92 %). 75 % − 300 cuentas = 58 %:
        // todavía dentro.
        let eventos = toques(con_proteccion((0.75, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(-300.0, 0.0), ctl, W, H);
            motor.mover(Vec2::new(-100.0, 0.0), ctl, W, H);
        });
        assert_eq!(eventos, vec![(BAJAR, 960, 360), (MOVER, 744, 360), (SOLTAR, 744, 360), (BAJAR, 1177, 360), (MOVER, 1105, 360)]);
        // Un dedo que se quedó a la izquierda (aquí, a mano) vuelve al ojo cuando el mouse se queda quieto.
        let eventos = toques(con_proteccion((0.75, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(-300.0, 0.0), ctl, W, H);
            motor.apunte.as_mut().unwrap().punto = (400, 360);
            motor.tick(ctl, W, H);
            motor.apunte.as_mut().unwrap().envio -= CAMARA_QUIETA;
            motor.tick(ctl, W, H);
            motor.tick(ctl, W, H);
        });
        assert_eq!(eventos, vec![(BAJAR, 960, 360), (MOVER, 744, 360), (SOLTAR, 400, 360), (BAJAR, 960, 360)]);
    }

    /// Tras volver a empezar por la derecha (ancla en el 60 %), la protección de la izquierda sigue
    /// puesta, y el dedo tampoco se queda fuera de la pantalla por arriba.
    #[test]
    fn la_proteccion_sigue_tras_volver_a_empezar() {
        let eventos = toques(con_proteccion((0.9375, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            // Ancla en 60 %: 300 cuentas a la izquierda pasan del 55 %.
            motor.mover(Vec2::new(-200.0, 0.0), ctl, W, H);
        });
        let n = eventos.len();
        assert_eq!(eventos[n - 3].0, SOLTAR, "{eventos:?}");
        assert_eq!(eventos[n - 2].0, BAJAR);
        assert_eq!(eventos[n - 1].0, MOVER);
        // Subir hasta salirse por arriba: vuelve a empezar.
        let eventos = toques(con_proteccion((0.75, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(0.0, -900.0), ctl, W, H);
        });
        assert!(eventos.iter().any(|e| e.0 == SOLTAR), "{eventos:?}");
    }

    /// Mientras se dispara, el dedo de la cámara no se levanta aunque se salga de la zona segura.
    #[test]
    fn disparando_no_se_levanta_la_camara() {
        let eventos = toques(con_proteccion((0.75, 0.5), SIN_RECENTRAR), |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(0.0, -300.0), ctl, W, H);
            motor.disparo = Some(Disparo { punto: Vec2::new(1061.0, 500.0), ultimo_ascenso: None });
            motor.mover(Vec2::new(0.0, -900.0), ctl, W, H);
            motor.mover(Vec2::new(-900.0, 0.0), ctl, W, H);
        });
        assert!(eventos.iter().all(|e| e.0 != SOLTAR), "{eventos:?}");
        assert!(eventos.iter().any(|e| e.0 == MOVER && e.2 < 0), "{eventos:?}");
    }

    /// El D-pad con joystick: el dedo va tan lejos como esté inclinado y se levanta al soltarlo.
    #[test]
    fn dpad_con_joystick() {
        let mut d: Dpad = serde_json::from_value(serde_json::json!({
            "centerPos": { "x": 0.25, "y": 0.75 }, "upKey": "W", "downKey": "S", "leftKey": "A", "rightKey": "D",
            "upOffset": 0.1, "downOffset": 0.1, "leftOffset": 0.1, "rightOffset": 0.1
        }))
        .unwrap();
        d.stick = "LeftStick".into();
        let eventos = toques(con(Nodo::Dpad(d)), |motor, ctl| {
            motor.fijar_salida(Some(ctl.clone()), W, H);
            assert!(motor.usa_mando() && motor.usa_joystick());
            motor.joysticks(Vec2::new(1.0, 0.0), Vec2::ZERO);
            motor.joysticks(Vec2::new(0.575, 0.0), Vec2::ZERO);
            motor.joysticks(Vec2::new(0.05, 0.0), Vec2::ZERO);
            motor.fijar_salida(None, W, H);
        });
        // Centro (320, 540); a tope, el radio (0.1 del ancho = 128 px); a medio camino de la zona muerta
        // al tope, la mitad.
        assert_eq!(eventos, vec![(BAJAR, 320, 540), (MOVER, 448, 540), (MOVER, 384, 540), (SOLTAR, 384, 540)]);
    }

    /// Cómo se guardan la tecla y el botón de una casilla: sin tecla del teclado, el botón va en la
    /// casilla; al ponerle tecla, el botón pasa a `gamepadKeys`, y al quitársela vuelve.
    #[test]
    fn tecla_y_boton_de_una_casilla() {
        let mut n = toque_con_mando("", "", 0.5);
        n.poner_mando(0, "GamepadA".into());
        assert_eq!((n.teclas()[0].as_str(), n.mando_de(0)), ("GamepadA", "GamepadA"));
        n.poner_tecla(0, "Key_Space".into());
        assert_eq!((n.teclas()[0].as_str(), n.mando_de(0), n.mando().unwrap().clone()), ("Key_Space", "GamepadA", vec!["GamepadA".to_string()]));
        n.poner_tecla(0, String::new());
        assert_eq!((n.teclas()[0].as_str(), n.mando().unwrap().len()), ("GamepadA", 0));
        n.poner_mando(0, String::new());
        assert_eq!((n.teclas()[0].as_str(), n.mando_de(0)), ("", ""));
        assert_eq!(etiqueta("GamepadLeftShoulder + GamepadX"), "LB + X");
    }

    /// «Mirar alrededor» como BlueStacks: se levanta la cámara, el ojo baja 100 ms después y el mouse
    /// lo arrastra; al soltar la tecla, la cámara vuelve con el primer movimiento pasados 50 ms.
    #[test]
    fn mirar_alrededor_como_bluestacks() {
        let mut r = puntero((0.75, 0.5), SIN_RECENTRAR);
        r.mirada_tecla = Some("Key_Alt".into());
        r.mirada_pos = Some(Punto::nuevo(0.5, 0.25));
        let eventos = toques(Mapa { raton: Some(r), ..Mapa::default() }, |motor, ctl| {
            motor.apuntando = true;
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            motor.tecla("Key_Alt", true, false, ctl, W, H);
            motor.mover(Vec2::new(50.0, 0.0), ctl, W, H);
            esperar(motor, ctl, 130);
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
            motor.tecla("Key_Alt", false, false, ctl, W, H);
            motor.mover(Vec2::new(10.0, 0.0), ctl, W, H);
            std::thread::sleep(Duration::from_millis(60));
            motor.mover(Vec2::new(101.0, 0.0), ctl, W, H);
        });
        assert_eq!(
            eventos,
            vec![
                (BAJAR, 960, 360),
                (MOVER, 1032, 360),
                (SOLTAR, 1032, 360),
                (BAJAR, 640, 180),
                (MOVER, 712, 180),
                (SOLTAR, 712, 180),
                (BAJAR, 960, 360),
                (MOVER, 1032, 360),
            ]
        );
    }

    #[test]
    fn tick_inactivo_actualiza_reloj_y_respeta_toques_pendientes() {
        let eventos = toques(Mapa::default(), |motor, ctl| {
            motor.ultimo_tick = Instant::now() - Duration::from_secs(1);
            let antes = Instant::now();
            motor.tick(ctl, W, H);
            assert!(motor.ultimo_tick >= antes);
            assert!(!motor.ocupado());
            motor.programar(Instant::now(), BAJAR, 0, 12, 34);
            motor.tick(ctl, W, H);
        });
        assert_eq!(eventos, vec![(BAJAR, 12, 34)]);
    }

    #[test]
    fn borde_levanta_el_dedo_si_el_cursor_sale_de_la_imagen() {
        let borde: Borde = serde_json::from_value(serde_json::json!({ "pos": { "x": 0.5, "y": 0.5 } })).unwrap();
        let eventos = toques(con(Nodo::Borde(borde)), |motor, ctl| {
            motor.puntero(Some((1.0, H / 2.0)), ctl, W, H);
            motor.tick(ctl, W, H);
            motor.puntero(None, ctl, W, H);
            motor.tick(ctl, W, H);
            assert!(!motor.ocupado());
        });
        assert_eq!(eventos.first().map(|e| e.0), Some(BAJAR));
        assert_eq!(eventos.last().map(|e| e.0), Some(SOLTAR));
    }

    #[test]
    #[ignore]
    fn medir_rutas_de_entrada() {
        let mapa = Mapa::desde_json(serde_json::from_str(include_str!("../../config/keymap/com.dts.freefireth.json")).unwrap()).unwrap();
        for _ in 0..5 {
            let eventos = toques(mapa.clone(), |motor, ctl| {
                let inicio = Instant::now();
                for _ in 0..100_000 {
                    motor.tick(std::hint::black_box(ctl), W, H);
                }
                eprintln!("[medicion] 100000 ticks inactivos: {:?}", inicio.elapsed());
                motor.apuntando = true;
                let inicio = Instant::now();
                for _ in 0..100_000 {
                    motor.mover(std::hint::black_box(Vec2::new(1.0, -1.0)), ctl, W, H);
                }
                eprintln!("[medicion] 100000 movimientos: {:?}", inicio.elapsed());
            });
            assert_eq!(eventos.len(), 100_001);
        }
    }

    #[test]
    fn toques_repetidos() {
        let n = Repetido { key: "F".into(), pos: Punto::nuevo(0.5, 0.5), veces: 3, hasta_soltar: false, por_segundo: 20.0, mando: Vec::new(), extra: Map::new() };
        let t = toques(con(Nodo::Repetido(n)), |m, c| {
            m.tecla("F", true, false, c, W, H);
            m.tecla("F", false, false, c, W, H);
            esperar(m, c, 250);
        });
        assert_eq!(t.iter().filter(|x| x.0 == BAJAR).count(), 3);
        assert_eq!(t.iter().filter(|x| x.0 == SOLTAR).count(), 3);
        assert!(t.iter().all(|x| (x.1, x.2) == (640, 360)));
    }

    #[test]
    fn script_toca_espera_y_desliza() {
        let n = ScriptNodo { key: "G".into(), pos: Punto::nuevo(0.5, 0.5), texto: "tap 50 50 20\nloop 2\ntap 10 10\nloopEnd\nswipe 10 10 20 20 60".into(), mando: Vec::new(), extra: Map::new() };
        let t = toques(con(Nodo::Script(n)), |m, c| {
            m.tecla("G", true, false, c, W, H);
            esperar(m, c, 400);
        });
        let bajadas: Vec<(i32, i32)> = t.iter().filter(|x| x.0 == BAJAR).map(|x| (x.1, x.2)).collect();
        assert_eq!(bajadas, vec![(640, 360), (128, 72), (128, 72), (128, 72)]);
        assert_eq!(t.last().map(|x| (x.0, x.1, x.2)), Some((SOLTAR, 256, 144)));
    }

    #[test]
    fn rueda_del_mouse_toca_arriba_y_abajo() {
        let n = RuedaNodo { arriba: Punto::nuevo(0.5, 0.1), abajo: Punto::nuevo(0.5, 0.9), extra: Map::new() };
        let t = toques(con(Nodo::Rueda(n)), |m, c| {
            assert!(m.rueda(1.0, c, W, H));
            esperar(m, c, 60);
            assert!(m.rueda(-1.0, c, W, H));
            esperar(m, c, 60);
        });
        assert_eq!(t, vec![(BAJAR, 640, 72), (SOLTAR, 640, 72), (BAJAR, 640, 648), (SOLTAR, 640, 648)]);
    }

    #[test]
    fn dpad_con_modificador_de_velocidad() {
        let d = Dpad {
            centro: Punto::nuevo(0.2, 0.7),
            arriba: "W".into(),
            abajo: "S".into(),
            izquierda: "A".into(),
            derecha: "D".into(),
            d_arriba: 0.04,
            d_abajo: 0.04,
            d_izquierda: 0.04,
            d_derecha: 0.04,
            tecla1: "Key_Shift".into(),
            radio1: 0.08,
            tecla2: String::new(),
            radio2: 0.0,
            velocidad: 0.0,
            activacion_ms: 0,
            velocidad_inicial: 0.0,
            zona_muerta: 0.0,
            mando: Vec::new(), stick: String::new(), extra: Map::new(),
        };
        let t = toques(con(Nodo::Dpad(d)), |m, c| {
            m.tecla("W", true, false, c, W, H);
            m.tecla("Key_Shift", true, false, c, W, H);
            m.tecla("W", false, false, c, W, H);
        });
        // Al centro, arriba con el radio normal, arriba con el de correr y soltar.
        assert_eq!(t, vec![(BAJAR, 256, 504), (MOVER, 256, 475), (MOVER, 256, 446), (SOLTAR, 256, 446)]);
    }

    #[test]
    fn zoom_con_la_rueda() {
        let z = Zoom {
            pos: Punto::nuevo(0.5, 0.5),
            acercar: "Key_Equal".into(),
            alejar: "Key_Minus".into(),
            modificador: String::new(),
            amplitud: 0.05,
            aceleracion: 1.0,
            velocidad: 2.0,
            modo: 0,
            espera_ms: 30,
            exclusivo: false,
            mando: Vec::new(), extra: Map::new(),
        };
        let t = toques(con(Nodo::Zoom(z)), |m, c| {
            assert!(m.rueda(1.0, c, W, H));
            esperar(m, c, 200);
        });
        // Dos dedos a 72 px del centro que se separan a 108 (72 + 0.05·720) y se levantan.
        assert_eq!(&t[..2], &[(BAJAR, 568, 360), (BAJAR, 712, 360)]);
        assert!(t.contains(&(MOVER, 532, 360)) && t.contains(&(MOVER, 748, 360)));
        assert_eq!(t.iter().filter(|x| x.0 == SOLTAR).count(), 2);
    }

    #[test]
    fn dpad_moba_va_hacia_el_cursor() {
        let n = MobaDpad { pos: Punto::nuevo(0.15, 0.75), radio: 0.1, heroe: Punto::nuevo(0.5, 0.5), velocidad_heroe: 2.0, cancelar: String::new(), mando: Vec::new(), extra: Map::new() };
        let t = toques(con(Nodo::MobaDpad(n)), |m, c| {
            m.puntero(Some((1000.0, 360.0)), c, W, H);
            m.boton(PointerButton::Secondary, true, c, W, H);
            m.boton(PointerButton::Secondary, false, c, W, H);
            esperar(m, c, 400);
        });
        // El joystick (192, 540) hacia la derecha con radio 72; se suelta solo al llegar.
        assert_eq!(&t[..2], &[(BAJAR, 192, 540), (MOVER, 264, 540)]);
        assert_eq!(t.last().map(|x| x.0), Some(SOLTAR));
    }

    #[test]
    fn habilidad_rapida_apunta_y_lanza_al_soltar() {
        let hb = MobaHabilidad {
            key: "Q".into(),
            pos: Punto::nuevo(0.8, 0.8),
            radio: 0.1,
            modo: 0,
            detener_dpad: false,
            cancelar: String::new(),
            cancelar_pos: None,
            mando: Vec::new(), extra: Map::new(),
        };
        let t = toques(con(Nodo::MobaHabilidad(hb)), |m, c| {
            // Cursor arriba del centro (sin D-pad MOBA, el personaje es el centro), a más del alcance.
            m.puntero(Some((640.0, 0.0)), c, W, H);
            m.tecla("Q", true, false, c, W, H);
            m.tecla("Q", false, false, c, W, H);
        });
        assert_eq!(t, vec![(BAJAR, 1024, 576), (MOVER, 1024, 504), (SOLTAR, 1024, 504)]);
    }

    #[test]
    fn rotar_gira_alrededor() {
        let r = Rotar { pos: Punto::nuevo(0.5, 0.5), horario: "E".into(), antihorario: "Q".into(), radio: 0.1, angulo: 0.0, velocidad: 900.0, activacion_ms: 0, mando: Vec::new(), extra: Map::new() };
        let t = toques(con(Nodo::Rotar(r)), |m, c| {
            m.tecla("E", true, false, c, W, H);
            esperar(m, c, 100);
            m.tecla("E", false, false, c, W, H);
        });
        assert_eq!(t[0], (BAJAR, 712, 360));
        // A 900°/s, en 100 ms da casi un cuarto de vuelta: pasa por abajo (y mayor que el centro).
        assert!(t.iter().any(|x| x.0 == MOVER && x.2 > 420));
        assert_eq!(t.last().map(|x| x.0), Some(SOLTAR));
    }

    /// Lee el mapeo de Free Fire (el de ZYKRO, o el de SwagPlayer) y comprueba que al volver a guardarlo no se pierde
    /// nada: `cargo test ida_y_vuelta -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn ida_y_vuelta() {
        let ruta = ["zykro", "swagplayer"].iter().map(|app| carpeta(app).join("com.dts.freefireth.json")).find(|r| r.exists()).unwrap();
        let original: Value = serde_json::from_slice(&std::fs::read(ruta).unwrap()).unwrap();
        let mapa = Mapa::desde_json(original.clone()).unwrap();
        let tipos: Vec<&str> = mapa
            .nodos
            .iter()
            .map(|n| match n {
                Nodo::Clic(_, false) => "clic",
                Nodo::Clic(_, true) => "doble",
                Nodo::Multi(_) => "multi",
                Nodo::Dpad(_) => "dpad",
                Nodo::Arrastre(_) => "arrastre",
                Nodo::Otro(_) => "OTRO",
                _ => "nuevo",
            })
            .collect();
        println!("nodos: {tipos:?}");
        println!("raton: {}", mapa.raton.is_some());
        let vuelta = mapa.a_json();
        fn claves(v: &Value, ruta: String, salida: &mut Vec<String>) {
            match v {
                Value::Object(o) => o.iter().for_each(|(k, v)| claves(v, format!("{ruta}.{k}"), salida)),
                Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| claves(v, format!("{ruta}[{i}]"), salida)),
                _ => salida.push(ruta),
            }
        }
        let (mut a, mut b) = (Vec::new(), Vec::new());
        claves(&original, String::new(), &mut a);
        claves(&vuelta, String::new(), &mut b);
        let faltan: Vec<_> = a.iter().filter(|k| !b.contains(k)).collect();
        println!("campos originales: {}, después de guardar: {}, perdidos: {faltan:?}", a.len(), b.len());
        assert!(faltan.is_empty());
    }
}
