//! Pantalla de carga mientras Android arranca: un fondo propio de ZYKRO que sale de su logo (panal de
//! hexágonos, ondas alrededor del ícono y trazos de velocidad) y abajo una franja con el paso actual y
//! una barra de progreso delgada.

use std::f32::consts::TAU;
use std::time::Instant;

use eframe::egui::{self, text::LayoutJob, Color32, CornerRadius, FontId, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextFormat, Vec2};

use crate::android::Etapa;
use crate::{ACENTO, FONDO, FONDO_HOVER, NOMBRE, TEXTO};

const ERROR: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

/// Se muestran de a uno, cada `CADA_CONSEJO` segundos.
const CONSEJOS: [&str; 7] = [
    "Arrastra hacia abajo desde el borde de arriba para ver las notificaciones, y hacia arriba para cerrarlas.",
    "Presiona ` para activar o suspender la puntería.",
    "F11 pone ZYKRO en pantalla completa.",
    "El botón del teclado, en la barra lateral, abre el menú de controles del juego.",
    "En «Apps abiertas», arrastra una app hacia arriba para cerrarla.",
    "Mantén presionado un espacio vacío del inicio para cambiar el fondo de pantalla.",
    "La rueda del mouse desplaza como si arrastraras el dedo.",
];
const CADA_CONSEJO: f64 = 6.0;

/// Lo que muestra la pantalla de carga (copiado del estado de Android).
pub struct Vista {
    pub etapa: Etapa,
    pub desde: Option<Instant>,
    pub mensaje: String,
    pub error: bool,
    /// Hay un cuadro de Android detrás (se perdió la conexión): se oscurece en vez de taparlo.
    pub sobre_video: bool,
    /// Ícono de la app, sin su cuadro de fondo.
    pub logo: egui::TextureId,
}

pub fn dibujar(ui: &egui::Ui, area: Rect, v: &Vista) {
    let p = ui.painter_at(area);
    let tiempo = ui.input(|i| i.time) as f32;
    // En ventanas bajas se encoge todo para que quepa.
    let e = (area.height() / 420.0).clamp(0.65, 1.0);
    let barra_alto = 40.0 * e;
    let escena = Rect::from_min_max(area.min, egui::pos2(area.max.x, area.max.y - barra_alto));

    if v.sobre_video {
        p.rect_filled(escena, 0.0, Color32::from_black_alpha(200));
    } else {
        let c = escena.center() - Vec2::new(0.0, 18.0 * e);
        fondo(&p, escena, c, e, tiempo);
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // Sin el cuadro de fondo el hexágono ocupa menos: se dibuja un poco más grande.
        p.image(v.logo, Rect::from_center_size(c, Vec2::splat(84.0 * e)), uv, Color32::WHITE);
        let mut nombre = LayoutJob::default();
        let formato = TextFormat { font_id: FontId::proportional(19.0 * e), color: TEXTO, extra_letter_spacing: 6.0 * e, ..Default::default() };
        nombre.append(NOMBRE, 0.0, formato);
        let nombre = p.layout_job(nombre);
        // El espaciado también queda tras la última letra: se compensa para centrar.
        p.galley(Pos2::new(c.x - (nombre.size().x - 6.0 * e) / 2.0, c.y + 42.0 * e), nombre, TEXTO);
    }

    // Las pistas (si el arranque se trabó) o el consejo, sobre la franja de abajo.
    let mut lineas = v.mensaje.lines();
    let espera = match v.etapa {
        Etapa::Conectar => "Esperando la imagen de Android…",
        _ => "Iniciando ZYKRO",
    };
    let paso = lineas.next().unwrap_or(espera);
    let pistas: Vec<&str> = lineas.collect();
    let fuente = FontId::proportional(12.5 * e);
    let texto = if pistas.is_empty() {
        let consejo = CONSEJOS[(tiempo as f64 / CADA_CONSEJO) as usize % CONSEJOS.len()];
        let mut t = LayoutJob::default();
        t.append("Consejo  ", 0.0, TextFormat { font_id: fuente.clone(), color: ACENTO, ..Default::default() });
        t.append(consejo, 0.0, TextFormat { font_id: fuente.clone(), color: TEXTO, ..Default::default() });
        t
    } else {
        LayoutJob::simple(pistas.join("\n"), fuente.clone(), TEXTO, escena.width() - 80.0 * e)
    };
    let texto = p.layout_job(texto);
    let caja = Rect::from_center_size(
        Pos2::new(escena.center().x, escena.max.y - 18.0 * e - texto.size().y / 2.0 - 8.0 * e),
        texto.size() + Vec2::new(28.0, 16.0) * e,
    );
    p.rect_filled(caja, CornerRadius::same((caja.height() / 2.0).min(14.0) as u8), Color32::from_black_alpha(130));
    p.galley(caja.center() - texto.size() / 2.0, texto, TEXTO);

    // Franja de abajo: el paso a la izquierda y la barra hasta el otro lado.
    let franja = Rect::from_min_max(egui::pos2(area.min.x, escena.max.y), area.max);
    p.rect_filled(franja, 0.0, FONDO);
    let color = if v.error { ERROR } else { TEXTO };
    let etiqueta = p.layout_no_wrap(paso.to_string(), FontId::proportional(13.0 * e), color);
    let x0 = franja.min.x + 14.0 * e;
    p.galley(Pos2::new(x0, franja.center().y - etiqueta.size().y / 2.0), etiqueta.clone(), color);
    let inicio = x0 + etiqueta.size().x + 16.0 * e;
    let barra = Rect::from_min_max(Pos2::new(inicio, franja.center().y - 1.5 * e), Pos2::new(franja.max.x - 14.0 * e, franja.center().y + 1.5 * e));
    let meta = if v.error { progreso(v).min(0.97) } else { progreso(v) };
    let avance = ui.ctx().animate_value_with_time(Id::new("carga-progreso"), meta, 0.5);
    p.rect_filled(barra, CornerRadius::same(2), FONDO_HOVER);
    let lleno = Rect::from_min_size(barra.min, Vec2::new(barra.width() * avance, barra.height()));
    p.rect_filled(lleno, CornerRadius::same(2), if v.error { ERROR } else { ACENTO });
    if !v.error {
        // Un destello recorre la parte llena.
        let fase = (tiempo * 0.7).fract();
        let x = lleno.min.x + (lleno.width() + 80.0 * e) * fase - 40.0 * e;
        let destello = Rect::from_center_size(Pos2::new(x, barra.center().y), Vec2::new(80.0 * e, barra.height())).intersect(lleno);
        if destello.width() > 0.0 {
            p.rect_filled(destello, CornerRadius::same(2), Color32::from_white_alpha(90));
        }
    }
}

