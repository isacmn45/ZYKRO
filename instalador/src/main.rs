//! Instalador con ventana de ZYKRO.
//!
//! Por ahora es solo la vista previa: revisa el equipo de verdad, pero al pulsar «Instalar» los
//! pasos se simulan y no se instala ni se cambia nada.

mod revision;

use std::f32::consts::TAU;
use std::time::Instant;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Mesh, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use egui_phosphor::regular as ic;
use revision::{Estado, Punto};

// La paleta de ZYKRO.
const FONDO: Color32 = Color32::from_rgb(0x1b, 0x17, 0x29);
const FONDO_CONTROL: Color32 = Color32::from_rgb(0x28, 0x22, 0x39);
const TENUE: Color32 = Color32::from_rgb(0x8a, 0x84, 0xa3);
const TEXTO: Color32 = Color32::from_rgb(0xee, 0xeb, 0xf6);
const ACENTO: Color32 = Color32::from_rgb(0xa8, 0x55, 0xf7);
const BIEN: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
const AVISO: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
const MAL: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);

const VENTANA: [f32; 2] = [780.0, 500.0];
const ANCHO_LADO: f32 = 250.0;
const LOGO: &[u8] = include_bytes!("../../zykro/assets/icono-sin-fondo.png");
const ICONO: &[u8] = include_bytes!("../../zykro/assets/icono.png");

/// Los pasos y cuántos segundos dura cada uno en la vista previa.
const PASOS: [(&str, f32); 4] = [
    ("Herramientas del sistema", 2.0),
    ("Permisos", 1.0),
    ("Preparando ZYKRO", 3.0),
    ("Descargando Android", 3.0),
];

#[derive(Clone, Copy, PartialEq)]
enum Pantalla {
    Bienvenida,
    Instalando(Instant),
    Listo,
}

struct Instalador {
    pantalla: Pantalla,
    revision: Vec<Punto>,
    logo: egui::TextureHandle,
    /// Para revisar el diseño: guarda una imagen de cada pantalla en esta carpeta y se cierra.
    capturas: Option<(std::path::PathBuf, usize, u32)>,
}

fn main() -> eframe::Result {
    let (rgba, width, height) = decodificar_png(ICONO);
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Instalar ZYKRO")
            .with_app_id("zykro")
            .with_inner_size(VENTANA)
            .with_resizable(false)
            .with_icon(egui::IconData { rgba, width, height }),
        ..Default::default()
    };
    eframe::run_native("Instalar ZYKRO", opciones, Box::new(|cc| Ok(Box::new(Instalador::nuevo(cc)))))
}

fn decodificar_png(datos: &[u8]) -> (Vec<u8>, u32, u32) {
    let mut lector = png::Decoder::new(std::io::Cursor::new(datos)).read_info().expect("PNG del programa");
    let mut rgba = vec![0; lector.output_buffer_size().expect("PNG del programa")];
    let info = lector.next_frame(&mut rgba).expect("PNG del programa");
    rgba.truncate(info.buffer_size());
    (rgba, info.width, info.height)
}

