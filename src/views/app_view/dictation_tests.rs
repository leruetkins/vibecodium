use super::{dictation_joined, shorten_title, DictationUi};
use crate::dictation::{Level, Phase, Source};

#[test]
fn pausing_clears_the_meter_frame() {
    let mut ui = DictationUi::default();
    ui.levels = vec![Level { source: Source::Microphone, value: 4, lost: false, devices: Vec::new() }];
    ui.apply_levels(Phase::Loading, Vec::new());
    assert_eq!(ui.levels, vec![Level { source: Source::Microphone, value: 4, lost: false, devices: Vec::new() }]);

    ui.apply_levels(Phase::Paused, Vec::new());
    assert!(ui.levels.is_empty());

    ui.apply_levels(Phase::Listening, vec![Level { source: Source::Microphone, value: 2, lost: false, devices: Vec::new() }]);
    assert_eq!(ui.levels[0].value, 2);
}

#[test]
fn a_single_source_is_joined_with_a_space() {
    assert_eq!(dictation_joined("", None, "hello"), "hello");
    assert_eq!(dictation_joined("word", None, "next"), " next");
    assert_eq!(dictation_joined("word\n", None, "next"), "next");
}

#[test]
fn a_named_source_starts_a_new_paragraph_once() {
    let label = "**Microphone:** ";
    assert_eq!(dictation_joined("", Some(label), "hello"), "**Microphone:** hello");
    assert_eq!(dictation_joined("word", Some(label), "hello"), "\n\n**Microphone:** hello");
    assert_eq!(dictation_joined("word\n", Some(label), "hello"), "\n**Microphone:** hello");
    assert_eq!(dictation_joined("**Microphone:** word", Some(label), "hello"), " hello");
}

#[test]
fn long_background_note_titles_are_shortened_with_ellipsis() {
    assert_eq!(shorten_title("Meeting"), "Meeting");
    let long = "Very long meeting note title that exceeds the limit";
    let short = shorten_title(long);
    assert!(short.ends_with('…'));
    assert!(short.chars().count() <= 29);
}