/// El fondo: degradado oscuro, un panal que recorre una franja de luz, trazos de velocidad y ondas
/// hexagonales que salen del ícono (centrado en `c`).
fn fondo(p: &Painter, r: Rect, c: Pos2, e: f32, t: f32) {
    let (w, h) = (r.width(), r.height());
    degradado(p, r, color(0x17102B), color(0x08060F));
    brillo(p, c, Vec2::new(0.36 * w, 0.52 * h), Color32::from_rgba_unmultiplied(0x7C, 0x2D, 0xD9, 70));
    brillo(p, c, Vec2::splat(120.0 * e), Color32::from_rgba_unmultiplied(0xD9, 0x46, 0xB8, 60));

    // Panal: más tenue junto al ícono; una franja de luz lo cruza en diagonal cada pocos segundos.
    let lado = (h / 17.0).clamp(22.0, 46.0);
    let (paso_x, paso_y) = (lado * 3f32.sqrt(), lado * 1.5);
    let recorrido = w + h * 0.6 + 500.0;
    let luz = (t * 0.16).fract() * recorrido - 250.0;
    for fila in 0..=(h / paso_y) as i32 + 1 {
        for columna in 0..=(w / paso_x) as i32 + 1 {
            let x = columna as f32 * paso_x + if fila % 2 == 0 { 0.0 } else { paso_x / 2.0 };
            let y = fila as f32 * paso_y;
            let centro = r.min + Vec2::new(x, y);
            let lejos = ((centro - c).length() / (0.45 * w)).clamp(0.0, 1.0);
            let franja = (1.0 - ((x + y * 0.6 - luz) / 200.0).abs()).max(0.0);
            let alfa = 5.0 + 17.0 * lejos + 60.0 * franja * franja;
            let tono = Color32::from_rgba_unmultiplied(0xA8, 0x6B, 0xFF, alfa as u8);
            hexagono(p, centro, lado * 0.92, Stroke::new(1.0, tono));
        }
    }

    // Trazos de velocidad, como las líneas del logo: cruzan hacia la derecha dejando estela.
    for i in 0..22u32 {
        let largo = (50.0 + azar(i * 5) * 150.0) * e;
        let y = r.min.y + azar(i * 5 + 1) * h;
        let avance = (azar(i * 5 + 2) + t * (0.06 + azar(i * 5 + 3) * 0.16)).fract();
        let x = r.min.x - largo + avance * (w + largo * 2.0);
        let tono = color([0xA855F7, 0xEC4899, 0x67E8F9][(i % 3) as usize]).gamma_multiply(0.3 + 0.4 * azar(i * 5 + 4));
        estela(p, Pos2::new(x, y), largo, 1.0 + (i % 2) as f32, tono);
    }

    // Tres ondas que salen del ícono.
    for i in 0..3 {
        let fase = (t * 0.32 + i as f32 / 3.0).fract();
        let radio = (46.0 + fase * 150.0) * e;
        let tono = color(0xC084FC).gamma_multiply((1.0 - fase).powi(2) * 0.7);
        hexagono(p, c, radio, Stroke::new(1.5, tono));
    }
}

