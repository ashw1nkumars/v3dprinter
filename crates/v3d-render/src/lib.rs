//! CPU preview renderer: sphere traces the signed distance field directly and composes four
//! views (isometric, front, top, right) into one image the agent can look at.

mod camera;
mod image;
mod scene;
mod text;

pub use image::Image;

use camera::Camera;
use scene::Scene;
use text::{draw_line, draw_text, text_height, text_width};
use v3d_core::{Aabb, Sdf, Vec3};

#[derive(Clone, Debug)]
pub struct RenderOptions {
    /// Width and height of the whole image in pixels; each of the four views gets half.
    pub size: u32,
    /// Box used to frame the views and to label dimensions. Default: the SDF's own bounds,
    /// which can be looser than the part; pass the mesh bounds for exact labels.
    pub bbox: Option<Aabb>,
}

impl Default for RenderOptions {
    fn default() -> RenderOptions {
        RenderOptions {
            size: 1024,
            bbox: None,
        }
    }
}

#[derive(Clone, Copy)]
enum View {
    Iso,
    Front,
    Top,
    Right,
}

impl View {
    fn name(self) -> &'static str {
        match self {
            View::Iso => "ISO",
            View::Front => "FRONT",
            View::Top => "TOP",
            View::Right => "RIGHT",
        }
    }

    /// Direction the camera looks along and the up vector.
    fn basis(self) -> (Vec3, Vec3) {
        let z = Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        match self {
            View::Iso => (
                Vec3 {
                    x: -1.0,
                    y: 1.0,
                    z: -0.9,
                }
                .normalized(),
                z,
            ),
            View::Front => (
                Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                z,
            ),
            View::Top => (
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
            ),
            View::Right => (
                Vec3 {
                    x: -1.0,
                    y: 0.0,
                    z: 0.0,
                },
                z,
            ),
        }
    }
}

const ACCENT: [u8; 3] = [200, 245, 96];
const DIM_TEXT: [u8; 3] = [120, 126, 133];
const HAIRLINE: [u8; 3] = [38, 41, 45];
const PLATE_LINE: [u8; 3] = [64, 69, 74];

/// Four views of the part in a 2x2 sheet: isometric, front, top and right.
pub fn render_preview(sdf: &Sdf, opts: &RenderOptions) -> Image {
    let panel = (opts.size.max(64) / 2).max(32);
    let bbox = opts.bbox.unwrap_or_else(|| sdf.bounds());
    let scene = Scene::new(sdf, bbox);
    let mut sheet = Image::new(panel * 2, panel * 2, scene::BACKGROUND);
    let views = [View::Iso, View::Front, View::Top, View::Right];
    for (i, view) in views.into_iter().enumerate() {
        let cam = Camera::fit(&bbox, view.basis(), panel);
        let mut img = scene.render(&cam, panel);
        annotate(&mut img, &cam, &bbox, view);
        let (ox, oy) = ((i as u32 % 2) * panel, (i as u32 / 2) * panel);
        for y in 0..panel {
            for x in 0..panel {
                sheet.set(ox + x, oy + y, img.get(x, y));
            }
        }
    }
    for k in 0..panel * 2 {
        sheet.set(panel, k, HAIRLINE);
        sheet.set(k, panel, HAIRLINE);
    }
    sheet
}

fn annotate(img: &mut Image, cam: &Camera, bbox: &Aabb, view: View) {
    let scale = (img.width / 256).max(1);
    let pad = (6 * scale) as i32;
    draw_text(img, pad, pad, view.name(), scale, DIM_TEXT);
    let size = bbox.size();
    let (min_px, max_px) = cam.project_box(bbox);
    let label = |v: f64| format!("{v:.1} mm");
    let th = text_height(scale) as i32;
    let (h_dim, v_dim) = match view {
        View::Front => (Some(size.x), Some(size.z)),
        View::Top => (Some(size.x), Some(size.y)),
        View::Right => (Some(size.y), Some(size.z)),
        View::Iso => (None, None),
    };
    if matches!(view, View::Front | View::Right) {
        let plate = Vec3 {
            x: cam.center.x,
            y: cam.center.y,
            z: 0.0,
        };
        let y = cam.project(plate).1 as i32;
        let margin = img.width as i32 / 16;
        draw_line(img, (margin, y), (img.width as i32 - margin, y), PLATE_LINE);
    }
    if let Some(w) = h_dim {
        let y = (max_px.1 + 8.0 * scale as f64) as i32;
        let (x0, x1) = (min_px.0 as i32, max_px.0 as i32);
        draw_line(img, (x0, y), (x1, y), ACCENT);
        draw_line(img, (x0, y - 3), (x0, y + 3), ACCENT);
        draw_line(img, (x1, y - 3), (x1, y + 3), ACCENT);
        let text = label(w);
        let tx = (x0 + x1) / 2 - text_width(&text, scale) as i32 / 2;
        draw_text(img, tx, y + 5 * scale as i32, &text, scale, ACCENT);
    }
    if let Some(h) = v_dim {
        let x = (min_px.0 - 8.0 * scale as f64) as i32;
        let (y0, y1) = (min_px.1 as i32, max_px.1 as i32);
        draw_line(img, (x, y0), (x, y1), ACCENT);
        draw_line(img, (x - 3, y0), (x + 3, y0), ACCENT);
        draw_line(img, (x - 3, y1), (x + 3, y1), ACCENT);
        let text = label(h);
        let tx = (x - 5 * scale as i32 - text_width(&text, scale) as i32).max(2);
        draw_text(img, tx, (y0 + y1) / 2 - th / 2, &text, scale, ACCENT);
    }
    if matches!(view, View::Iso) {
        let text = format!("{:.1} x {:.1} x {:.1} mm", size.x, size.y, size.z);
        let tx = img.width as i32 - pad - text_width(&text, scale) as i32;
        draw_text(
            img,
            tx.max(2),
            img.height as i32 - pad - th,
            &text,
            scale,
            ACCENT,
        );
    }
}
