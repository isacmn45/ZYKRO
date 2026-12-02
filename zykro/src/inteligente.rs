//! «Pantalla inteligente»: la puntería se apaga sola cuando el juego muestra un menú (la mochila, los
//! ajustes, el mapa grande…) y se prende al volver al combate, como el esquema «Smart» de BlueStacks.
//!
//! BlueStacks lo hace con 134 detecciones dentro de su motor gráfico (identifica los dibujos del
//! juego por el CRC de su textura), que aquí no se pueden usar. ZYKRO mira la imagen: unos pocos
//! marcadores, cada uno una región pequeña de la pantalla con su firma (la luminosidad en 16 × 16
//! celdas) de cuando el juego se ve bien. Se compara la forma del dibujo, no su brillo.
//! - `Requerido`: el icono de un botón de combate (saltar, agacharse, tumbarse…), que está igual en
//!   el entrenamiento y en partida. Si no se ve ninguno, hay un menú encima.
//! - `Bloqueo`: algo que solo aparece sobre el combate (como la X naranja que cierra el mapa grande).
//!
//! Las firmas de `inteligente_firmas.rs` salen de capturas reales (`cargo test marcadores -- --ignored
//! --nocapture` las genera de `~/.cache/zykro/pantallas/`). Las regiones se piden en fracciones de la
//! pantalla, así que sirven con cualquier resolución de Android.

use std::time::{Duration, Instant};

use crate::inteligente_firmas as firmas;

/// Celdas por lado de la firma.
pub const LADO: usize = 16;
pub type Firma = [u8; LADO * LADO];
/// Región en fracciones de la pantalla: x, y, ancho, alto.
pub type Region = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rol {
    Requerido,
    Bloqueo,
}

pub struct Marcador {
    /// Para quien lea las firmas.
    #[allow(dead_code)]
    pub nombre: &'static str,
    pub rol: Rol,
    pub region: Region,
    pub firma: Firma,
    /// Diferencia media (0–1) hasta la que se da por visto.
    pub tolerancia: f32,
}

/// Cuánto tiene que faltar el HUD (o verse un bloqueo) para dar por abierto un menú, y cuánto
/// tiene que verse el HUD para volver: así un destello o una explosión no apagan la puntería.
const ESPERA_MENU: Duration = Duration::from_millis(200);
const ESPERA_VOLVER: Duration = Duration::from_millis(50);
/// Cada cuánto se mira la imagen.
pub const CADA: Duration = Duration::from_millis(50);

/// Los marcadores de ese juego (solo Free Fire por ahora).
pub fn marcadores(paquete: &str) -> &'static [Marcador] {
    if paquete.starts_with("com.dts.freefire") {
        &firmas::FREE_FIRE
    } else {
        &[]
    }
}

