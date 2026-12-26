use super::*;

#[test]
fn a_note_is_kept_only_when_asked_and_replaces_the_one_before() {
    let mut note = Note::default();
    assert_eq!(note.write(b"first"), Ok(()));
    assert_eq!(note.kept(), b"");
    note.keep();
    assert_eq!(note.kept(), b"first");
    assert_eq!(note.write(b"sec"), Ok(()));
    assert_eq!(note.write(b"ond"), Ok(()));
    assert_eq!(note.kept(), b"first");
    note.keep();
    assert_eq!(note.kept(), b"second");
    note.keep();
    assert_eq!(note.kept(), b"");
}

#[test]
fn a_draft_dropped_never_becomes_the_note() {
    let mut note = Note::default();
    assert_eq!(note.write(b"kept"), Ok(()));
    note.keep();
    assert_eq!(note.write(b"half"), Ok(()));
    note.drop_draft();
    assert_eq!(note.write(b"new"), Ok(()));
    note.keep();
    assert_eq!(note.kept(), b"new");
}

#[test]
fn a_note_longer_than_64_kib_is_refused_and_the_kept_one_stays() {
    let mut note = Note::default();
    assert_eq!(note.write(b"kept"), Ok(()));
    note.keep();
    assert_eq!(note.write(&vec![1; NOTE_MOST]), Ok(()));
    assert_eq!(note.write(&[1]), Err(TooLong));
    assert_eq!(note.kept(), b"kept");
    note.keep();
    assert_eq!(note.kept(), b"");
}

#[test]
fn the_note_is_told_in_parts_that_fit_a_message() {
    let mut note = Note::default();
    let written: Vec<u8> = (0..NOTE_MOST).map(|n| (n % 251) as u8).collect();
    assert_eq!(note.write(&written), Ok(()));
    note.keep();
    let parts: Vec<&[u8]> = note.parts().collect();
    assert!(
        parts
            .iter()
            .all(|part| part.len() <= NOTE_PART && !part.is_empty())
    );
    assert_eq!(parts.concat(), written);
    assert_eq!(Note::default().parts().count(), 0);
}
