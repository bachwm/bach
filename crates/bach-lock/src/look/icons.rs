use tiny_skia::{LineCap, LineJoin, Path, PathBuilder, Stroke, Transform};

const BOX: f32 = 24.0;
const THICK: f32 = 1.8;
const STEP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Moon,
    Around,
    Power,
    Chosen,
}

impl Icon {
    pub fn drawn(self, side: f32) -> Option<Path> {
        let mut path = PathBuilder::new();
        match self {
            Self::Moon => {
                arc(&mut path, (11.824, 12.176), 8.5, 15.9, 254.1, false);
                arc(&mut path, (17.676, 6.324), 8.5, 195.9, 74.1, true);
                path.close();
            }
            Self::Around => {
                arc(&mut path, (12.0, 12.0), 8.0, 0.0, 313.5, false);
                path.move_to(20.0, 3.0);
                path.line_to(20.0, 7.5);
                path.line_to(15.5, 7.5);
            }
            Self::Power => {
                path.move_to(12.0, 3.0);
                path.line_to(12.0, 12.0);
                arc(&mut path, (12.0, 12.81), 8.0, 226.6, -46.6, false);
            }
            Self::Chosen => {
                path.move_to(5.0, 12.5);
                path.line_to(10.0, 17.5);
                path.line_to(19.0, 7.0);
            }
        }
        let pen = Stroke {
            width: THICK,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let share = side / BOX;
        let outline = path.finish()?.stroke(&pen, share.max(1.0))?;
        outline.transform(Transform::from_scale(share, share))
    }
}

fn arc(path: &mut PathBuilder, middle: (f32, f32), radius: f32, from: f32, to: f32, goes_on: bool) {
    let steps = ((to - from).abs() / STEP).ceil().max(1.0) as u16;
    for step in 0..=steps {
        let turned = from + (to - from) * f32::from(step) / f32::from(steps);
        let (down, across) = turned.to_radians().sin_cos();
        let (x, y) = (middle.0 + across * radius, middle.1 + down * radius);
        if step == 0 && !goes_on {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
}
