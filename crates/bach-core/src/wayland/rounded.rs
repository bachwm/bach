use smithay::backend::renderer::gles::{
    GlesFrame, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName,
    UniformType,
};
use smithay::backend::renderer::pixman::{PixmanRenderer, PixmanTexture};
use smithay::backend::renderer::{Color32F, Frame, Renderer, Texture};
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

const AREA: &str = "area";
const RADIUS: &str = "radius";
const UNDER: &str = "under";
const AROUND: &str = "around";
const REACH: &str = "reach";
const COLOR: &str = "color";
const END: &str = "end";
const WAY: &str = "way";
const CAST: &str = "thrown";
const SHADE: &str = "shade";
const SOFT: &str = "soft";
const LIT: &str = "lit";
const SPREAD: &str = "spread";
const LOOK: &str = "look";
const STRIDE: &str = "stride";
const EDGE: &str = "edge";

const INSIDE: &str = "
uniform float under;

vec2 here() {
    vec2 at = gl_FragCoord.xy;
    if (under > 0.0)
        at.y = under - at.y;
    return at;
}

float beyond(vec4 area, float radius) {
    vec2 middle = area.zw * 0.5;
    vec2 past = abs(here() - area.xy - middle) - middle + radius;
    return length(max(past, 0.0)) + min(max(past.x, past.y), 0.0) - radius;
}

float inside(vec4 area, float radius) {
    return clamp(0.5 - beyond(area, radius), 0.0, 1.0);
}

float held(float part) {
    return step(0.002, part);
}
";

const RIM: &str = "
uniform vec4 around;
uniform float reach;
uniform vec4 color;
uniform vec4 end;
uniform vec3 way;

vec4 paint() {
    float along = clamp(dot(here(), way.xy) + way.z, 0.0, 1.0);
    return mix(color, end, along);
}

vec4 rim() {
    return paint() * inside(around, reach);
}
";

const PICTURE_HEAD: &str = "#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec4 area;
uniform float radius;
uniform vec2 look;
";

const PICTURE_MAIN: &str = "
void main() {
    vec4 shown = texture2D(tex, v_coords);
#if defined(NO_ALPHA)
    shown = vec4(shown.rgb, 1.0);
#endif
#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        shown = vec4(0.0, 0.2, 0.0, 0.2) + shown * 0.8;
#endif
    shown = vec4(shown.rgb * look.x, shown.a) * look.y;
    float part = inside(area, radius);
    gl_FragColor = (shown * part + rim() * (1.0 - part) * held(part)) * alpha;
}
";

const RING_HEAD: &str = "
precision highp float;
uniform float alpha;
uniform vec4 area;
uniform float radius;
";

const RING_MAIN: &str = "
void main() {
    gl_FragColor = rim() * (1.0 - held(inside(area, radius))) * alpha;
}
";

pub(super) const SMEAR: &str = "#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec2 edge;
uniform vec2 stride;
uniform float spread;

void main() {
    vec4 sum = vec4(0.0);
    float weights = 0.0;
    for (int at = -12; at <= 12; at++) {
        float far = float(at);
        float weight = exp(-far * far / (2.0 * spread * spread));
        vec2 from = clamp(v_coords + stride * far, edge, 1.0 - edge);
        sum += texture2D(tex, from) * weight;
        weights += weight;
    }
    gl_FragColor = vec4(sum.rgb / weights, 1.0) * alpha;
}
";

const HALO_HEAD: &str = "
precision highp float;
uniform float alpha;
uniform vec4 thrown;
uniform vec4 shade;
uniform float soft;
uniform vec4 lit;
uniform float spread;
";

pub(super) const HALO_MAIN: &str = "
vec4 fades(vec4 shape, float size, vec4 full) {
    float near = clamp(1.0 - beyond(shape, reach) / size, 0.0, 1.0);
    return full * near * near;
}

void main() {
    vec4 glow = fades(around, spread, lit);
    vec4 both = glow + fades(thrown, soft, shade) * (1.0 - glow.a);
    float open = 1.0 - inside(around, reach);
    float shows = held(open) * open / max(1.0 - (1.0 - open) * paint().a, 0.002);
    gl_FragColor = both * min(shows, 1.0) * alpha;
}
";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub(super) light: f32,
    pub(super) opacity: f32,
}

