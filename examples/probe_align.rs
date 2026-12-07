//! Sonda de verificación: rasteriza la barra minimalista en headless y mide la
//! alineación vertical real de los glifos del transporte.
//!
//! A diferencia de medir los `Rect` de los widgets (que siempre salen
//! alineados porque egui los centra), aquí se tesselan las formas y se
//! rasterizan los triángulos para medir **dónde caen los píxeles de tinta de
//! cada glifo**. Así se detecta si, pese a compartir fuente, algún glifo queda
//! descentrado por tener métricas asimétricas.
//!
//! Uso: `cargo run --release --example probe_align`
use egui::epaint::{Color32, Mesh, Pos2, Rect, Vec2};

/// Paleta fija para que la clasificación por color sea sencilla.
const BG: Color32 = Color32::from_rgb(18, 8, 32);
const SURFACE: Color32 = Color32::from_rgb(57, 57, 57);
const ACCENT: Color32 = Color32::from_rgb(192, 76, 255);
const GLYPH: Color32 = Color32::from_rgb(255, 255, 255);

/// Rasterizador simple: buffer RGBA de `w × h` píxeles.
struct Raster {
    w: usize,
    h: usize,
    buf: Vec<[u8; 4]>,
}

impl Raster {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            buf: vec![[0, 0, 0, 0]; w * h],
        }
    }

    /// Rellena un triángulo interpolando el color de sus vértices (barycentric).
    fn triangle(&mut self, a: Pos2, b: Pos2, c: Pos2, ca: [u8; 4], cb: [u8; 4], cc: [u8; 4]) {
        let min_x = (a.x.min(b.x).min(c.x)).floor().max(0.0) as usize;
        let max_x = (a.x.min(b.x).min(c.x)).ceil() as usize;
        let min_y = (a.y.min(b.y).min(c.y)).floor().max(0.0) as usize;
        let max_y = (a.y.min(b.y).min(c.y)).ceil() as usize;
        let max_x = max_x.min(self.w.saturating_sub(1));
        let max_y = max_y.min(self.h.saturating_sub(1));

        let denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
        if denom.abs() < f32::EPSILON {
            return;
        }

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / denom;
                let w1 = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / denom;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let mut out = [0.0f32; 4];
                for ch in 0..4 {
                    out[ch] = ca[ch] as f32 * w0 + cb[ch] as f32 * w1 + cc[ch] as f32 * w2;
                }
                // Mezcla "over" sobre el buffer.
                let dst = &mut self.buf[x + y * self.w];
                let alpha = out[3] / 255.0;
                for ch in 0..4 {
                    dst[ch] = (out[ch] * alpha + dst[ch] as f32 * (1.0 - alpha)).round() as u8;
                }
            }
        }
    }
}

/// Tessela los shapes y los rasteriza en un buffer.
fn rasterize(
    ctx: &egui::Context,
    shapes: Vec<egui::epaint::ClippedShape>,
    w: usize,
    h: usize,
) -> Raster {
    let mut raster = Raster::new(w, h);
    let prims = ctx.tessellate(shapes, 1.0);
    for cp in &prims {
        if let egui::epaint::Primitive::Mesh(mesh) = &cp.primitive {
            rasterize_mesh(&mut raster, mesh, cp.clip_rect);
        }
    }
    raster
}

fn rasterize_mesh(raster: &mut Raster, mesh: &Mesh, clip: Rect) {
    let idx = &mesh.indices;
    let verts = &mesh.vertices;
    for tri in idx.chunks(3) {
        let (v0, v1, v2) = (
            &verts[tri[0] as usize],
            &verts[tri[1] as usize],
            &verts[tri[2] as usize],
        );
        // Recorte simple por el clip rect del panel.
        if (v0.pos.x < clip.min.x && v1.pos.x < clip.min.x && v2.pos.x < clip.min.x)
            || (v0.pos.x > clip.max.x && v1.pos.x > clip.max.x && v2.pos.x > clip.max.x)
        {
            continue;
        }
        let c = |v: &egui::epaint::Vertex| [v.color[0], v.color[1], v.color[2], v.color[3]];
        raster.triangle(v0.pos, v1.pos, v2.pos, c(v0), c(v1), c(v2));
    }
}

/// Clasifica un píxel por color más cercano entre la paleta conocida.
fn classify(px: [u8; 4]) -> char {
    let [r, g, b, a] = px;
    if a < 40 {
        return ' ';
    }
    let refs = [(' ', BG), ('.', SURFACE), ('A', ACCENT), ('#', GLYPH)];
    let mut best = '?';
    let mut best_d = f32::MAX;
    for &(ch, col) in &refs {
        let d = (r as i32 - col[0] as i32).pow(2)
            + (g as i32 - col[1] as i32).pow(2)
            + (b as i32 - col[2] as i32).pow(2);
        if (d as f32) < best_d {
            best_d = d as f32;
            best = ch;
        }
    }
    best
}