impl Instalador {
    fn nuevo(cc: &eframe::CreationContext) -> Instalador {
        let mut fuentes = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fuentes, egui_phosphor::Variant::Regular);
        cc.egui_ctx.set_fonts(fuentes);
        let mut v = egui::Visuals::dark();
        v.panel_fill = FONDO;
        v.widgets.inactive.weak_bg_fill = FONDO_CONTROL;
        cc.egui_ctx.set_visuals(v);
        let (rgba, w, h) = decodificar_png(LOGO);
        let imagen = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        Instalador {
            pantalla: Pantalla::Bienvenida,
            revision: revision::revisar(),
            logo: cc.egui_ctx.load_texture("logo", imagen, egui::TextureOptions::LINEAR),
            capturas: std::env::var_os("ZYKRO_INSTALADOR_CAPTURAS").map(|c| (c.into(), 0, 0)),
        }
    }

    /// La columna de la izquierda: el panal de ZYKRO con el logo.
    fn lado(&self, p: &Painter, r: Rect, t: f32) {
        degradado(p, r, Color32::from_rgb(0x2a, 0x15, 0x4d), Color32::from_rgb(0x0e, 0x09, 0x1a));
        let centro = Pos2::new(r.center().x, r.min.y + 170.0);
        brillo(p, centro, 150.0, Color32::from_rgba_unmultiplied(0x9d, 0x3b, 0xe8, 80));
        let lado = 26.0;
        let (paso_x, paso_y) = (lado * 3f32.sqrt(), lado * 1.5);
        let luz = (t * 0.14).fract() * (r.height() + 360.0) - 180.0;
        for fila in 0..=(r.height() / paso_y) as i32 + 1 {
            for columna in 0..=(r.width() / paso_x) as i32 + 1 {
                let x = columna as f32 * paso_x + if fila % 2 == 0 { 0.0 } else { paso_x / 2.0 };
                let y = fila as f32 * paso_y;
                let franja = (1.0 - ((y + x * 0.5 - luz) / 130.0).abs()).max(0.0);
                let tono = Color32::from_rgba_unmultiplied(0xa8, 0x6b, 0xff, (14.0 + 55.0 * franja * franja) as u8);
                hexagono(p, r.min + Vec2::new(x, y), lado * 0.92, Stroke::new(1.0, tono));
            }
        }
        for i in 0..3 {
            let fase = (t * 0.3 + i as f32 / 3.0).fract();
            let tono = Color32::from_rgb(0xc0, 0x84, 0xfc).gamma_multiply((1.0 - fase).powi(2) * 0.7);
            hexagono(p, centro, 44.0 + fase * 80.0, Stroke::new(1.5, tono));
        }
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(self.logo.id(), Rect::from_center_size(centro, Vec2::splat(112.0)), uv, Color32::WHITE);
        p.text(Pos2::new(r.center().x, centro.y + 100.0), Align2::CENTER_CENTER, "Z Y K R O", FontId::proportional(23.0), TEXTO);
        p.text(Pos2::new(r.center().x, centro.y + 128.0), Align2::CENTER_CENTER, "versión beta", FontId::proportional(12.0), ACENTO);
        p.text(Pos2::new(r.center().x, r.max.y - 26.0), Align2::CENTER_CENTER, "Android para jugar en Linux", FontId::proportional(12.0), TENUE);
    }

    fn bienvenida(&mut self, ui: &mut egui::Ui) {
        titulo(ui, "Instalar ZYKRO", "Primero revisamos tu equipo.");
        for punto in &self.revision {
            let (glifo, color) = match punto.estado {
                Estado::Bien => (ic::CHECK_CIRCLE, BIEN),
                Estado::Aviso => (ic::WARNING_CIRCLE, AVISO),
                Estado::Mal => (ic::X_CIRCLE, MAL),
            };
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.label(RichText::new(glifo).size(18.0).color(color));
                ui.add_sized([150.0, 20.0], |ui: &mut egui::Ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new(punto.nombre).size(13.5).color(TEXTO));
                    })
                    .response
                });
                ui.label(RichText::new(&punto.detalle).size(12.5).color(TENUE));
            });
        }
        let puede = self.revision.iter().all(|p| p.estado != Estado::Mal);
        ui.add_space(14.0);
        let texto = if puede {
            "Android descarga cerca de 1.1 GB, además de las herramientas que falten.\nSe pedirá tu contraseña una sola vez. No hace falta reiniciar."
        } else {
            "Este equipo todavía no puede usar ZYKRO: revisa lo marcado en rojo."
        };
        ui.label(RichText::new(texto).size(12.5).color(if puede { TENUE } else { MAL }));
        botones(ui, |ui| {
            if ui.add_enabled(puede, principal("Instalar")).clicked() {
                self.pantalla = Pantalla::Instalando(Instant::now());
            }
            if ui.add(secundario("Cancelar")).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn instalando(&mut self, ui: &mut egui::Ui, transcurrido: f32) {
        titulo(ui, "Instalando…", "Puede tardar unos minutos. No cierres esta ventana.");
        let total: f32 = PASOS.iter().map(|p| p.1).sum();
        let mut antes = 0.0;
        for (nombre, dura) in PASOS {
            let (hecho, ahora) = (transcurrido >= antes + dura, transcurrido >= antes && transcurrido < antes + dura);
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                let (marca, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                if hecho {
                    ui.painter().text(marca.center(), Align2::CENTER_CENTER, ic::CHECK_CIRCLE, FontId::proportional(19.0), BIEN);
                } else if ahora {
                    ui.put(marca, egui::Spinner::new().size(17.0).color(ACENTO));
                } else {
                    ui.painter().circle_stroke(marca.center(), 7.0, Stroke::new(1.5, TENUE.gamma_multiply(0.6)));
                }
                ui.add_space(6.0);
                ui.label(RichText::new(nombre).size(14.0).color(if hecho || ahora { TEXTO } else { TENUE }));
            });
            antes += dura;
        }
        ui.add_space(18.0);
        let avance = (transcurrido / total).min(1.0);
        barra(ui, avance);
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{:.0} %", avance * 100.0)).size(12.0).color(TENUE));
        if avance >= 1.0 {
            self.pantalla = Pantalla::Listo;
        }
    }

    fn listo(&mut self, ui: &mut egui::Ui) {
        titulo(ui, "¡Listo!", "ZYKRO quedó instalado en tu menú de aplicaciones.");
        ui.add_space(30.0);
        ui.vertical_centered(|ui| ui.label(RichText::new(ic::CHECK_CIRCLE).size(92.0).color(BIEN)));
        botones(ui, |ui| {
            if ui.add(principal("Abrir ZYKRO")).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if ui.add(secundario("Cerrar")).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn capturar(&mut self, ctx: &egui::Context) {
        let Some((carpeta, paso, cuadros)) = &mut self.capturas else { return };
        const NOMBRES: [&str; 3] = ["bienvenida", "instalando", "listo"];
        let imagen = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(imagen) = imagen {
            if let Ok(archivo) = std::fs::File::create(carpeta.join(format!("{}.png", NOMBRES[*paso]))) {
                let mut codificador = png::Encoder::new(archivo, imagen.width() as u32, imagen.height() as u32);
                codificador.set_color(png::ColorType::Rgba);
                let datos: Vec<u8> = imagen.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = codificador.write_header().and_then(|mut w| w.write_image_data(&datos));
            }
            *paso += 1;
            *cuadros = 0;
            match *paso {
                1 => self.pantalla = Pantalla::Instalando(Instant::now() - std::time::Duration::from_millis(3600)),
                2 => self.pantalla = Pantalla::Listo,
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        } else {
            *cuadros += 1;
            if *cuadros == 30 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Instalador {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = ctx.input(|i| i.time) as f32;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(FONDO)).show(ui, |ui| {
            let area = ui.max_rect();
            let izquierda = Rect::from_min_size(area.min, Vec2::new(ANCHO_LADO, area.height()));
            self.lado(&ui.painter_at(izquierda), izquierda, t);
            let derecha = Rect::from_min_max(Pos2::new(izquierda.max.x, area.min.y), area.max).shrink2(Vec2::new(34.0, 28.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(derecha), |ui| match self.pantalla {
                Pantalla::Bienvenida => self.bienvenida(ui),
                Pantalla::Instalando(desde) => self.instalando(ui, desde.elapsed().as_secs_f32()),
                Pantalla::Listo => self.listo(ui),
            });
            // Mientras sea la vista previa, que no haya dudas.
            ui.painter().text(
                Pos2::new(derecha.min.x, area.max.y - 10.0),
                Align2::LEFT_CENTER,
                "Vista previa: no se instala ni se cambia nada",
                FontId::proportional(10.5),
                TENUE,
            );
        });
        self.capturar(&ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

fn titulo(ui: &mut egui::Ui, grande: &str, chico: &str) {
    ui.label(RichText::new(grande).size(26.0).strong().color(TEXTO));
    ui.label(RichText::new(chico).size(13.0).color(TENUE));
    ui.add_space(20.0);
}

/// Los botones, abajo a la derecha (el primero que se agrega queda más a la derecha).
fn botones(ui: &mut egui::Ui, contenido: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
        ui.add_space(6.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.set_height(38.0);
            contenido(ui);
        });
    });
}

fn principal(texto: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(texto).size(14.0).strong().color(Color32::WHITE))
        .fill(ACENTO)
        .corner_radius(8.0)
        .min_size(Vec2::new(132.0, 36.0))
}

fn secundario(texto: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(texto).size(14.0).color(TEXTO)).corner_radius(8.0).min_size(Vec2::new(100.0, 36.0))
}

fn barra(ui: &mut egui::Ui, avance: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(4), FONDO_CONTROL);
    let lleno = Rect::from_min_size(r.min, Vec2::new(r.width() * avance, r.height()));
    ui.painter().rect_filled(lleno, CornerRadius::same(4), ACENTO);
}

fn hexagono(p: &Painter, c: Pos2, radio: f32, trazo: Stroke) {
    let puntos = (0..6).map(|i| c + Vec2::angled(TAU * (i as f32 / 6.0) - TAU / 4.0) * radio).collect();
    p.add(Shape::closed_line(puntos, trazo));
}

fn brillo(p: &Painter, c: Pos2, radio: f32, tono: Color32) {
    let mut malla = Mesh::default();
    malla.colored_vertex(c, tono);
    let n = 48;
    for i in 0..=n {
        malla.colored_vertex(c + Vec2::angled(i as f32 / n as f32 * TAU) * radio, Color32::TRANSPARENT);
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