/// La firma de `region` de una imagen de `ancho` × `alto` píxeles: la luminosidad media de cada celda.
pub fn firma(ancho: usize, alto: usize, region: Region, pixel: impl Fn(usize, usize) -> [u8; 3]) -> Firma {
    let (x0, y0) = (region.0 * ancho as f32, region.1 * alto as f32);
    let (w, h) = ((region.2 * ancho as f32).max(1.0), (region.3 * alto as f32).max(1.0));
    let mut salida = [0u8; LADO * LADO];
    for cy in 0..LADO {
        for cx in 0..LADO {
            let desde = |origen: f32, largo: f32, i: usize, tope: usize| {
                let a = ((origen + largo * i as f32 / LADO as f32).floor().max(0.0) as usize).min(tope.saturating_sub(1));
                let b = ((origen + largo * (i + 1) as f32 / LADO as f32).ceil().max(0.0) as usize).clamp(a + 1, tope.max(a + 1));
                (a, b)
            };
            let ((xa, xb), (ya, yb)) = (desde(x0, w, cx, ancho), desde(y0, h, cy, alto));
            let (mut suma, mut cuantos) = (0u32, 0u32);
            for y in ya..yb {
                for x in xa..xb {
                    let [r, g, b] = pixel(x, y);
                    suma += (299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000;
                    cuantos += 1;
                }
            }
            salida[cy * LADO + cx] = (suma / cuantos.max(1)) as u8;
        }
    }
    salida
}

/// Cuánto se diferencia la forma de dos firmas: 1 − correlación (0 = el mismo dibujo). No cambia con
/// el brillo ni el contraste, así que un icono sobre un botón translúcido se reconoce con cualquier
/// fondo. Una zona lisa (sin dibujo) no se parece a nada.
pub fn distancia(a: &Firma, b: &Firma) -> f32 {
    let media = |f: &Firma| f.iter().map(|v| *v as f32).sum::<f32>() / f.len() as f32;
    let (ma, mb) = (media(a), media(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (*x as f32 - ma, *y as f32 - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    // Desviación de menos de 5 niveles de gris: no hay dibujo que comparar.
    let lisa = 25.0 * a.len() as f32;
    if aa < lisa || bb < lisa {
        return 1.0;
    }
    (1.0 - ab / (aa * bb).sqrt()).max(0.0)
}

/// Lleva la cuenta de si hay un menú encima, con sus esperas.
#[derive(Default)]
pub struct Detector {
    /// Desde cuándo falta el HUD (o hay un bloqueo).
    mal_desde: Option<Instant>,
    bien_desde: Option<Instant>,
    /// El HUD se vio alguna vez con esta app: si su HUD está en otro sitio (o los marcadores no le
    /// sirven), nunca se apaga la puntería por error.
    visto: bool,
    en_menu: bool,
    ultimo: Option<Instant>,
    /// Para el registro de diagnóstico: lo último que se anotó.
    anotado: Option<((bool, bool), Instant)>,
}

impl Detector {
    /// El usuario activó o desactivó la puntería a mano: manda sobre lo que vea la pantalla. Se
    /// vuelve a pausar solo después de ver otra vez el HUD y luego un menú.
    pub fn anular(&mut self) {
        self.en_menu = false;
        self.mal_desde = None;
        self.bien_desde = None;
        self.visto = false;
    }

    /// Toca mirar la imagen.
    pub fn toca(&self, ahora: Instant) -> bool {
        self.ultimo.is_none_or(|u| ahora.duration_since(u) >= CADA)
    }

    /// Un paso con lo que se ve: `hud` si están todos los marcadores requeridos y `bloqueo` si se ve
    /// alguno de bloqueo. Devuelve si hay un menú encima.
    pub fn paso(&mut self, ahora: Instant, hud: bool, bloqueo: bool) -> bool {
        self.ultimo = Some(ahora);
        self.visto |= hud;
        if !self.visto {
            return false;
        }
        if hud && !bloqueo {
            self.mal_desde = None;
            let desde = *self.bien_desde.get_or_insert(ahora);
            if self.en_menu && ahora.duration_since(desde) >= ESPERA_VOLVER {
                self.en_menu = false;
            }
        } else {
            self.bien_desde = None;
            let desde = *self.mal_desde.get_or_insert(ahora);
            if !self.en_menu && ahora.duration_since(desde) >= ESPERA_MENU {
                self.en_menu = true;
            }
        }
        self.en_menu
    }

    /// Mira la imagen `buffer` con los marcadores de `paquete`.
    pub fn mirar(&mut self, ahora: Instant, buffer: &crate::video::Buffer, paquete: &str) -> bool {
        let marcadores = marcadores(paquete);
        if marcadores.is_empty() {
            return false;
        }
        let (mut hud, mut bloqueo) = (false, false);
        let mut distancias = [1f32; 8];
        let inicio = Instant::now();
        for (i, m) in marcadores.iter().enumerate() {
            let d = distancia(&buffer.firma(m.region), &m.firma);
            distancias[i.min(7)] = d;
            let visto = d <= m.tolerancia;
            match m.rol {
                Rol::Requerido => hud |= visto,
                Rol::Bloqueo => bloqueo |= visto,
            }
        }
        // Al diagnosticar: cuándo cambia lo que se ve y, mientras falta el HUD, cada segundo.
        let estado = (hud, bloqueo);
        if self.anotado.is_none_or(|(e, t)| e != estado || (!hud && ahora.duration_since(t) >= Duration::from_secs(1))) {
            self.anotado = Some((estado, ahora));
            crate::diagnostico::anotar(format_args!(
                "D hud={} bloqueo={} dist={:.2?} us={}",
                hud as u8, bloqueo as u8, &distancias[..marcadores.len().min(8)], inicio.elapsed().as_micros()
            ));
        }
        self.paso(ahora, hud, bloqueo)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn imagen(ancho: usize, alto: usize, f: impl Fn(usize, usize) -> u8) -> impl Fn(usize, usize) -> [u8; 3] {
        move |x, y| {
            let v = f(x * 1280 / ancho, y * 720 / alto);
            [v, v, v]
        }
    }

    /// La firma de una región da lo mismo a 720p que a 1080p (las regiones son fracciones).
    #[test]
    fn la_firma_no_depende_de_la_resolucion() {
        let dibujo = |x: usize, y: usize| if (150..170).contains(&x) && (15..30).contains(&y) { 230 } else { 40 };
        let region = (0.115, 0.018, 0.021, 0.034);
        let a = firma(1280, 720, region, imagen(1280, 720, dibujo));
        let b = firma(1920, 1080, region, imagen(1920, 1080, dibujo));
        assert!(distancia(&a, &b) < 0.04, "{}", distancia(&a, &b));
        let vacio = firma(1280, 720, region, imagen(1280, 720, |_, _| 40));
        assert!(distancia(&a, &vacio) > 0.2);
        assert!(distancia(&a, &a) < 1e-4);
        // El mismo dibujo con otro brillo y contraste sigue siendo el mismo.
        let tenue = firma(1280, 720, region, imagen(1280, 720, |x, y| dibujo(x, y) / 2 + 60));
        assert!(distancia(&a, &tenue) < 0.02, "{}", distancia(&a, &tenue));
    }

    #[test]
    fn el_menu_espera_para_abrirse_y_para_cerrarse() {
        let mut d = Detector::default();
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        // Sin haber visto el HUD nunca no se apaga nada.
        assert!(!d.paso(ms(0), false, false));
        assert!(!d.paso(ms(1000), false, false));
        assert!(!d.paso(ms(1100), true, false));
        // Un destello corto sin HUD no cuenta.
        assert!(!d.paso(ms(1200), false, false));
        assert!(!d.paso(ms(1300), false, false));
        assert!(!d.paso(ms(1350), true, false));
        // Un rato sin HUD: hay un menú.
        assert!(!d.paso(ms(2000), false, false));
        assert!(!d.paso(ms(2100), false, false));
        assert!(d.paso(ms(2200), false, false));
        // Con el HUD de vuelta, se reanuda en seguida.
        assert!(d.paso(ms(2250), true, false));
        assert!(!d.paso(ms(2300), true, false));
        // Un bloqueo (la X del mapa) con el HUD visible también cuenta.
        assert!(!d.paso(ms(3000), true, true));
        assert!(d.paso(ms(3200), true, true));
    }

    /// Activar o desactivar la puntería a mano manda: una pausa pegada se quita y no vuelve hasta ver
    /// de nuevo el HUD.
    #[test]
    fn anular_quita_la_pausa_hasta_ver_otra_vez_el_hud() {
        let mut d = Detector::default();
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        assert!(!d.paso(ms(0), true, false));
        assert!(d.paso(ms(1000), false, false) || d.paso(ms(1300), false, false));
        d.anular();
        assert!(!d.paso(ms(2000), false, false));
        assert!(!d.paso(ms(5000), false, false));
        assert!(!d.paso(ms(5100), true, false));
        assert!(!d.paso(ms(6000), false, false));
        assert!(d.paso(ms(6300), false, false));
    }

    /// Herramienta: genera `inteligente_firmas.rs` con las capturas de `~/.cache/zykro/pantallas/` (HUD,
    /// mochila, mapa, ajustes…, hechas con `capturar.sh`) y muestra cuánto se parece cada marcador en
    /// cada pantalla. `cargo test marcadores -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn marcadores() {
        use std::fmt::Write;
        let carpeta = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/zykro/pantallas");
        let leer = |nombre: &str| -> Option<(usize, usize, Vec<u8>)> {
            let archivo = std::fs::File::open(carpeta.join(format!("{nombre}.png"))).ok()?;
            let mut lector = png::Decoder::new(std::io::BufReader::new(archivo)).read_info().ok()?;
            let mut datos = vec![0; lector.output_buffer_size()?];
            let info = lector.next_frame(&mut datos).ok()?;
            let canales = info.color_type.samples();
            Some((info.width as usize, info.height as usize, datos.chunks_exact(canales).flat_map(|p| [p[0], p[1], p[2]]).collect()))
        };
        // Nombre, rol, región en píxeles de 1280 × 720, captura de referencia y tolerancia.
        let definiciones: [(&str, Rol, (f32, f32, f32, f32), &str, f32); 5] = [
            ("Saltar", Rol::Requerido, (1206.0, 489.0, 32.0, 34.0), "HUD", 0.2),
            ("Agacharse", Rol::Requerido, (1205.0, 632.0, 34.0, 34.0), "HUD", 0.2),
            ("Tumbarse", Rol::Requerido, (1093.0, 636.0, 38.0, 28.0), "HUD", 0.2),
            ("Boton central", Rol::Requerido, (990.0, 634.0, 32.0, 30.0), "HUD", 0.2),
            ("X naranja del mapa", Rol::Bloqueo, (1203.0, 33.0, 44.0, 40.0), "mapa", 0.1),
        ];
        let pantallas: Vec<(String, (usize, usize, Vec<u8>))> = ["", "juego", "partida"]
            .iter()
            .filter_map(|sub| std::fs::read_dir(carpeta.join(sub)).ok().map(|d| (sub, d)))
            .flat_map(|(sub, d)| d.flatten().map(move |e| (sub, e.path())))
            .filter(|(_, r)| r.extension().is_some_and(|x| x == "png"))
            .filter_map(|(sub, r)| {
                let nombre = r.file_stem()?.to_str()?.to_string();
                let nombre = if sub.is_empty() { nombre } else { format!("{sub}/{nombre}") };
                Some((nombre.clone(), leer(&nombre)?))
            })
            .collect();
        let mut codigo = String::from("//! Firmas de los marcadores (generadas por `cargo test marcadores -- --ignored --nocapture`).\nuse crate::inteligente::{Marcador, Rol};\n\n");
        let mut lista = String::new();
        for (nombre, rol, (x, y, w, h), referencia, tolerancia) in definiciones {
            let region = (x / 1280.0, y / 720.0, w / 1280.0, h / 720.0);
            let de = |(ancho, alto, datos): &(usize, usize, Vec<u8>)| {
                firma(*ancho, *alto, region, |px, py| {
                    let i = (py * ancho + px) * 3;
                    [datos[i], datos[i + 1], datos[i + 2]]
                })
            };
            let base = de(&pantallas.iter().find(|(n, _)| n == referencia).expect("falta la captura de referencia").1);
            println!("{nombre} ({rol:?}, tolerancia {tolerancia}); referencia «{referencia}»");
            for (otra, imagen) in &pantallas {
                println!("  {otra:12} diferencia {:.3}", distancia(&base, &de(imagen)));
            }
            let constante = nombre.to_uppercase().replace([' ', 'Ñ'], "_").replace("É", "E").replace("Ó", "O");
            let constante: String = constante.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            writeln!(codigo, "const {constante}: Firma = {base:?};").unwrap();
            writeln!(lista, "    Marcador {{ nombre: {nombre:?}, rol: Rol::{rol:?}, region: {region:?}, firma: {constante}, tolerancia: {tolerancia:?} }},").unwrap();
        }
        let codigo = codigo.replace("use crate::inteligente::{Marcador, Rol};", "use crate::inteligente::{Firma, Marcador, Rol};");
        let codigo = format!("{codigo}\npub const FREE_FIRE: [Marcador; 5] = [\n{lista}];\n");
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/inteligente_firmas.rs"), codigo).unwrap();
    }
}
