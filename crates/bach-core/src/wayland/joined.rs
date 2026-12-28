use super::changed::Changed;
use super::points::Pair;

#[derive(Debug)]
pub struct Update<B, F, L> {
    pub picture: Option<Option<B>>,
    pub points: Pair,
    pub moved: Option<(i32, i32)>,
    pub changed: Changed,
    pub frames: Vec<F>,
    pub look: L,
}

impl<B: PartialEq, F, L> Update<B, F, L> {
    pub fn then(&mut self, newer: Update<B, F, L>) -> Option<B> {
        if newer.picture.is_some() {
            self.points = newer.points;
        }
        let mut free = None;
        if let Some(picture) = newer.picture
            && let Some(Some(before)) = self.picture.replace(picture)
            && self.picture.as_ref().and_then(Option::as_ref) != Some(&before)
        {
            free = Some(before);
        }
        self.moved = match (self.moved, newer.moved) {
            (Some(first), Some(second)) => Some((
                first.0.saturating_add(second.0),
                first.1.saturating_add(second.1),
            )),
            (first, second) => first.or(second),
        };
        self.changed.then(&newer.changed);
        self.frames.extend(newer.frames);
        self.look = newer.look;
        free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(picture: Option<Option<u8>>, frames: &[u8]) -> Update<u8, u8, u8> {
        Update {
            picture,
            points: Pair::default(),
            moved: None,
            changed: Changed::default(),
            frames: frames.to_vec(),
            look: 1,
        }
    }

    #[test]
    fn a_newer_picture_takes_the_place_of_the_one_that_waits_and_that_one_is_free() {
        let mut waiting = update(Some(Some(1)), &[]);
        assert_eq!(waiting.then(update(Some(Some(2)), &[])), Some(1));
        assert_eq!(waiting.picture, Some(Some(2)));
        assert_eq!(waiting.then(update(Some(None), &[])), Some(2));
        assert_eq!(waiting.picture, Some(None));
        assert_eq!(waiting.then(update(Some(Some(3)), &[])), None);
        assert_eq!(waiting.picture, Some(Some(3)));
    }

    #[test]
    fn the_same_picture_again_and_a_commit_with_none_free_nothing() {
        let mut waiting = update(Some(Some(1)), &[]);
        assert_eq!(waiting.then(update(Some(Some(1)), &[])), None);
        assert_eq!(waiting.then(update(None, &[])), None);
        assert_eq!(waiting.picture, Some(Some(1)));
        let mut nothing = update(None, &[]);
        assert_eq!(nothing.then(update(None, &[])), None);
        assert_eq!(nothing.picture, None);
        assert_eq!(nothing.then(update(Some(Some(4)), &[])), None);
        assert_eq!(nothing.picture, Some(Some(4)));
    }

    #[test]
    fn frames_stay_in_the_order_they_were_asked_for() {
        let mut waiting = update(None, &[1, 2]);
        waiting.then(update(None, &[]));
        waiting.then(update(None, &[3]));
        waiting.then(update(None, &[4, 5]));
        assert_eq!(waiting.frames, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn moves_add_up_and_the_newest_look_stays() {
        let mut waiting = update(None, &[]);
        waiting.then(Update {
            moved: Some((3, -4)),
            look: 2,
            ..update(None, &[])
        });
        assert_eq!((waiting.moved, waiting.look), (Some((3, -4)), 2));
        waiting.then(update(None, &[]));
        assert_eq!((waiting.moved, waiting.look), (Some((3, -4)), 1));
        waiting.then(Update {
            moved: Some((5, 10)),
            look: 7,
            ..update(None, &[])
        });
        assert_eq!((waiting.moved, waiting.look), (Some((8, 6)), 7));
        waiting.then(Update {
            moved: Some((i32::MAX, i32::MIN)),
            ..update(None, &[])
        });
        waiting.then(Update {
            moved: Some((i32::MAX, i32::MIN)),
            ..update(None, &[])
        });
        assert_eq!(waiting.moved, Some((i32::MAX, i32::MIN)));
    }
}