/// El contorno de un hexágono con las puntas arriba y abajo, como el del logo.
fn hexagono(p: &Painter, c: Pos2, radio: f32, trazo: Stroke) {
    let puntos = (0..6).map(|i| c + Vec2::angled(TAU * (i as f32 / 6.0) - TAU / 4.0) * radio).collect();
    p.add(Shape::closed_line(puntos, trazo));
}

/// Una línea que empieza transparente y termina del color `tono`.
fn estela(p: &Painter, desde: Pos2, largo: f32, grueso: f32, tono: Color32) {
    let mut malla = Mesh::default();
    let hasta = desde + Vec2::new(largo, 0.0);
    let medio = Vec2::new(0.0, grueso / 2.0);
    malla.colored_vertex(desde - medio, Color32::TRANSPARENT);
    malla.colored_vertex(hasta - medio, tono);
    malla.colored_vertex(hasta + medio, tono);
    malla.colored_vertex(desde + medio, Color32::TRANSPARENT);
    malla.add_triangle(0, 1, 2);
    malla.add_triangle(0, 2, 3);
    p.add(malla);
}

/// Un brillo redondo que se desvanece hacia afuera.
fn brillo(p: &Painter, c: Pos2, radio: Vec2, tono: Color32) {
    let mut malla = Mesh::default();
    malla.colored_vertex(c, tono);
    let n = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * TAU;
        malla.colored_vertex(c + Vec2::new(a.cos() * radio.x, a.sin() * radio.y), Color32::TRANSPARENT);
    }
    for i in 0..n {
        malla.add_triangle(0, 1 + i, 2 + i);
    }
    p.add(malla);
}

fn degradado(p: &Painter, r: Rect, arriba: Color32, abajo: Color32) {
    let mut malla = Mesh::default();
    malla.colored_vertex(r.left_top(), arriba);
    malla.colored_vertex(r.right_top(), arriba);
    malla.colored_vertex(r.right_bottom(), abajo);
    malla.colored_vertex(r.left_bottom(), abajo);
    malla.add_triangle(0, 1, 2);
    malla.add_triangle(0, 2, 3);
    p.add(malla);
}

fn color(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// De 0 a 1, fijo para cada `n`.
fn azar(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Avance estimado del arranque (0 a 1): cada paso ocupa un tramo de la barra y se acerca a su final
/// con el tiempo, sin llegar, porque no se sabe cuánto va a tardar.
fn progreso(v: &Vista) -> f32 {
    let s = v.desde.map(|d| d.elapsed().as_secs_f32()).unwrap_or(0.0);
    let acercar = |desde: f32, hasta: f32, ritmo: f32| desde + (hasta - desde) * (1.0 - (-s / ritmo).exp());
    match v.etapa {
        Etapa::Encender => acercar(0.03, 0.15, 2.0),
        Etapa::Arrancar => acercar(0.15, 0.85, 8.0),
        Etapa::Conectar => acercar(0.85, 0.98, 1.5),
    }
}
