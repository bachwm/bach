use super::*;

fn svg(inside: &str) -> Vec<u8> {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 5">{inside}</svg>"#
    )
    .into_bytes()
}

fn png(size: (u32, u32), color: ColorType, bytes: &[u8]) -> Vec<u8> {
    let mut written = Vec::new();
    let mut encoder = png::Encoder::new(&mut written, size.0, size.1);
    encoder.set_color(color);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(bytes).unwrap();
    writer.finish().unwrap();
    written
}

fn at(shape: &Shape, x: usize, y: usize) -> u8 {
    shape.0[y * SIDE + x]
}

#[test]
fn a_drawing_stands_in_the_middle_of_its_square() {
    let shape = read(&svg(r#"<rect width="5" height="5" fill="red"/>"#)).unwrap();
    assert_eq!(at(&shape, 10, 48), 255);
    assert_eq!(at(&shape, 60, 48), 0);
    assert_eq!(at(&shape, 10, 20), 0);
    assert_eq!(at(&shape, 10, 75), 0);
}

#[test]
fn a_picture_is_fitted_into_its_square_whatever_its_size() {
    let half = |wide: usize, high: usize| {
        let row = |x: usize| [0, 0, 0, if x < wide / 2 { 255 } else { 0 }];
        let pixels: Vec<u8> = (0..wide * high).flat_map(|at| row(at % wide)).collect();
        read(&png((wide as u32, high as u32), ColorType::Rgba, &pixels)).unwrap()
    };
    for (wide, high) in [(2, 1), (20, 10), (96, 48), (1000, 500)] {
        let shape = half(wide, high);
        assert_eq!(at(&shape, 10, 48), 255, "{wide}");
        assert_eq!(at(&shape, 60, 48), 0, "{wide}");
        assert_eq!(at(&shape, 10, 20), 0, "{wide}");
    }
    let tall = half(2, 1000);
    assert!((120..=136).contains(&at(&tall, 47, 5)));
    assert_eq!(at(&tall, 48, 5), 0);
}

#[test]
fn a_thin_strip_that_covers_half_is_a_shape() {
    for (wide, high, full, clear) in [
        (96, 1, (10, 47), (80, 47)),
        (1, 96, (47, 10), (47, 80)),
        (900, 1, (10, 47), (80, 47)),
    ] {
        let (half, whole) = if wide > high {
            (wide / 2, high)
        } else {
            (wide, high / 2)
        };
        let strip = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}"><path d="M0 0h{half}v{whole}H0z"/></svg>"#
        );
        let shape = read(strip.as_bytes()).unwrap();
        assert_eq!(at(&shape, full.0, full.1), 255, "{wide}");
        assert_eq!(at(&shape, clear.0, clear.1), 0, "{wide}");
    }
}

#[test]
fn what_is_no_shape_on_a_clear_background_is_refused() {
    let why = |bytes: &[u8]| read(bytes).unwrap_err();
    assert_eq!(why(b""), "it is neither an SVG nor a PNG file");
    assert_eq!(why(b"\xff\xfe"), "it is neither an SVG nor a PNG file");
    assert_eq!(why(b"\x89PNG"), "it is a broken PNG file");
    assert_eq!(why(&svg("")), "nothing of it can be seen");
    let full = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M0 0h1v1H0z"/></svg>"#;
    assert_eq!(why(full), "it has no clear background");
    let solid = png((1, 1), ColorType::Rgb, &[1, 2, 3]);
    assert_eq!(why(&solid), "it has no clear background");
    let whole = png((1, 1), ColorType::Rgba, &[1, 2, 3, 255]);
    assert_eq!(why(&whole), "it has no clear background");
    for (wide, high) in [(2, 1), (1, 2), (300, 7), (7, 300), (96, 1), (1, 900)] {
        let whole = vec![255; (wide * high * 4) as usize];
        let whole = png((wide, high), ColorType::Rgba, &whole);
        assert_eq!(why(&whole), "it has no clear background", "{wide}");
        let whole = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}"><path d="M0 0h{wide}v{high}H0z"/></svg>"#
        );
        assert_eq!(
            why(whole.as_bytes()),
            "it has no clear background",
            "{wide}"
        );
    }
    let clear = png((1, 1), ColorType::Rgba, &[1, 2, 3, 0]);
    assert_eq!(why(&clear), "nothing of it can be seen");
    let large = png((1025, 1), ColorType::GrayscaleAlpha, &[255; 2050]);
    assert_eq!(why(&large), "it is larger than 1024 by 1024");
    let mut cut = png((8, 8), ColorType::Rgba, &[9; 256]);
    cut.truncate(60);
    assert_eq!(why(&cut), "it is a broken PNG file");
}

#[test]
fn a_drawing_cannot_reach_other_files() {
    let place = crate::icons::tests::Place::new();
    let other = place.path().join("other.svg");
    std::fs::write(&other, svg(r#"<rect width="5" height="5"/>"#)).unwrap();
    let link = other.display();
    let reads = svg(&format!(
        r#"<image width="10" height="5" xlink:href="{link}"/>"#
    ));
    assert_eq!(read(&reads).unwrap_err(), "nothing of it can be seen");
}

#[test]
fn a_shape_is_made_smaller_by_the_middle_of_what_it_covers() {
    let stripes: Vec<u8> = (0..SIDE * SIDE)
        .map(|at| if at % 2 == 0 { 200 } else { 0 })
        .collect();
    let shape = Shape(stripes);
    assert_eq!(shape.sized(SIDE), shape.0);
    assert_eq!(shape.sized(48), vec![100; 48 * 48]);
    let uneven = shape.sized(17);
    assert_eq!(uneven.len(), 17 * 17);
    assert!(uneven.iter().all(|part| (80..=120).contains(part)));
    let larger = shape.sized(192);
    assert_eq!(larger.len(), 192 * 192);
    assert!(shape.sized(0).is_empty());
}
