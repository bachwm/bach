use std::fmt;
use std::io::Cursor;

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::backdrop::{Backdrop, Shrinking};

const MOST_ACROSS: usize = 16_384;
const MOST_DOTS: usize = 100_000_000;
const MOST_BYTES: usize = 3 * MOST_DOTS;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    NoPicture,
    TooLarge(usize, usize),
    TooMuchAtOnce(usize),
    Broken(String),
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPicture => f.write_str("it is neither a JPEG nor a PNG picture"),
            Self::TooLarge(width, height) => write!(
                f,
                "it has {width} by {height} dots, and 16384 along a side and 100 million in all are the most"
            ),
            Self::TooMuchAtOnce(bytes) => write!(
                f,
                "it is an interlaced PNG, which can only be unpacked as a whole; that takes {bytes} bytes, and {MOST_BYTES} are the most; saved without interlacing it can be read"
            ),
            Self::Broken(why) => write!(f, "it cannot be read: {why}"),
        }
    }
}

impl std::error::Error for Unusable {}

fn broken(why: impl fmt::Display) -> Unusable {
    Unusable::Broken(why.to_string())
}

fn small_enough(width: usize, height: usize) -> Result<(), Unusable> {
    if width > MOST_ACROSS || height > MOST_ACROSS || width * height > MOST_DOTS {
        return Err(Unusable::TooLarge(width, height));
    }
    Ok(())
}

impl Backdrop {
    pub fn from_file(bytes: &[u8]) -> Result<Self, Unusable> {
        if bytes.starts_with(PNG) {
            from_png(bytes)
        } else if bytes.starts_with(JPEG) {
            from_jpeg(bytes)
        } else {
            Err(Unusable::NoPicture)
        }
    }
}

fn from_jpeg(bytes: &[u8]) -> Result<Backdrop, Unusable> {
    let options = DecoderOptions::default()
        .set_max_width(MOST_ACROSS)
        .set_max_height(MOST_ACROSS)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(bytes), options);
    decoder.decode_headers().map_err(broken)?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| broken("it has no size"))?;
    small_enough(width, height)?;
    let dots = decoder.decode().map_err(broken)?;
    let mut small = Shrinking::new(width, height).ok_or_else(|| broken("it is empty"))?;
    for row in dots.as_chunks::<3>().0.chunks_exact(width) {
        small.takes(row.iter().copied());
    }
    Ok(small.finished())
}

fn from_png(bytes: &[u8]) -> Result<Backdrop, Unusable> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(broken)?;
    let (width, height) = (reader.info().width as usize, reader.info().height as usize);
    small_enough(width, height)?;
    let (colours, _) = reader.output_color_type();
    let mut small = Shrinking::new(width, height).ok_or_else(|| broken("it is empty"))?;
    if reader.info().interlaced {
        let size = reader
            .output_buffer_size()
            .ok_or(Unusable::TooLarge(width, height))?;
        if size > MOST_BYTES {
            return Err(Unusable::TooMuchAtOnce(size));
        }
        let mut dots = vec![0; size];
        reader.next_frame(&mut dots).map_err(broken)?;
        for row in dots.chunks_exact(width * colours.samples()) {
            takes(&mut small, row, colours);
        }
    } else {
        while let Some(row) = reader.next_row().map_err(broken)? {
            takes(&mut small, row.data(), colours);
        }
    }
    Ok(small.finished())
}

