use super::*;
use crate::dwindle::pushed;
use crate::geometry::{EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP};

const AREA: Rect = Rect::new(10, 10, 1900, 1060);

fn w(n: u64) -> WindowId {
    WindowId(n)
}

#[test]
fn one_window_fills_the_area() {
    let tiles = layout(&[w(1)], AREA, 5, DEFAULT_SHARE);
    assert_eq!(tiles.len(), 1);
    assert_eq!(tiles[0].rect, AREA);
    assert_eq!(tiles[0].edges, 0);
}

#[test]
fn the_master_takes_the_left_half_and_the_stack_shares_the_right() {
    let tiles = layout(&[w(1), w(2), w(3)], AREA, 6, DEFAULT_SHARE);
    assert_eq!(tiles[0].window, w(1));
    assert_eq!(tiles[0].rect, Rect::new(10, 10, 947, 1060));
    assert_eq!(tiles[0].edges, EDGE_RIGHT);
    assert_eq!(tiles[1].rect, Rect::new(963, 10, 947, 527));
    assert_eq!(tiles[1].edges, EDGE_LEFT | EDGE_BOTTOM);
    assert_eq!(tiles[2].rect, Rect::new(963, 543, 947, 527));
    assert_eq!(tiles[2].edges, EDGE_LEFT | EDGE_TOP);
}

#[test]
fn stack_heights_add_up_to_the_area() {
    let windows: Vec<WindowId> = (1..=8).map(w).collect();
    let tiles = layout(&windows, AREA, 0, DEFAULT_SHARE);
    let total: i32 = tiles.iter().skip(1).map(|tile| tile.rect.height).sum();
    assert_eq!(total, AREA.height);
    assert_eq!(
        tiles.last().map(|tile| tile.rect.bottom()),
        Some(AREA.bottom())
    );
}

#[test]
fn the_share_stays_between_a_tenth_and_nine_tenths() {
    assert_eq!(pushed(500_000, 40, 1900), 521_053);
    assert_eq!(pushed(500_000, -100_000, 1900), 100_000);
    assert_eq!(pushed(500_000, 100_000, 1900), 900_000);
    assert_eq!(pushed(500_000, 40, 0), 500_000);
    let tiles = layout(&[w(1), w(2)], AREA, 0, 5_000_000);
    assert_eq!(tiles[0].rect.width, 1710);
}

#[test]
fn no_windows_no_tiles() {
    assert!(layout(&[], AREA, 5, DEFAULT_SHARE).is_empty());
}

#[test]
fn stack_windows_show_equal_heights_between_their_gaps() {
    let windows: Vec<WindowId> = (1..=4).map(w).collect();
    let tiles = layout(&windows, AREA, 200, DEFAULT_SHARE);
    let heights: Vec<i32> = tiles.iter().skip(1).map(|tile| tile.rect.height).collect();
    assert_eq!(heights, vec![220, 220, 220]);
    assert_eq!(tiles[1].rect.y, AREA.y);
    assert_eq!(tiles[3].rect.bottom(), AREA.bottom());
    assert_eq!(tiles[2].rect.y - tiles[1].rect.bottom(), 200);
    let odd = layout(&windows, AREA, 5, DEFAULT_SHARE);
    let heights: Vec<i32> = odd.iter().skip(1).map(|tile| tile.rect.height).collect();
    assert!(
        heights.iter().max().unwrap() - heights.iter().min().unwrap() <= 1,
        "{heights:?}"
    );
    assert_eq!(odd[2].rect.y - odd[1].rect.bottom(), 5);
}

#[test]
fn ten_steps_on_a_wide_screen_move_the_edge_by_ten_steps() {
    let wide = Rect::new(10, 10, 5100, 1420);
    let before = layout(&[w(1), w(2)], wide, 0, DEFAULT_SHARE)[0].rect.width;
    let mut share = DEFAULT_SHARE;
    for _ in 0..10 {
        share = pushed(share, 40, wide.width);
    }
    let after = layout(&[w(1), w(2)], wide, 0, share)[0].rect.width;
    assert!((after - before - 400).abs() <= 1, "{before} {after}");
}

#[test]
fn gaps_too_big_for_the_screen_shrink_so_every_tile_stays_inside() {
    let inside = |area: Rect, tiles: &[Tile]| {
        tiles.iter().all(|tile| {
            tile.rect.width >= 1
                && tile.rect.height >= 1
                && tile.rect.x >= area.x
                && tile.rect.y >= area.y
                && tile.rect.right() <= area.right()
                && tile.rect.bottom() <= area.bottom()
        })
    };
    let small = Rect::new(10, 10, 1260, 700);
    let windows: Vec<WindowId> = (1..=6).map(w).collect();
    let tiles = layout(&windows, small, 200, DEFAULT_SHARE);
    assert!(inside(small, &tiles), "{tiles:?}");
    let narrow = Rect::new(10, 10, 780, 580);
    let tiles = layout(&windows[..2], narrow, 200, *RATIO_RANGE.end());
    assert!(inside(narrow, &tiles), "{tiles:?}");
}
