use super::*;

#[test]
fn test_notification_registry_lifecycle() {
    let registry = NotificationRegistry::new();
    assert!(registry.all().is_empty());

    let item1 = NotificationItem {
        id: "notice-1".into(),
        notif_type: NotificationType::Info,
        title: Some("Plugin".into()),
        message: "Hello".into(),
        timeout_ms: Some(5000),
        created_at: Instant::now(),
        is_hovered: false,
        owner: Some("test-plugin".into()),
    };
    registry.push(item1);
    assert_eq!(registry.all().len(), 1);
    assert_eq!(registry.all()[0].message, "Hello");

    // Update message
    registry.update("notice-1", "Updated message");
    assert_eq!(registry.all()[0].message, "Updated message");

    // Hover
    registry.set_hovered("notice-1", true);
    assert!(registry.is_hovered("notice-1"));

    // Unregister plugin
    registry.unregister_all_of("test-plugin");
    assert!(registry.all().is_empty());
}

#[test]
fn test_notification_queue_keeps_creation_order() {
    let registry = NotificationRegistry::new();
    let make = |id: &str, timeout_ms: Option<u64>| NotificationItem {
        id: id.into(),
        notif_type: NotificationType::Info,
        title: None,
        message: id.into(),
        timeout_ms,
        created_at: Instant::now(),
        is_hovered: false,
        owner: None,
    };

    assert_eq!(registry.head_id(), None);

    registry.push(make("toast-1", Some(5000)));
    registry.push(make("toast-2", Some(3000)));
    registry.push(make("toast-3", Some(1000)));

    // Only the oldest notification is due first; the rest wait their turn.
    assert_eq!(registry.head_id().as_deref(), Some("toast-1"));
    assert_eq!(registry.head().map(|item| item.timeout_ms), Some(Some(5000)));

    assert!(registry.dismiss("toast-1"));
    assert_eq!(registry.head_id().as_deref(), Some("toast-2"));

    // Closing a queued item does not change the head.
    assert!(registry.dismiss("toast-3"));
    assert_eq!(registry.head_id().as_deref(), Some("toast-2"));
}

#[test]
fn test_stack_fan_out_advances_toward_target_and_stops() {
    let registry = NotificationRegistry::new();
    assert_eq!(registry.stack_progress(), 0.0);

    // Fan out: a single short step neither arrives nor overshoots.
    assert!(registry.set_expanded(true));
    assert!(!registry.advance_stack(0.016));
    assert!(registry.stack_progress() > 0.0);
    assert!(registry.stack_progress() < 1.0);

    // Enough steps reach the target exactly and report completion.
    for _ in 0..20 {
        registry.advance_stack(0.016);
    }
    assert_eq!(registry.stack_progress(), 1.0);

    // Collapsing reverses from wherever the progress currently is.
    assert!(registry.set_expanded(false));
    assert!(!registry.advance_stack(0.016));
    assert!(registry.stack_progress() < 1.0);
    for _ in 0..20 {
        registry.advance_stack(0.016);
    }
    assert_eq!(registry.stack_progress(), 0.0);

    // Setting the current target again is not a change.
    assert!(!registry.set_expanded(false));
}

#[test]
fn test_stack_animation_loop_is_claimed_once() {
    let registry = NotificationRegistry::new();
    assert!(registry.begin_stack_animation());
    assert!(!registry.begin_stack_animation());
    registry.end_stack_animation();
    assert!(registry.begin_stack_animation());
}

#[test]
fn test_measured_heights_replace_and_report_change() {
    let registry = NotificationRegistry::new();
    assert!(registry.set_heights(vec![("a".into(), 40.0), ("b".into(), 60.0)]));
    assert_eq!(registry.heights(), vec![("a".into(), 40.0), ("b".into(), 60.0)]);
    assert!(!registry.set_heights(vec![("a".into(), 40.0), ("b".into(), 60.0)]));
    assert!(registry.set_heights(vec![("a".into(), 40.0), ("b".into(), 72.0)]));
}