impl Look {
    pub(super) const PLAIN: Look = Look {
        light: 1.0,
        opacity: 1.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub(super) area: Rectangle<i32, Physical>,
    pub(super) radius: f64,
    pub(super) look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub(super) inner: Round,
    pub(super) thick: i32,
    pub(super) colors: [Color32F; 2],
    pub(super) way: (f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub(super) size: f64,
    pub(super) color: Color32F,
}

impl Fade {
    pub(super) const NONE: Fade = Fade {
        size: 0.0,
        color: Color32F::TRANSPARENT,
    };

    fn long(&self) -> f32 {
        if self.size > 0.0 {
            self.size as f32
        } else {
            1.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soft {
    pub(super) of: Ring,
    pub(super) by: (i32, i32),
    pub(super) shadow: Fade,
    pub(super) glow: Fade,
}

type Area = Rectangle<i32, Physical>;

fn grown(area: Area, by: f64) -> Area {
    let far = by.ceil() as i32;
    Rectangle::new(
        (area.loc.x - far, area.loc.y - far).into(),
        (area.size.w + 2 * far, area.size.h + 2 * far).into(),
    )
}

impl Soft {
    fn cast(&self) -> Area {
        let Rectangle { loc, size } = self.of.around();
        Rectangle::new((loc.x + self.by.0, loc.y + self.by.1).into(), size)
    }

    pub(super) fn around(&self) -> Area {
        grown(self.cast(), self.shadow.size).merge(grown(self.of.around(), self.glow.size))
    }

    pub(super) fn parts(&self) -> Vec<Area> {
        let Rectangle { loc, size } = self.of.around();
        let deep = self.of.reach().ceil() as i32;
        let across = Rectangle::new(
            (loc.x, loc.y + deep).into(),
            (size.w, (size.h - 2 * deep).max(0)).into(),
        );
        let down = Rectangle::new(
            (loc.x + deep, loc.y).into(),
            ((size.w - 2 * deep).max(0), size.h).into(),
        );
        let covered = [across, down];
        let covered = covered.into_iter().filter(|area| !area.is_empty());
        self.around().subtract_rects(covered)
    }
}

const SEEN: f64 = 0.5 - 0.002;

impl Round {
    pub(super) fn square(area: Area) -> Round {
        Round {
            area,
            radius: 0.0,
            look: Look::PLAIN,
        }
    }

    fn row(&self, y: i32) -> Option<(i32, i32)> {
        let Rectangle { loc, size } = self.area.to_f64();
        let (reach, middle) = (self.radius + SEEN, f64::from(y) + 0.5);
        let above = loc.y + self.radius - middle;
        let below = middle - (loc.y + size.h - self.radius);
        let past = above.max(below).max(0.0);
        if past > reach {
            return None;
        }
        let more = (reach * reach - past * past).sqrt() - self.radius;
        let from = (loc.x - more - 0.5).ceil();
        let to = (loc.x + size.w + more - 0.5).floor();
        Some((from as i32, to as i32))
    }

    pub(super) fn meets(&self, other: &Round, within: Area) -> bool {
        let Rectangle { loc, size } = within;
        (loc.y..loc.y + size.h).any(|y| {
            let rows = self.row(y).zip(other.row(y));
            rows.is_some_and(|(one, other)| {
                let from = loc.x.max(one.0).max(other.0);
                from <= (loc.x + size.w - 1).min(one.1).min(other.1)
            })
        })
    }

    pub(super) fn over(self, picture: Area) -> Round {
        if self.radius > 0.0 {
            return self;
        }
        Round {
            area: picture,
            ..self
        }
    }

    pub(super) fn corners(&self) -> [Area; 4] {
        let Rectangle { loc, size } = self.area;
        let deep = self.radius.ceil() as i32;
        let (left, top) = (deep.min(size.w), deep.min(size.h));
        let (right, bottom) = (deep.min(size.w - left), deep.min(size.h - top));
        let (far, low) = (loc.x + size.w - right, loc.y + size.h - bottom);
        [
            Rectangle::new(loc, (left, top).into()),
            Rectangle::new((far, loc.y).into(), (right, top).into()),
            Rectangle::new((loc.x, low).into(), (left, bottom).into()),
            Rectangle::new((far, low).into(), (right, bottom).into()),
        ]
    }
}

impl Ring {
    fn reach(&self) -> f64 {
        if self.inner.radius > 0.0 {
            self.inner.radius + f64::from(self.thick)
        } else {
            0.0
        }
    }

    pub(super) fn needs_the_card(&self) -> bool {
        let [from, to] = self.colors;
        self.inner.radius > 0.0 || from != to
    }

    fn fading(&self) -> [f32; 3] {
        let Rectangle { loc, size } = self.around().to_f64();
        let (across, down) = self.way;
        let long = (size.w * across).abs() + (size.h * down).abs();
        let (across, down) = (across / long.max(1.0), down / long.max(1.0));
        let middle = (loc.x + size.w / 2.0) * across + (loc.y + size.h / 2.0) * down;
        [across, down, 0.5 - middle].map(|part| part as f32)
    }

    pub(super) fn around(&self) -> Area {
        let Rectangle { loc, size } = self.inner.area;
        let thick = self.thick;
        Rectangle::new(
            (loc.x - thick, loc.y - thick).into(),
            (size.w + 2 * thick, size.h + 2 * thick).into(),
        )
    }

    fn told(&self, under: f32) -> [Uniform<'static>; 9] {
        let radius = self.inner.radius as f32;
        let [from, to] = self.colors;
        let look = self.inner.look;
        [
            Uniform::new(AREA, corners(self.inner.area)),
            Uniform::new(RADIUS, radius),
            Uniform::new(UNDER, under),
            Uniform::new(AROUND, corners(self.around())),
            Uniform::new(REACH, self.reach() as f32),
            Uniform::new(COLOR, from.components()),
            Uniform::new(END, to.components()),
            Uniform::new(WAY, self.fading()),
            Uniform::new(LOOK, [look.light, look.opacity]),
        ]
    }

    pub(super) fn outer(&self) -> Round {
        Round {
            area: self.around(),
            radius: self.reach(),
            look: self.inner.look,
        }
    }

    pub(super) fn sides(&self) -> [Area; 4] {
        self.banded(self.thick)
    }

    pub(super) fn bands(&self) -> [Area; 4] {
        self.banded(self.thick + self.inner.radius.ceil() as i32)
    }

    fn banded(&self, deep: i32) -> [Area; 4] {
        let Rectangle { loc, size } = self.around();
        let top = deep.min(size.h);
        let bottom = deep.min(size.h - top);
        let left = deep.min(size.w);
        let right = deep.min(size.w - left);
        let between = size.h - top - bottom;
        [
            Rectangle::new(loc, (size.w, top).into()),
            Rectangle::new(
                (loc.x, loc.y + size.h - bottom).into(),
                (size.w, bottom).into(),
            ),
            Rectangle::new((loc.x, loc.y + top).into(), (left, between).into()),
            Rectangle::new(
                (loc.x + size.w - right, loc.y + top).into(),
                (right, between).into(),
            ),
        ]
    }
}

pub trait Rounds: Renderer {
    fn cuts(&self) -> bool;

    fn smears(&self) -> bool;

    fn rounded(
        frame: &mut Self::Frame<'_, '_>,
        texture: &Self::TextureId,
        src: Rectangle<f64, Buffer>,
        onto: (Area, &[Area]),
        turn: Transform,
        round: &Round,
        ring: Option<&Ring>,
    ) -> bool;

    fn ringed(frame: &mut Self::Frame<'_, '_>, ring: &Ring, parts: &[Area]) -> bool;

    fn softened(frame: &mut Self::Frame<'_, '_>, soft: &Soft, parts: &[Area]) -> bool;
}

impl Rounds for PixmanRenderer {
    fn cuts(&self) -> bool {
        false
    }

    fn smears(&self) -> bool {
        false
    }

    fn rounded(
        _frame: &mut Self::Frame<'_, '_>,
        _texture: &PixmanTexture,
        _src: Rectangle<f64, Buffer>,
        _onto: (Area, &[Area]),
        _turn: Transform,
        _round: &Round,
        _ring: Option<&Ring>,
    ) -> bool {
        false
    }

    fn ringed(_frame: &mut Self::Frame<'_, '_>, _ring: &Ring, _parts: &[Area]) -> bool {
        false
    }

    fn softened(_frame: &mut Self::Frame<'_, '_>, _soft: &Soft, _parts: &[Area]) -> bool {
        false
    }
}

struct Programs {
    picture: GlesTexProgram,
    ring: GlesPixelProgram,
    halo: Option<GlesPixelProgram>,
    smear: Option<GlesTexProgram>,
}

pub fn ready(renderer: &mut GlesRenderer) -> Result<(), String> {
    ready_with(renderer, HALO_MAIN, SMEAR)
}

pub(super) fn ready_with(
    renderer: &mut GlesRenderer,
    halo: &str,
    smear: &str,
) -> Result<(), String> {
    let (programs, missing) = programs(renderer, halo, smear)?;
    renderer
        .egl_context()
        .user_data()
        .insert_if_missing(|| programs);
    missing.map_or(Ok(()), Err)
}

fn programs(
    renderer: &mut GlesRenderer,
    halo: &str,
    smear: &str,
) -> Result<(Programs, Option<String>), String> {
    let failed = |e| format!("windows are drawn with square corners: {e}");
    let told = [
        UniformName::new(AREA, UniformType::_4f),
        UniformName::new(RADIUS, UniformType::_1f),
        UniformName::new(UNDER, UniformType::_1f),
        UniformName::new(AROUND, UniformType::_4f),
        UniformName::new(REACH, UniformType::_1f),
        UniformName::new(COLOR, UniformType::_4f),
        UniformName::new(END, UniformType::_4f),
        UniformName::new(WAY, UniformType::_3f),
        UniformName::new(LOOK, UniformType::_2f),
    ];
    let picture = renderer
        .compile_custom_texture_shader([PICTURE_HEAD, INSIDE, RIM, PICTURE_MAIN].concat(), &told)
        .map_err(failed)?;
    let ring = renderer
        .compile_custom_pixel_shader([RING_HEAD, INSIDE, RIM, RING_MAIN].concat(), &told)
        .map_err(failed)?;
    let more = [
        UniformName::new(CAST, UniformType::_4f),
        UniformName::new(SHADE, UniformType::_4f),
        UniformName::new(SOFT, UniformType::_1f),
        UniformName::new(LIT, UniformType::_4f),
        UniformName::new(SPREAD, UniformType::_1f),
    ];
    let told: Vec<UniformName<'static>> = told.into_iter().chain(more).collect();
    let halo = renderer
        .compile_custom_pixel_shader([HALO_HEAD, INSIDE, RIM, halo].concat(), &told)
        .map_err(|e| format!("windows get no shadow and no glow: {e}"));
    let told = [
        UniformName::new(EDGE, UniformType::_2f),
        UniformName::new(STRIDE, UniformType::_2f),
        UniformName::new(SPREAD, UniformType::_1f),
    ];
    let smear = renderer
        .compile_custom_texture_shader(smear, &told)
        .map_err(|e| format!("windows blur nothing: {e}"));
    let missing: Vec<String> = [halo.as_ref().err(), smear.as_ref().err()]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let missing = (!missing.is_empty()).then(|| missing.join("; "));
    let programs = Programs {
        picture,
        ring,
        halo: halo.ok(),
        smear: smear.ok(),
    };
    Ok((programs, missing))
}

fn corners(area: Area) -> [f32; 4] {
    [area.loc.x, area.loc.y, area.size.w, area.size.h].map(|length| length as f32)
}

fn under(frame: &GlesFrame<'_, '_>) -> Option<f32> {
    let [across, turned, _, _, down, ..] = *frame.projection();
    if across <= 0.0 || turned != 0.0 {
        return None;
    }
    let high = frame.output_size().h as f32;
    Some(if down < 0.0 { high } else { 0.0 })
}

impl Rounds for GlesRenderer {
    fn cuts(&self) -> bool {
        self.egl_context().user_data().get::<Programs>().is_some()
    }

    fn smears(&self) -> bool {
        let programs = self.egl_context().user_data().get::<Programs>();
        programs.is_some_and(|programs| programs.smear.is_some())
    }

    fn rounded(
        frame: &mut Self::Frame<'_, '_>,
        texture: &GlesTexture,
        src: Rectangle<f64, Buffer>,
        (dst, parts): (Area, &[Area]),
        turn: Transform,
        round: &Round,
        ring: Option<&Ring>,
    ) -> bool {
        let Some(under) = under(frame) else {
            return false;
        };
        let Some(program) = frame
            .egl_context()
            .user_data()
            .get::<Programs>()
            .map(|programs| programs.picture.clone())
        else {
            return false;
        };
        let bare = Ring {
            inner: *round,
            thick: 0,
            colors: [Color32F::TRANSPARENT; 2],
            way: (1.0, 0.0),
        };
        let told = Ring {
            inner: *round,
            ..*ring.unwrap_or(&bare)
        };
        let told = told.told(under);
        frame
            .render_texture_from_to(
                texture,
                src,
                dst,
                parts,
                &[],
                turn,
                1.0,
                Some(&program),
                &told,
            )
            .is_ok()
    }

    fn ringed(frame: &mut Self::Frame<'_, '_>, ring: &Ring, parts: &[Area]) -> bool {
        let Some(under) = under(frame) else {
            return false;
        };
        let Some(program) = frame
            .egl_context()
            .user_data()
            .get::<Programs>()
            .map(|programs| programs.ring.clone())
        else {
            return false;
        };
        if parts.is_empty() {
            return true;
        }
        let around = ring.around();
        let size = Size::<i32, Buffer>::from((around.size.w, around.size.h));
        let told = ring.told(under);
        frame
            .render_pixel_shader_to(
                &program,
                Rectangle::from_size(size).to_f64(),
                around,
                size,
                Some(parts),
                1.0,
                &told,
            )
            .is_ok()
    }

    fn softened(frame: &mut Self::Frame<'_, '_>, soft: &Soft, parts: &[Area]) -> bool {
        let Some(under) = under(frame) else {
            return false;
        };
        let Some(program) = frame
            .egl_context()
            .user_data()
            .get::<Programs>()
            .and_then(|programs| programs.halo.clone())
        else {
            return false;
        };
        if parts.is_empty() {
            return true;
        }
        let around = soft.around();
        let size = Size::<i32, Buffer>::from((around.size.w, around.size.h));
        let mut told = soft.of.told(under).to_vec();
        told.extend([
            Uniform::new(CAST, corners(soft.cast())),
            Uniform::new(SHADE, soft.shadow.color.components()),
            Uniform::new(SOFT, soft.shadow.long()),
            Uniform::new(LIT, soft.glow.color.components()),
            Uniform::new(SPREAD, soft.glow.long()),
        ]);
        frame
            .render_pixel_shader_to(
                &program,
                Rectangle::from_size(size).to_f64(),
                around,
                size,
                Some(parts),
                1.0,
                &told,
            )
            .is_ok()
    }
}

pub(super) fn smeared(
    frame: &mut GlesFrame<'_, '_>,
    texture: &GlesTexture,
    margin: i32,
    way: (f64, f64),
    spread: f64,
) -> Result<(), String> {
    let program = frame
        .egl_context()
        .user_data()
        .get::<Programs>()
        .and_then(|programs| programs.smear.clone())
        .ok_or("the graphics card has no program to blur with")?;
    let size = texture.size();
    let texels = |across: f64, down: f64| {
        [
            (across / f64::from(size.w)) as f32,
            (down / f64::from(size.h)) as f32,
        ]
    };
    let (wide, high) = (size.w + 2 * margin, size.h + 2 * margin);
    let whole = Rectangle::from_size((wide, high).into());
    let src = Rectangle::<i32, Buffer>::new((-margin, -margin).into(), (wide, high).into());
    let told = [
        Uniform::new(EDGE, texels(0.5, 0.5)),
        Uniform::new(STRIDE, texels(way.0, way.1)),
        Uniform::new(SPREAD, spread.max(0.05) as f32),
    ];
    let turn = Transform::Normal;
    frame
        .render_texture_from_to(
            texture,
            src.to_f64(),
            whole,
            &[whole],
            &[],
            turn,
            1.0,
            Some(&program),
            &told,
        )
        .map_err(|e| format!("cannot blur a picture: {e}"))
}
