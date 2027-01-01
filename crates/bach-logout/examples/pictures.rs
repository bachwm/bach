use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::{env, fs};

use bach_kit::look::Faces;
use bach_kit::window::picture::Picture;
use bach_locale::Texts;
use bach_logout::Open;
use bach_logout::act::Act;
use bach_logout::panel::{Look, Panel};
use bach_logout::veil::veiled;
use bach_theme::BUILT_IN;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const SCREEN: (u32, u32) = (1920, 1080);

fn desktop() -> Option<Picture> {
    let (width, height) = SCREEN;
    let dots = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let dots = dots.flat_map(|(x, y)| {
        let inside = (240..1290).contains(&x) && (130..860).contains(&y);
        let line = (y / 12) % 2 == 0 && x % 700 < 80 + (y / 24 * 97) % 460;
        match (inside, line) {
            (true, true) => [190, 200, 210, 0],
            (true, false) => [46, 34, 30, 0],
            _ => [
                (120 + y / 9) as u8,
                (60 + x / 16) as u8,
                (90 + x / 24) as u8,
                0,
            ],
        }
    });
    Picture::new(width, height, dots.collect())
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = env::args_os().nth(1).ok_or("name a folder")?;
    let folder = Path::new(&folder);
    fs::create_dir_all(folder)?;
    let screen = desktop().ok_or("no desktop")?;
    let (width, height) = SCREEN;
    let window = |window, title: &str| Open {
        window,
        title: title.to_owned(),
        app: String::new(),
    };
    let open = [window(1, "notes.md (changed) – Text editor")];
    let names = ["work".to_owned()];
    for (shade, colours) in [("dark", BUILT_IN.dark), ("light", BUILT_IN.light)] {
        for language in ["en", "ru", "he"] {
            let name = OsString::from(format!("{language}.UTF-8"));
            let texts = Texts::of_the_logout(|asked| (asked == "LC_ALL").then(|| name.clone()));
            let faces = Faces::built_in().ok_or("no font")?;
            let look = Look { faces, colours };
            let faces = &look.faces;
            let panels = [
                ("menu", Panel::row(&texts)),
                ("open", Panel::still_open(Act::LogOut, &open, &texts, faces)),
                (
                    "somebody",
                    Panel::somebody_else(Act::Restart, &names, &texts, faces),
                ),
            ];
            for (what, mut panel) in panels {
                panel.fits(SCREEN);
                let is_menu = what != "open";
                let mut whole = Pixmap::new(width, height).ok_or("no memory")?;
                let paint = PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..PixmapPaint::default()
                };
                let behind = if is_menu {
                    veiled(&screen, colours.background)
                } else {
                    screen.shrunk(SCREEN)
                };
                let behind = behind.ok_or("no picture")?;
                let grows = Transform::from_scale(
                    width as f32 / behind.width() as f32,
                    height as f32 / behind.height() as f32,
                );
                whole.draw_pixmap(0, 0, behind.as_ref(), &paint, grows, None);
                let front = panel.paint(&look, 1.0).ok_or("no panel")?;
                let left = (width - front.width()) / 2;
                let top = height - front.height();
                let top = if is_menu { top / 2 } else { top };
                whole.draw_pixmap(
                    left.cast_signed(),
                    top.cast_signed(),
                    front.as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
                let dots = whole.data().as_chunks::<4>().0.iter();
                let dots = dots.flat_map(|&[red, green, blue, _]| [blue, green, red, 0]);
                let seen = Picture::new(width, height, dots.collect()).ok_or("no picture")?;
                let file = format!("{what}-{shade}-{language}.png");
                fs::write(folder.join(file), seen.png()?)?;
            }
        }
    }
    Ok(())
}
