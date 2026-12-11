use super::*;

#[test]
fn small_trackpad_deltas_step_once_per_threshold() {
    let mut remainder = 0.0;
    assert_eq!(wheel_step(&mut remainder, 9.0), None);
    assert_eq!(wheel_step(&mut remainder, 9.0), None);
    assert_eq!(wheel_step(&mut remainder, 9.0), Some(1));
    assert_eq!(remainder, 0.0, "the step consumes the whole gesture");
}

#[test]
fn reversing_direction_discards_the_old_motion() {
    let mut remainder = 0.0;
    assert_eq!(wheel_step(&mut remainder, 20.0), None);
    assert_eq!(wheel_step(&mut remainder, -8.0), None, "starts over from -8");
    assert_eq!(wheel_step(&mut remainder, -16.0), Some(-1));
}

#[test]
fn line_deltas_are_normalized_by_the_caller() {
    let mut remainder = 0.0;
    assert_eq!(wheel_step(&mut remainder, 1.0 * STEP_PX), Some(1));
    assert_eq!(wheel_step(&mut remainder, 0.0), None);
}

#[test]
fn cycling_wraps_at_both_ends_and_ignores_a_single_tab() {
    assert_eq!(next_tab_index(0, 3, -1), Some(2));
    assert_eq!(next_tab_index(2, 3, 1), Some(0));
    assert_eq!(next_tab_index(1, 3, 1), Some(2));
    assert_eq!(next_tab_index(0, 1, 1), None);
    assert_eq!(next_tab_index(0, 0, -1), None);
}
