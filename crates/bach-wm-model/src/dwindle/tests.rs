use super::*;

fn w(n: u64) -> WindowId {
    WindowId(n)
}

const AREA: Rect = Rect::new(0, 0, 1000, 500);

fn rects(tree: &Dwindle, gap: i32) -> Vec<(u64, Rect)> {
    tree.layout(AREA, gap)
        .into_iter()
        .map(|tile| (tile.window.0, tile.rect))
        .collect()
}

#[test]
fn one_window_fills_the_area() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    assert_eq!(rects(&tree, 10), vec![(1, AREA)]);
}

#[test]
fn a_second_window_splits_along_the_longer_side() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 500, 500)),
            (2, Rect::new(500, 0, 500, 500))
        ]
    );
}

#[test]
fn a_third_window_splits_the_tile_it_opens_beside() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    tree.insert(w(3), Some(w(2)));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 500, 500)),
            (2, Rect::new(500, 0, 500, 250)),
            (3, Rect::new(500, 250, 500, 250)),
        ]
    );
}

#[test]
fn inner_gaps_are_taken_only_between_tiles() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    let tiles = tree.layout(AREA, 10);
    assert_eq!(tiles.len(), 2);
    assert_eq!(
        tiles.first().map(|tile| (tile.rect, tile.edges)),
        Some((Rect::new(0, 0, 495, 500), EDGE_RIGHT))
    );
    assert_eq!(
        tiles.get(1).map(|tile| (tile.rect, tile.edges)),
        Some((Rect::new(505, 0, 495, 500), EDGE_LEFT))
    );
}

#[test]
fn removing_a_window_gives_its_room_to_its_sibling() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    tree.insert(w(3), Some(w(2)));
    tree.remove(w(2));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 500, 500)),
            (3, Rect::new(500, 0, 500, 500))
        ]
    );
    tree.remove(w(1));
    tree.remove(w(3));
    assert!(tree.is_empty());
}

#[test]
fn flipping_turns_the_split_of_the_window() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    assert!(tree.flip(w(2)));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 1000, 250)),
            (2, Rect::new(0, 250, 1000, 250))
        ]
    );
    let mut alone = Dwindle::default();
    alone.insert(w(1), None);
    assert!(!alone.flip(w(1)));
}

#[test]
fn swapping_exchanges_two_tiles() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    tree.swap(w(1), w(2));
    assert_eq!(tree.windows(), vec![w(2), w(1)]);
    tree.swap(w(1), w(9));
    assert_eq!(tree.windows(), vec![w(2), w(1)]);
}

#[test]
fn resizing_moves_the_nearest_split_of_that_direction() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    assert!(tree.resize(w(1), AREA, 100, 0));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 600, 500)),
            (2, Rect::new(600, 0, 400, 500))
        ]
    );
    assert!(tree.resize(w(2), AREA, 100, 0));
    assert_eq!(
        rects(&tree, 0),
        vec![
            (1, Rect::new(0, 0, 500, 500)),
            (2, Rect::new(500, 0, 500, 500))
        ]
    );
    assert!(!tree.resize(w(1), AREA, 0, 100));
}

#[test]
fn a_split_never_shrinks_a_side_below_a_tenth() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(2), Some(w(1)));
    tree.resize(w(1), AREA, -5000, 0);
    assert_eq!(
        rects(&tree, 0).first().map(|(_, rect)| rect.width),
        Some(100)
    );
}

#[test]
fn a_window_is_inserted_once() {
    let mut tree = Dwindle::default();
    tree.insert(w(1), None);
    tree.insert(w(1), None);
    assert_eq!(tree.windows(), vec![w(1)]);
}
