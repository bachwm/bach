use std::collections::VecDeque;

use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_output::Transform;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use smithay::utils::{Buffer, Rectangle, Size};
use smithay::wayland::compositor::Cacheable;
use smithay::wayland::viewporter::ViewportCachedState;

const PARTS: usize = 16;
const STEPS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Area {
    const ALL: Area = Area {
        left: 0,
        top: 0,
        right: i32::MAX,
        bottom: i32::MAX,
    };

    pub(super) fn new((x, y): (i32, i32), (width, height): (i32, i32)) -> Area {
        Area {
            left: x,
            top: y,
            right: x.saturating_add(width),
            bottom: y.saturating_add(height),
        }
    }

    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn holds(self, other: Area) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    fn around(self, other: Area) -> Area {
        Area {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn nearer(self, other: Area) -> Area {
        let away = |area: Area| i64::from(area.left) + i64::from(area.top);
        if away(other) < away(self) {
            other
        } else {
            self
        }
    }

    fn within(self, other: Area) -> Area {
        Area {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn scaled(self, by: i32) -> Area {
        Area {
            left: self.left.saturating_mul(by),
            top: self.top.saturating_mul(by),
            right: self.right.saturating_mul(by),
            bottom: self.bottom.saturating_mul(by),
        }
    }

    fn stretched(self, (wide, high): (i32, i32), (across, down): (i32, i32)) -> Option<Area> {
        let seen = self.within(Area::new((0, 0), (wide, high)));
        (!seen.is_empty()).then(|| Area {
            left: starts(seen.left, wide, across),
            top: starts(seen.top, high, down),
            right: ends(seen.right, wide, across),
            bottom: ends(seen.bottom, high, down),
        })
    }

    fn pixels(self) -> u64 {
        let side = |from: i32, to: i32| u64::try_from(i64::from(to) - i64::from(from));
        let across = side(self.left, self.right).unwrap_or(0);
        across.saturating_mul(side(self.top, self.bottom).unwrap_or(0))
    }

    fn rectangle(self) -> Rectangle<i32, Buffer> {
        let across = self.right.saturating_sub(self.left);
        let down = self.bottom.saturating_sub(self.top);
        Rectangle::new((self.left, self.top).into(), (across, down).into())
    }
}

fn starts(at: i32, units: i32, pixels: i32) -> i32 {
    let before = i64::from(at) - 1;
    let pixel = (before * i64::from(pixels)).div_euclid(i64::from(units.max(1)));
    i32::try_from(pixel.max(0)).unwrap_or(i32::MAX)
}

fn ends(at: i32, units: i32, pixels: i32) -> i32 {
    let after = i64::from(at) + 1;
    let units = i64::from(units.max(1));
    let pixel = (after * i64::from(pixels) + units - 1).div_euclid(units);
    i32::try_from(pixel).unwrap_or(i32::MAX)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Areas {
    parts: Vec<Area>,
    nearest: Option<Area>,
}

impl Areas {
    fn adds(&mut self, area: Area) {
        let area = area.within(Area::ALL);
        if area.is_empty() {
            return;
        }
        self.nearest = self.nearest.map(|nearest| nearest.nearer(area));
        if self.parts.iter().any(|one| one.holds(area)) {
            return;
        }
        self.parts.retain(|one| !area.holds(*one));
        self.parts.push(area);
        if self.parts.len() > PARTS {
            self.nearest = self.one_near();
            let whole = self.parts.iter().copied().reduce(Area::around);
            self.parts = whole.into_iter().collect();
        }
    }

    fn adds_all(&mut self, more: &Areas) {
        let joined = self.nearest.is_some() || more.nearest.is_some();
        let near = self.one_near().into_iter().chain(more.one_near());
        let nearest = near.reduce(Area::nearer).filter(|_| joined);
        for area in &more.parts {
            self.adds(*area);
        }
        self.nearest = nearest.or(self.nearest);
    }

    fn one_near(&self) -> Option<Area> {
        let parts = self.parts.iter().copied();
        self.nearest.or_else(|| parts.reduce(Area::nearer))
    }

    fn scaled(mut self, by: i32) -> Areas {
        for area in self.parts.iter_mut().chain(&mut self.nearest) {
            *area = area.scaled(by);
        }
        self
    }

    fn stretched(&self, units: (i32, i32), pixels: (i32, i32)) -> Areas {
        let mut parts = Areas::default();
        for area in &self.parts {
            parts.adds(area.stretched(units, pixels).unwrap_or(Area::ALL));
        }
        let nowhere = Area::new((0, 0), (0, 0));
        let near = |near: Area| near.stretched(units, pixels).unwrap_or(nowhere);
        parts.nearest = self.nearest.map(near);
        parts
    }

    fn inside(&self, size: (i32, i32)) -> Option<Areas> {
        let whole = Area::new((0, 0), size);
        if self
            .nearest
            .is_some_and(|nearest| nearest.within(whole).is_empty())
        {
            return None;
        }
        let mut inside = Areas::default();
        for area in &self.parts {
            inside.adds(area.within(whole));
        }
        (!inside.is_empty()).then_some(inside)
    }

    fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Form {
    pub(super) size: (i32, i32),
    pub(super) format: Option<Format>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Gift {
    form: Option<Form>,
    parts: Option<Areas>,
}

impl Gift {
    fn after(mut self, before: &Areas) -> Gift {
        if let Some(parts) = &mut self.parts {
            parts.adds_all(before);
        }
        self
    }

    fn follows(self, earlier: &Gift) -> Gift {
        let same = self.form == earlier.form;
        match &earlier.parts {
            Some(before) if same => self.after(before),
            _ => Gift {
                parts: None,
                ..self
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Changed {
    gift: Option<Gift>,
    of_the_picture: Areas,
    of_the_surface: Areas,
}

impl Changed {
    pub(super) fn in_the_picture(&mut self, area: Area) {
        self.of_the_picture.adds(area);
    }

    pub(super) fn on_the_surface(&mut self, area: Area) {
        self.of_the_surface.adds(area);
    }

    pub(super) fn is_committed(
        &mut self,
        scale: i32,
        turn: Transform,
        view: &ViewportCachedState,
        given: Option<Option<Form>>,
    ) {
        let surface = std::mem::take(&mut self.of_the_surface);
        let upright = turn == Transform::Normal && view.src.is_none();
        let picture = given.flatten().map(|form| form.size);
        match (view.dst, picture) {
            _ if surface.is_empty() => {}
            (None, _) if upright => self.of_the_picture.adds_all(&surface.scaled(scale)),
            (Some(shown), Some(picture)) if upright => {
                let shown = (shown.w, shown.h);
                self.of_the_picture
                    .adds_all(&surface.stretched(shown, picture));
            }
            _ => self.of_the_picture.adds(Area::ALL),
        }
        if let Some(form) = given {
            let named = std::mem::take(&mut self.of_the_picture);
            let parts = form.and_then(|form| named.inside(form.size));
            self.gift = Some(Gift { form, parts });
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.of_the_picture.is_empty()
    }

    pub(super) fn then(&mut self, newer: &Changed) {
        if let Some(gift) = newer.gift.clone() {
            let gift = gift.after(&std::mem::take(&mut self.of_the_picture));
            self.gift = Some(match &self.gift {
                Some(earlier) => gift.follows(earlier),
                None => gift,
            });
        }
        self.of_the_picture.adds_all(&newer.of_the_picture);
        self.of_the_surface.adds_all(&newer.of_the_surface);
    }
}

impl Cacheable for Changed {
    fn commit(&mut self, _display: &DisplayHandle) -> Changed {
        std::mem::take(self)
    }

    fn merge_into(self, into: &mut Changed, _display: &DisplayHandle) {
        into.then(&self);
    }
}

#[derive(Clone, Debug)]
struct Step {
    given: u64,
    form: Option<Form>,
    parts: Option<Areas>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Changes {
    steps: VecDeque<Step>,
    waiting: Areas,
}

impl Changes {
    pub(super) fn without_a_picture(&mut self, changed: Changed) {
        self.waiting.adds_all(&changed.of_the_picture);
    }

    pub(super) fn gives(&mut self, given: u64, changed: Changed) {
        let before = std::mem::replace(&mut self.waiting, changed.of_the_picture);
        let form = changed.gift.as_ref().and_then(|gift| gift.form);
        let last = self.steps.back().map(|last| last.form);
        let parts = changed
            .gift
            .filter(|gift| last == Some(gift.form))
            .and_then(|gift| gift.after(&before).parts);
        if self.steps.len() >= STEPS {
            self.steps.pop_front();
        }
        self.steps.push_back(Step { given, form, parts });
    }

    pub(super) fn size(&self) -> Option<Size<i32, Buffer>> {
        Some(Size::from(self.steps.back()?.form?.size))
    }

    pub(super) fn since(&self, given: u64) -> Option<Vec<Rectangle<i32, Buffer>>> {
        let at = self.steps.iter().position(|step| step.given == given)?;
        let whole = Area::new((0, 0), self.steps.back()?.form?.size);
        let mut parts = Areas::default();
        for step in self.steps.iter().skip(at + 1) {
            for area in &step.parts.as_ref()?.parts {
                parts.adds(area.within(whole));
            }
        }
        let pixels: u64 = parts.parts.iter().map(|area| area.pixels()).sum();
        if parts.is_empty() || pixels >= whole.pixels() {
            return None;
        }
        Some(parts.parts.iter().map(|area| area.rectangle()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: Form = Form {
        size: (40, 20),
        format: Some(Format::Argb8888),
    };
    const WIDER: Form = Form {
        size: (41, 20),
        ..FORM
    };
    const PLAIN: Form = Form {
        format: Some(Format::Xrgb8888),
        ..FORM
    };

    fn commits(mut changed: Changed, given: Option<Option<Form>>) -> Changed {
        let view = ViewportCachedState::default();
        changed.is_committed(1, Transform::Normal, &view, given);
        changed
    }

    fn named(areas: &[[i32; 4]]) -> Changed {
        let mut changed = Changed::default();
        for [x, y, width, height] in areas {
            changed.in_the_picture(Area::new((*x, *y), (*width, *height)));
        }
        changed
    }

    fn gives(areas: &[[i32; 4]], form: Form) -> Changed {
        commits(named(areas), Some(Some(form)))
    }

    fn since(changes: &Changes, given: u64) -> Option<Vec<[i32; 4]>> {
        let parts = changes.since(given)?;
        let told =
            |part: &Rectangle<i32, Buffer>| [part.loc.x, part.loc.y, part.size.w, part.size.h];
        Some(parts.iter().map(told).collect())
    }

    fn seen_at(given: u64) -> Changes {
        let mut changes = Changes::default();
        changes.gives(given, gives(&[[0, 0, 1, 1]], FORM));
        changes
    }

    #[test]
    fn a_picture_differs_from_an_earlier_one_by_all_that_was_named_since() {
        let mut changes = seen_at(3);
        assert_eq!(since(&changes, 3), None);
        changes.gives(7, gives(&[[1, 2, 3, 4]], FORM));
        changes.gives(9, gives(&[[10, 10, 2, 2], [11, 11, 1, 1]], FORM));
        assert_eq!(since(&changes, 3), Some(vec![[1, 2, 3, 4], [10, 10, 2, 2]]));
        assert_eq!(since(&changes, 7), Some(vec![[10, 10, 2, 2]]));
        assert_eq!(since(&changes, 9), None);
        assert_eq!(since(&changes, 8), None);
    }

    #[test]
    fn a_picture_of_another_form_or_with_nothing_named_in_it_differs_in_all_of_it() {
        for other in [WIDER, PLAIN] {
            let mut changes = seen_at(1);
            changes.gives(2, gives(&[[0, 0, 1, 1]], other));
            changes.gives(3, gives(&[[0, 0, 1, 1]], FORM));
            changes.gives(4, gives(&[[2, 2, 1, 1]], FORM));
            assert_eq!(since(&changes, 1), None);
            assert_eq!(since(&changes, 2), None);
            assert_eq!(since(&changes, 3), Some(vec![[2, 2, 1, 1]]));
        }
        let outside: [&[[i32; 4]]; 3] = [&[], &[[40, 0, 5, 5]], &[[-5, 0, 5, 5], [0, 20, 9, 9]]];
        for areas in outside {
            let mut changes = seen_at(4);
            changes.gives(5, gives(areas, FORM));
            changes.gives(6, gives(&[[3, 3, 1, 1]], FORM));
            assert_eq!(since(&changes, 4), None, "{areas:?}");
            assert_eq!(since(&changes, 5), Some(vec![[3, 3, 1, 1]]));
        }
    }

    #[test]
    fn what_was_named_without_a_picture_belongs_to_the_next_one() {
        let mut changes = seen_at(1);
        changes.without_a_picture(named(&[[5, 5, 1, 1]]));
        changes.gives(2, gives(&[[0, 0, 1, 1]], FORM));
        changes.gives(3, gives(&[[9, 9, 1, 1]], FORM));
        assert_eq!(
            since(&changes, 1),
            Some(vec![[0, 0, 1, 1], [5, 5, 1, 1], [9, 9, 1, 1]])
        );
        assert_eq!(since(&changes, 2), Some(vec![[9, 9, 1, 1]]));
        changes.without_a_picture(named(&[[5, 5, 1, 1]]));
        changes.gives(4, gives(&[], FORM));
        assert_eq!(since(&changes, 3), None);
    }

    #[test]
    fn commits_that_are_applied_together_bring_what_each_of_them_named() {
        let display = smithay::reexports::wayland_server::Display::<()>::new().unwrap();
        let handle = display.handle();
        let mut pending = named(&[[1, 1, 1, 1]]);
        let mut current = Changed::default();
        for area in [[1, 1, 1, 1], [3, 3, 1, 1]] {
            pending.then(&named(&[area]));
            let sent = pending.commit(&handle);
            assert_eq!(pending, Changed::default());
            sent.merge_into(&mut current, &handle);
        }
        assert_eq!(current, named(&[[1, 1, 1, 1], [3, 3, 1, 1]]));
    }

    #[test]
    fn however_much_is_named_little_of_it_is_kept() {
        let far = i32::MAX;
        let mut changed = Changed::default();
        for at in 0..1000 {
            changed.in_the_picture(Area::new((at * 2, 0), (1, 1)));
            changed.on_the_surface(Area::new((0, at * 2), (1, 1)));
        }
        let mut newer = changed.clone();
        newer.then(&changed);
        assert!(
            newer.of_the_picture.parts.len() <= PARTS && newer.of_the_surface.parts.len() <= PARTS
        );
        newer.is_committed(
            far,
            Transform::Normal,
            &ViewportCachedState::default(),
            None,
        );
        assert!(newer.of_the_surface.is_empty() && newer.of_the_picture.parts.len() <= PARTS);
        let mut changes = Changes::default();
        for given in 0..1000 {
            changes.without_a_picture(changed.clone());
            changes.gives(given, commits(changed.clone(), Some(Some(FORM))));
        }
        assert_eq!(changes.steps.len(), STEPS);
        assert!(changes.waiting.is_empty());
        let edge = Area::new((far, -5), (far, far));
        assert_eq!(edge.scaled(2).right, far);
        assert_eq!(edge.pixels(), 0);
    }

    #[test]
    fn a_part_of_a_turned_or_cropped_surface_is_the_whole_picture() {
        let part = Rectangle::new((0.0, 0.0).into(), (4.0, 4.0).into());
        let cropped = ViewportCachedState {
            src: Some(part),
            dst: None,
        };
        let both = ViewportCachedState {
            src: Some(part),
            ..shown_as(80, 40)
        };
        for (turn, view) in [
            (Transform::_90, ViewportCachedState::default()),
            (Transform::_90, shown_as(80, 40)),
            (Transform::Normal, cropped),
            (Transform::Normal, both),
        ] {
            let mut changed = Changed::default();
            changed.on_the_surface(Area::new((1, 1), (1, 1)));
            changed.is_committed(1, turn, &view, Some(Some(FORM)));
            let mut changes = seen_at(1);
            changes.gives(2, changed);
            assert_eq!(since(&changes, 1), None);
        }
    }

    fn shown_as(wide: i32, high: i32) -> ViewportCachedState {
        ViewportCachedState {
            src: None,
            dst: Some(Size::from((wide, high))),
        }
    }

    fn stretched(shown: (i32, i32), areas: &[[i32; 4]]) -> Option<Vec<[i32; 4]>> {
        let mut changed = Changed::default();
        for [x, y, width, height] in areas {
            changed.on_the_surface(Area::new((*x, *y), (*width, *height)));
        }
        let view = shown_as(shown.0, shown.1);
        changed.is_committed(1, Transform::Normal, &view, Some(Some(FORM)));
        let mut changes = seen_at(1);
        changes.gives(2, changed);
        since(&changes, 1)
    }

    #[test]
    fn a_part_of_a_stretched_surface_counts_with_one_unit_around_it() {
        assert_eq!(
            stretched((80, 40), &[[10, 10, 4, 6]]),
            Some(vec![[4, 4, 4, 5]])
        );
        assert_eq!(
            stretched((20, 10), &[[5, 4, 2, 1]]),
            Some(vec![[8, 6, 8, 6]])
        );
        assert_eq!(
            stretched((40, 20), &[[0, 0, 1, 1], [39, 19, 90, 90]]),
            Some(vec![[0, 0, 2, 2], [38, 18, 2, 2]])
        );
        assert_eq!(stretched((80, 40), &[[-5, 0, 5, 5]]), None);
        assert_eq!(
            stretched((80, 40), &[[-5, 0, 5, 5], [9, 9, 1, 1]]),
            Some(vec![[4, 4, 2, 2]])
        );
        for outside in [[80, 0, 5, 5], [0, 40, 80, 1]] {
            assert_eq!(stretched((80, 40), &[outside]), None);
            assert_eq!(stretched((80, 40), &[outside, [9, 9, 1, 1]]), None);
        }
        assert_eq!(stretched((80, 40), &[]), None);
        assert_eq!(stretched((80, 40), &[[0, 0, 80, 40]]), None);
        let many: Vec<[i32; 4]> = (0..20).map(|at| [at * 2, 30, 1, 1]).collect();
        assert_eq!(
            stretched((80, 40), &many),
            Some(vec![
                [0, 14, 17, 2],
                [16, 14, 2, 2],
                [17, 14, 2, 2],
                [18, 14, 2, 2]
            ])
        );
        let mut outside: Vec<[i32; 4]> = (0..16).map(|at| [80 + at * 2, 0, 1, 1]).collect();
        outside.push([79, 39, 1, 1]);
        assert_eq!(stretched((80, 40), &outside), None);
        let far = i32::MAX;
        assert_eq!(
            stretched((far, far), &[[0, 0, 1, 1]]),
            Some(vec![[0, 0, 1, 1]])
        );
    }

    #[test]
    fn a_part_of_a_stretched_surface_without_a_picture_is_all_of_the_next_one() {
        let mut changed = Changed::default();
        changed.on_the_surface(Area::new((1, 1), (1, 1)));
        changed.is_committed(1, Transform::Normal, &shown_as(80, 40), None);
        let mut changes = seen_at(1);
        changes.without_a_picture(changed);
        changes.gives(2, gives(&[[0, 0, 1, 1]], FORM));
        assert_eq!(since(&changes, 1), None);
    }

    #[test]
    fn an_app_on_a_scaled_screen_that_rounds_its_parts_outward_leaves_no_pixel_out() {
        let mut dice = Dice(0x5eed_c4a6_0000_0003);
        let mut told = 0;
        for _ in 0..20_000 {
            let scale = 120 + dice.roll(241);
            let size = (1 + dice.roll(4000), 1 + dice.roll(2200));
            let units = |pixels: i32| (pixels * 120).div_euclid(scale);
            let up = |pixels: i32| (pixels * 120 + scale - 1).div_euclid(scale);
            let shown = match dice.roll(3) {
                0 => (up(size.0), up(size.1)),
                1 => (units(size.0).max(1), units(size.1).max(1)),
                _ => (
                    up(size.0 - scale / 240).max(1),
                    up(size.1 - scale / 240).max(1),
                ),
            };
            let (left, top) = (dice.roll(size.0), dice.roll(size.1));
            let right = left + 1 + dice.roll(size.0 - left);
            let bottom = top + 1 + dice.roll(size.1 - top);
            let named = Area {
                left: units(left),
                top: units(top),
                right: up(right),
                bottom: up(bottom),
            };
            let whole = Area::new((0, 0), size);
            let counts = named.stretched(shown, size).unwrap_or(whole);
            let changed = Area {
                left,
                top,
                right,
                bottom,
            };
            let all = counts.within(whole);
            assert!(
                all.holds(changed),
                "{changed:?} of {size:?}, shown as {shown:?} at {scale}, counts as {all:?}"
            );
            let wider = 4 * scale / 120 + 5;
            let near = all.left >= left - wider
                && all.right <= right + wider
                && all.top >= top - wider
                && all.bottom <= bottom + wider;
            assert!(
                near || all == whole,
                "{changed:?} of {size:?} counts as {all:?}"
            );
            told += u32::from(near);
        }
        assert!(told > 19_000, "{told} near");
    }

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: i32) -> i32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            i32::try_from(self.0 % u64::from(sides.unsigned_abs())).unwrap()
        }
    }

    #[test]
    fn no_pixel_that_was_named_is_ever_left_out() {
        let mut dice = Dice(0x5eed_c4a6_0000_0001);
        let mut told = 0;
        for _ in 0..400 {
            let mut changes = seen_at(0);
            let mut marks = vec![0u64; 800];
            let last = u64::try_from(1 + dice.roll(STEPS as i32 - 1)).unwrap();
            for given in 1..=last {
                let mut changed = Changed::default();
                for _ in 0..=dice.roll(12) {
                    let at = (dice.roll(50) - 5, dice.roll(30) - 5);
                    let long = (1 + dice.roll(8), 1 + dice.roll(5));
                    changed.in_the_picture(Area::new(at, long));
                    for y in at.1.max(0)..(at.1 + long.1).min(20) {
                        for x in at.0.max(0)..(at.0 + long.0).min(40) {
                            marks[usize::try_from(y * 40 + x).unwrap()] = given;
                        }
                    }
                }
                if dice.roll(3) == 0 {
                    changes.without_a_picture(changed);
                    changed = Changed::default();
                }
                changed.in_the_picture(Area::new((0, 0), (1, 1)));
                changes.gives(given, commits(changed, Some(Some(FORM))));
            }
            for given in 0..last {
                let Some(parts) = since(&changes, given) else {
                    continue;
                };
                told += 1;
                assert!(!parts.is_empty() && parts.len() <= PARTS);
                for (at, mark) in (0..).zip(&marks) {
                    let (x, y) = (at % 40, at / 40);
                    let inside = parts.iter().any(|[left, top, wide, high]| {
                        (*left..left + wide).contains(&x) && (*top..top + high).contains(&y)
                    });
                    assert!(inside || *mark <= given, "{x},{y} since {given}");
                }
            }
        }
        assert!(told > 500, "{told} answers");
    }
    type Sent = (Vec<[i32; 4]>, Option<Option<Form>>);

    fn applied(sent: &[Sent], ends: impl Fn(usize) -> bool) -> Changes {
        let mut changes = Changes::default();
        let (mut waiting, mut last) = (Changed::default(), None);
        for (at, (areas, given)) in (0..).zip(sent) {
            waiting.then(&commits(named(areas), *given));
            last = given.map(|_| at as u64).or(last);
            if !ends(at) {
                continue;
            }
            let changed = std::mem::take(&mut waiting);
            match last.take() {
                Some(last) => changes.gives(last, changed),
                None => changes.without_a_picture(changed),
            }
        }
        changes
    }

    #[test]
    fn commits_applied_together_ask_for_the_same_as_commits_applied_one_by_one() {
        let mut dice = Dice(0x5eed_c4a6_0000_0002);
        let (mut wholes, mut in_parts) = (0, 0);
        for round in 0..6000 {
            let mut sent: Vec<Sent> = vec![(vec![[0, 0, 1, 1]], Some(Some(FORM)))];
            for _ in 0..=dice.roll(6) {
                let mut areas = Vec::new();
                for _ in 0..=dice.roll(2) {
                    let at = [dice.roll(48) - 4, dice.roll(26) - 3];
                    areas.push([at[0], at[1], 1 + dice.roll(8), 1 + dice.roll(5)]);
                }
                let given = match dice.roll(24) {
                    0 => Some(Some(PLAIN)),
                    1 => Some(Some(WIDER)),
                    2 => Some(None),
                    3..10 => None,
                    _ => Some(Some(FORM)),
                };
                sent.push((areas, given));
            }
            let ends: Vec<bool> = sent.iter().map(|_| dice.roll(3) == 0).collect();
            let together = applied(&sent, |at| at == 0 || at + 1 == sent.len() || ends[at]);
            let apart = applied(&sent, |_| true);
            let last = sent.iter().rposition(|(_, given)| given.is_some()).unwrap();
            if !matches!(sent[last].1, Some(Some(FORM))) {
                continue;
            }
            for step in &together.steps {
                let from = step.given as usize;
                let mut whole = from == last;
                let mut before = sent[from].1.unwrap();
                let mut marks = vec![false; 800];
                for (areas, given) in &sent[from + 1..=last] {
                    let named = pixels(areas);
                    if let Some(form) = given {
                        whole |= *form != before || !named.contains(&true);
                        before = *form;
                    }
                    for (mark, named) in marks.iter_mut().zip(named) {
                        *mark |= named;
                    }
                }
                for changes in [&together, &apart] {
                    let parts = since(changes, step.given);
                    let same = match &parts {
                        Some(parts) => !whole && pixels(parts) == marks,
                        None => whole,
                    };
                    assert!(same, "round {round}: {sent:?} {ends:?} gave {parts:?}");
                }
                wholes += i32::from(whole && from != last);
                in_parts += i32::from(!whole);
            }
        }
        assert!(wholes > 1000 && in_parts > 1000, "{wholes} {in_parts}");
    }

    #[test]
    fn more_parts_than_are_kept_are_inside_only_when_the_nearest_of_them_is() {
        let beside: Vec<[i32; 4]> = (0..17).map(|y| [-1, y, 1, 1]).collect();
        let right: Vec<[i32; 4]> = (0..17).map(|x| [40 + x * 2, 10, 1, 1]).collect();
        let below: Vec<[i32; 4]> = (0..17).map(|y| [20, 20 + y * 2, 1, 1]).collect();
        let inside: Vec<[i32; 4]> = (0..17).map(|x| [x * 2, 3, 1, 1]).collect();
        for (mut areas, one, told) in [
            (beside.clone(), [0, -1, 1, 1], false),
            (beside, [9, 9, 1, 1], true),
            (right.clone(), [0, 20, 1, 1], false),
            (right, [5, 5, 1, 1], true),
            (below.clone(), [50, 0, 1, 1], false),
            (below.clone(), [39, 5, 1, 1], false),
            (below, [38, 0, 1, 1], true),
            (inside, [60, 60, 1, 1], true),
        ] {
            areas.push(one);
            for back in [false, true] {
                if back {
                    areas.reverse();
                }
                let mut surface = Changed::default();
                for [x, y, wide, high] in &areas {
                    surface.on_the_surface(Area::new((*x, *y), (*wide, *high)));
                }
                for changed in [named(&areas), surface] {
                    let mut changes = seen_at(1);
                    changes.gives(2, commits(changed, Some(Some(FORM))));
                    let parts = since(&changes, 1);
                    assert_eq!(parts.is_some(), told, "{areas:?}");
                    let seen = parts.map(|parts| pixels(&parts));
                    let named = pixels(&areas);
                    let mut both = named.iter().zip(seen.iter().flatten());
                    assert!(both.all(|(named, seen)| *seen || !named), "{areas:?}");
                }
            }
        }
    }

    fn pixels(parts: &[[i32; 4]]) -> Vec<bool> {
        let one = |at: i32| {
            let (x, y) = (at % 40, at / 40);
            parts.iter().any(|[left, top, wide, high]| {
                (*left..left + wide).contains(&x) && (*top..top + high).contains(&y)
            })
        };
        (0..800).map(one).collect()
    }
}
