use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use bach_wm_model::{Layout, Showing};

use super::*;

fn tags(cards: u32, here: u32, windows: u64) -> Tags {
    let card = |number| CardTag {
        number,
        name: None,
        layout: Layout::Dwindle,
        layouts: Some(Showing::Both),
        empty: false,
        here: number == here,
    };
    let window = |id| WindowTag {
        window: WindowId(id),
        app_id: String::new(),
        title: String::new(),
        process: None,
        width: 500,
        here: false,
        lit: true,
    };
    Tags {
        cards: (1..=cards).map(card).collect(),
        windows: (1..=windows).map(window).collect(),
    }
}

fn counted(tags: &[Tag]) -> (usize, usize) {
    let cards = tags.iter().filter(|tag| matches!(tag, Tag::Card(_)));
    let cards = cards.count();
    (cards, tags.len() - cards)
}

#[test]
fn bach_says_how_many_labels_it_takes_and_untold_there_are_none() {
    let mut labels = Labels::with(Places::default());
    assert_eq!(labels.most, 0);
    for (told, most) in [(0, 0), (12, 12), (248, LABELS), (u32::MAX, LABELS)] {
        labels.has_room_for(told);
        assert_eq!(labels.most, most);
    }
}

#[test]
fn cards_and_windows_share_what_there_is_and_the_workspace_in_view_comes_first() {
    assert_eq!(counted(&chosen(tags(4, 2, 9), LABELS)), (4, 9));
    assert_eq!(counted(&chosen(tags(40, 1, 200), LABELS)), (32, 96));
    assert_eq!(counted(&chosen(tags(40, 1, 3), LABELS)), (40, 3));
    assert_eq!(counted(&chosen(tags(40, 1, 200), 12)), (3, 9));
    assert_eq!(counted(&chosen(tags(2, 1, 200), 12)), (2, 10));
    assert_eq!(chosen(tags(40, 1, 200), 0), []);
    let few = chosen(tags(40, 33, 200), 12);
    let cards = few.iter().take(3).map(Tag::on).collect::<Vec<On>>();
    assert_eq!(cards, [33, 1, 2].map(On::Card));
}

#[test]
fn nothing_is_hung_on_a_label_that_went_and_one_goes_only_between_two_pictures() {
    let life = Arc::new(Life::default());
    let hung = Arc::new(AtomicBool::new(false));
    let (starts, started) = mpsc::channel();
    let hangs = std::thread::spawn({
        let (life, hung) = (Arc::clone(&life), Arc::clone(&hung));
        move || {
            life.while_it_lasts(|| {
                starts.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(50));
                hung.store(true, Ordering::SeqCst);
            })
        }
    });
    started.recv().unwrap();
    let mut before = false;
    life.ends(|| before = hung.load(Ordering::SeqCst));
    assert!(before);
    assert!(hangs.join().unwrap());
    assert!(!life.while_it_lasts(|| unreachable!()));
}
