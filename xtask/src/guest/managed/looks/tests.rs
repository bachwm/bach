use super::*;

const SIZE: (usize, usize) = (1024, 768);

fn painted(spots: &[Spot], but: Option<usize>) -> Shot {
    let mut pixels = vec![0; SIZE.0 * SIZE.1 * 3];
    for (which, spot) in spots.iter().enumerate() {
        let start = (spot.at.1 * SIZE.0 + spot.at.0) * 3;
        for channel in 0..3 {
            let (least, most) = (spot.least[channel], spot.most[channel]);
            let middle = least + (most - least) / 2;
            let wrong = if most < 255 { most + 1 } else { least - 1 };
            pixels[start + channel] = if but == Some(which) { wrong } else { middle };
        }
    }
    Shot {
        width: SIZE.0,
        pixels,
    }
}

#[test]
fn every_look_that_is_missing_is_named() {
    type Lacks = fn(&Shot) -> Vec<String>;
    let looks: [(&[Spot], Lacks); 3] = [
        (&DRESSED, Shot::undressed),
        (&PLAIN, Shot::dressed),
        (&SMALL, Shot::whole),
    ];
    for (spots, lacks) in looks {
        assert_eq!(lacks(&painted(spots, None)), Vec::<String>::new());
        for (which, spot) in spots.iter().enumerate() {
            let said = lacks(&painted(spots, Some(which)));
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].starts_with(spot.what), "{said:?}");
        }
    }
    assert!(!painted(&DRESSED, None).dressed().is_empty());
    assert!(!painted(&DRESSED, None).whole().is_empty());
    assert!(!painted(&PLAIN, None).undressed().is_empty());
}

#[test]
fn a_picture_smaller_than_the_screen_shows_nothing() {
    let small = Shot {
        width: 2,
        pixels: vec![255; 12],
    };
    assert_eq!(small.undressed().len(), DRESSED.len());
    assert_eq!(small.at((1, 1)), Some([255; 3]));
    assert_eq!(small.at((2, 1)), None);
    assert_eq!(small.at((0, 2)), None);
}

fn png_of(color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 2, 1);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
    png
}

#[test]
fn a_screenshot_is_read_as_bachctl_writes_it() {
    let shot = Shot::read(&png_of(png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6])).unwrap();
    assert_eq!(shot.at((0, 0)), Some([1, 2, 3]));
    assert_eq!(shot.at((1, 0)), Some([4, 5, 6]));
    assert!(Shot::read(&png_of(png::ColorType::Grayscale, &[1, 2])).is_err());
    assert!(Shot::read(b"no picture").is_err());
}

#[test]
fn a_missing_look_is_waited_for_longer_only_while_bach_leaves_effects_out() {
    let healthy = "drawing: with the GPU\nsession: active\n";
    let strained = "drawing: with the GPU\neffects: degraded: blurs are left out\n";
    let started = Instant::now();
    let at = |seconds: u64| started + Duration::from_secs(seconds);

    let mut patience = Patience::from(started);
    assert!(!patience.ends(healthy, at(15)));
    assert!(patience.ends(healthy, at(16)));

    let mut patience = Patience::from(started);
    assert!(!patience.ends(strained, at(14)));
    assert!(!patience.ends(strained, at(28)));
    assert!(!patience.ends(healthy, at(43)));
    assert!(patience.ends(healthy, at(44)));

    let mut patience = Patience::from(started);
    assert!((1..=120).all(|second| !patience.ends(strained, at(second))));
    assert!(patience.ends(strained, at(121)));

    let mut patience = Patience::from(started).at_most(at(5));
    assert!(!patience.ends(strained, at(5)));
    assert!(patience.ends(strained, at(6)));
}

#[test]
fn bach_is_left_alone_while_the_same_effects_are_left_out() {
    let healthy = "drawing: the GPU\nsession: active\n";
    let blurs = "effects: degraded: animations and blurs are left out\nframes: 1\n";
    let later = "effects: degraded: animations and blurs are left out\nframes: 9\n";
    let motion = "effects: degraded: animations are left out\nframes: 9\n";
    let soon = Duration::from_millis(100);

    let after = Duration::from_secs;

    let mut quiet = Quiet::from(healthy);
    assert!(quiet.ends(healthy, soon));
    assert!(quiet.ends(blurs, soon));
    assert!(!quiet.ends(later, soon));
    assert!(!quiet.ends(later, after(11)));
    assert!(quiet.ends(later, after(12)));
    assert!((0..24).all(|second| !quiet.ends(later, after(second))));
    assert!(quiet.ends(later, after(24)));
    assert!(quiet.ends(motion, soon));
    assert!(!quiet.ends(motion, after(11)));
    assert!(quiet.ends(motion, after(12)));
    assert!(quiet.ends(healthy, soon));
}

#[test]
fn the_numbers_bach_draws_are_told_from_an_empty_screen() {
    let mut shot = painted(&[], None);
    assert_eq!(shot.numbered(), Vec::<String>::new());
    assert_eq!(shot.unnumbered().len(), 2);
    shot.pixels[..3].copy_from_slice(&INK);
    assert_eq!(shot.numbered().len(), 1);
    assert_eq!(shot.unnumbered().len(), 1);
    shot.pixels[3..6].copy_from_slice(&GROUND);
    assert_eq!(shot.numbered().len(), 2);
    assert_eq!(shot.unnumbered(), Vec::<String>::new());
}