/// Imprime la región `[x0..x1] × [y0..y1]` como ASCII.
fn print_ascii(raster: &Raster, x0: usize, x1: usize, y0: usize, y1: usize) {
    for y in y0..y1 {
        let mut line = String::new();
        for x in x0..x1 {
            line.push(classify(raster.buf[x + y * raster.w]));
        }
        println!("{y:3} |{line}|");
    }
}

/// Centroide vertical de los píxeles "blancos" (glifo) dentro de un rango x.
fn glyph_centroid(raster: &Raster, x0: usize, x1: usize) -> Option<(f32, f32)> {
    let mut sum_w = 0.0f32;
    let mut sum_wy = 0.0f32;
    let mut min_y = usize::MAX;
    let mut max_y = 0usize;
    for y in 0..raster.h {
        for x in x0..x1 {
            let [r, g, b, a] = raster.buf[x + y * raster.w];
            if a < 40 {
                continue;
            }
            // "Blancura": canal mínimo (cercanía a blanco puro).
            let whiteness = r.min(g).min(b) as f32;
            if whiteness < 150.0 {
                continue;
            }
            sum_w += whiteness;
            sum_wy += whiteness * y as f32;
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    if sum_w > 0.0 {
        Some((sum_wy / sum_w, (max_y as f32 + 1.0) - min_y as f32))
    } else {
        None
    }
}

fn render_minimal(ctx: &egui::Context, playing: bool, rects: &mut Vec<Rect>) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::central_panel(&ctx.style())
                .fill(BG)
                .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // ▣
                let btn = egui::Button::new(
                    egui::RichText::new("▣")
                        .size(15.0)
                        .color(GLYPH)
                        .family(winamp_player::app::icon_font()),
                )
                .fill(SURFACE);
                rects.push(ui.add_sized(Vec2::new(26.0, 22.0), btn).rect);

                // ⏮
                let btn = egui::Button::new(
                    egui::RichText::new("⏮")
                        .size(15.0)
                        .color(GLYPH)
                        .family(winamp_player::app::icon_font()),
                )
                .fill(SURFACE);
                rects.push(ui.add_sized(Vec2::new(26.0, 22.0), btn).rect);

                // ▶ / ⏸
                let icon = if playing { "⏸" } else { "▶" };
                let play = egui::Button::new(
                    egui::RichText::new(icon)
                        .size(13.0)
                        .color(GLYPH)
                        .family(winamp_player::app::icon_font()),
                )
                .fill(ACCENT);
                rects.push(ui.add_sized(Vec2::new(32.0, 22.0), play).rect);

                // ⏭
                let btn = egui::Button::new(
                    egui::RichText::new("⏭")
                        .size(15.0)
                        .color(GLYPH)
                        .family(winamp_player::app::icon_font()),
                )
                .fill(SURFACE);
                rects.push(ui.add_sized(Vec2::new(26.0, 22.0), btn).rect);

                ui.add(egui::Label::new(
                    egui::RichText::new("Canción de prueba").strong(),
                ));
            });
        });
}

fn run_state(playing: bool) {
    let ctx = egui::Context::default();

    // Fuente de iconos idéntica a la de la aplicación.
    let mut defs = egui::epaint::text::FontDefinitions::default();
    defs.families.insert(
        winamp_player::app::icon_font(),
        vec!["emoji-icon-font".to_string()],
    );
    ctx.set_fonts(defs);

    // Estilo con el mismo espaciado que usa la app.
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    ctx.set_style(style);

    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_max(
            Pos2::new(0.0, 0.0),
            Pos2::new(360.0, 40.0),
        )),
        ..Default::default()
    };
    // `pixels_per_point` queda en su valor por defecto (1.0): el raster se
    // tessela explícitamente a 1.0 más abajo.

    let mut rects = Vec::new();
    let output = ctx.run(input, |ctx| render_minimal(ctx, playing, &mut rects));

    let raster = rasterize(&ctx, output.shapes, 360, 40);

    println!(
        "\n=== estado: {} ===",
        if playing {
            "REPRODUCIENDO (⏸)"
        } else {
            "DETENIDO (▶)"
        }
    );
    println!("Rects de botones:");
    for (i, r) in rects.iter().enumerate() {
        println!(
            "  botón {i}: x={:.1}..{:.1}  y={:.1}..{:.1}  (alto {:.1})",
            r.min.x,
            r.max.x,
            r.min.y,
            r.max.y,
            r.max.y - r.min.y
        );
    }

    println!("\nRaster (x 8..180):");
    print_ascii(&raster, 8, 180, 0, 40);

    println!("\nCentroide vertical del glifo por botón:");
    for (i, r) in rects.iter().enumerate() {
        if let Some((cy, h)) = glyph_centroid(&raster, r.min.x as usize, r.max.x as usize) {
            println!(
                "  botón {i} (x {}..{}): centroide y={cy:.2}  tinta alto={h:.1}px  centro del botón y={:.2}",
                r.min.x as usize,
                r.max.x as usize,
                (r.min.y + r.max.y) / 2.0
            );
        } else {
            println!("  botón {i}: sin glifo detectado");
        }
    }
}

fn main() {
    run_state(false);
    run_state(true);
}