fn takes(small: &mut Shrinking, row: &[u8], colours: png::ColorType) {
    let seen = |part: u8, alpha: u8| {
        u8::try_from(u32::from(part) * u32::from(alpha) / 255).unwrap_or(u8::MAX)
    };
    match colours {
        png::ColorType::Grayscale => small.takes(row.iter().map(|&grey| [grey; 3])),
        png::ColorType::GrayscaleAlpha => small.takes(
            row.as_chunks::<2>()
                .0
                .iter()
                .map(|&[grey, alpha]| [seen(grey, alpha); 3]),
        ),
        png::ColorType::Rgba => small.takes(
            row.as_chunks::<4>()
                .0
                .iter()
                .map(|&[red, green, blue, alpha]| [red, green, blue].map(|part| seen(part, alpha))),
        ),
        png::ColorType::Rgb | png::ColorType::Indexed => {
            small.takes(row.as_chunks::<3>().0.iter().copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bach_kit::window::Dots;

    fn png(colours: png::ColorType, depth: png::BitDepth, width: u32, data: &[u8]) -> Vec<u8> {
        let row = width as usize * colours.samples() * depth as usize / 8;
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, (data.len() / row) as u32);
        encoder.set_color(colours);
        encoder.set_depth(depth);
        if colours == png::ColorType::Indexed {
            encoder.set_palette(vec![0, 0, 0, 120, 60, 30]);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        drop(writer);
        file
    }

    fn middle(backdrop: &Backdrop) -> Vec<u8> {
        let area = Dots {
            x: 50,
            y: 50,
            width: 1,
            height: 1,
        };
        backdrop.spread((100, 100), area)
    }

    #[test]
    fn every_kind_of_png_is_read() {
        use png::BitDepth::{Eight, Sixteen};
        use png::ColorType::{Grayscale, GrayscaleAlpha, Indexed, Rgb, Rgba};
        let coloured = png(Rgb, Eight, 40, &[120, 60, 30].repeat(1600));
        let expected = middle(&Backdrop::from_file(&coloured).unwrap());
        assert!(expected[2] > expected[1] && expected[1] > expected[0]);
        for file in [
            png(Rgba, Eight, 40, &[120, 60, 30, 255].repeat(1600)),
            png(Indexed, Eight, 40, &[1; 1600]),
            png(Rgb, Sixteen, 40, &[120, 120, 60, 60, 30, 30].repeat(1600)),
        ] {
            assert_eq!(middle(&Backdrop::from_file(&file).unwrap()), expected);
        }
        let grey = png(Grayscale, Eight, 40, &[90; 1600]);
        let grey = middle(&Backdrop::from_file(&grey).unwrap());
        assert!(grey[0] == grey[1] && grey[1] == grey[2] && grey[0] > 50);
        let half = png(GrayscaleAlpha, Eight, 40, &[180, 128].repeat(1600));
        assert_eq!(middle(&Backdrop::from_file(&half).unwrap()), grey);
    }

    #[test]
    fn a_jpeg_is_read() {
        let file = include_bytes!("../../tests/two-colours.jpg");
        let backdrop = Backdrop::from_file(file).unwrap();
        let area = |x| Dots {
            x,
            y: 45,
            width: 1,
            height: 1,
        };
        let left = backdrop.spread((160, 90), area(5));
        let right = backdrop.spread((160, 90), area(155));
        assert!(left[2] > left[0] + 40, "{left:?} is not red");
        assert!(right[0] > right[2] + 40, "{right:?} is not blue");
    }

    #[test]
    fn what_is_no_picture_or_a_broken_one_is_refused_with_a_reason() {
        let refused = |bytes: &[u8]| Backdrop::from_file(bytes).err();
        assert_eq!(refused(b""), Some(Unusable::NoPicture));
        assert_eq!(refused(b"GIF89a"), Some(Unusable::NoPicture));
        let whole = png(png::ColorType::Rgb, png::BitDepth::Eight, 40, &[120; 4800]);
        for length in [8, 20, 40, whole.len() / 2] {
            let refused = refused(&whole[..length]);
            assert!(matches!(refused, Some(Unusable::Broken(_))), "{length}");
        }
        let jpeg = include_bytes!("../../tests/two-colours.jpg");
        for length in [3, 10, 100] {
            let refused = refused(&jpeg[..length]);
            assert!(matches!(refused, Some(Unusable::Broken(_))), "{length}");
        }
    }

    fn claims(colours: png::ColorType, width: u32, height: u32, interlaced: bool) -> Vec<u8> {
        let data = vec![120; 1600 * colours.samples()];
        let mut file = png(colours, png::BitDepth::Eight, 40, &data);
        file.truncate(33);
        file[16..20].copy_from_slice(&width.to_be_bytes());
        file[20..24].copy_from_slice(&height.to_be_bytes());
        file[28] = u8::from(interlaced);
        let sum = crc(&file[12..29]);
        file[29..33].copy_from_slice(&sum.to_be_bytes());
        file.extend_from_slice(&[0, 0, 0, 0]);
        file.extend_from_slice(b"IDAT");
        file.extend_from_slice(&crc(b"IDAT").to_be_bytes());
        file
    }

    #[test]
    fn a_huge_picture_is_refused_before_it_is_read() {
        for interlaced in [false, true] {
            let file = claims(png::ColorType::Rgb, 16_000, 16_000, interlaced);
            let refused = Backdrop::from_file(&file).err();
            assert_eq!(refused, Some(Unusable::TooLarge(16_000, 16_000)));
        }
    }

    #[test]
    fn an_interlaced_picture_that_takes_too_much_at_once_says_so() {
        let refused = |interlaced| {
            let file = claims(png::ColorType::Rgba, 10_000, 8_000, interlaced);
            Backdrop::from_file(&file).err()
        };
        let too_much = Unusable::TooMuchAtOnce(320_000_000);
        assert!(
            too_much
                .to_string()
                .contains("320000000 bytes, and 300000000")
        );
        assert_eq!(refused(true), Some(too_much));
        assert!(matches!(refused(false), Some(Unusable::Broken(_))));
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(u32::MAX, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xedb8_8320 * (sum & 1))
            })
        })
    }
}
