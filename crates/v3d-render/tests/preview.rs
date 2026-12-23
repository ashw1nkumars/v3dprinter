use std::path::PathBuf;
use v3d_core::{vec3, Sdf};
use v3d_render::{render_preview, Image, RenderOptions};

fn part() -> Sdf {
    Sdf::cuboid(24.0, 16.0, 6.0, 1.0)
        .translate(vec3(0.0, 0.0, 3.0))
        .difference(&Sdf::cylinder(2.5, 20.0).translate(vec3(7.0, 0.0, 0.0)))
        .union(&Sdf::sphere(4.0).translate(vec3(-6.0, 0.0, 8.0)))
}

fn decode(bytes: &[u8]) -> Image {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    Image {
        width: info.width,
        height: info.height,
        data: buf[..info.buffer_size()].to_vec(),
    }
}

fn small() -> Image {
    render_preview(
        &part(),
        &RenderOptions {
            size: 192,
            bbox: None,
        },
    )
}

#[test]
fn matches_the_golden_image() {
    let img = small();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/preview.png");
    if std::env::var("UPDATE_GOLDEN").is_ok() || !path.exists() {
        std::fs::write(&path, img.encode_png().unwrap()).unwrap();
    }
    let want = decode(&std::fs::read(&path).unwrap());
    assert_eq!((img.width, img.height), (want.width, want.height));
    let mut sum = 0u64;
    let mut far = 0usize;
    for (a, b) in img.data.chunks(3).zip(want.data.chunks(3)) {
        let d = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        sum += d as u64;
        far += usize::from(d > 24);
    }
    let pixels = (img.width * img.height) as usize;
    let mean = sum as f64 / pixels as f64;
    assert!(mean < 0.5, "mean difference {mean}");
    assert!(far * 100 <= pixels, "{far} of {pixels} pixels differ a lot");
}

#[test]
fn rendering_is_deterministic() {
    assert_eq!(small(), small());
}

#[test]
fn sheet_has_four_views_with_the_part_in_each() {
    let img = small();
    assert_eq!((img.width, img.height), (192, 192));
    let panel = 96;
    let bg = [12, 13, 14];
    for (ox, oy) in [(0, 0), (panel, 0), (0, panel), (panel, panel)] {
        let lit = (0..panel)
            .flat_map(|y| (0..panel).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = img.get(ox + x, oy + y);
                p[0] > 120 && p[2] > 120 && p != bg
            })
            .count();
        assert!(
            lit > 200,
            "panel at ({ox},{oy}) shows only {lit} bright pixels"
        );
    }
}

#[test]
fn top_view_shows_the_hole_and_the_grid() {
    let img = render_preview(
        &part(),
        &RenderOptions {
            size: 512,
            bbox: None,
        },
    );
    let (ox, oy, panel) = (0, 256, 256);
    // the hole is at x = +7: darker than the plate beside it, and we see the plate grid through it
    let scale = 256.0 * 0.54 / 24.0;
    let hole = img.get(ox + (128.0 + 7.0 * scale) as u32, oy + 128);
    let plate = img.get(ox + (128.0 + 10.0 * scale) as u32, oy + 128);
    assert!(hole[0] < plate[0] - 40, "hole {hole:?} plate {plate:?}");
    // outside the part but inside the plate square there are grid lines
    let row: Vec<_> = (0..panel).map(|x| img.get(ox + x, oy + 20)).collect();
    assert!(row.iter().any(|p| p[0] > 40 && p[0] < 90));
}
