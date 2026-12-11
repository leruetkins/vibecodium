use std::collections::VecDeque;

use super::NotificationItem;

/// How many dismissed notifications stay readable in the bell panel.
const HISTORY_CAPACITY: usize = 50;

/// Recently dismissed notifications, oldest first, plus an unread counter.
///
/// The registry moves an item here the moment it leaves the screen, so the
/// bell keeps what the toast itself showed for only a few seconds.
#[derive(Debug, Default)]
pub struct NotificationHistory {
    entries: VecDeque<NotificationItem>,
    unread: usize,
}

impl NotificationHistory {
    /// Archive a notification that left the screen.
    pub fn archive(&mut self, item: NotificationItem) {
        self.entries.push_back(item);
        self.unread = self.unread.saturating_add(1);
        while self.entries.len() > HISTORY_CAPACITY {
            self.entries.pop_front();
        }
        self.unread = self.unread.min(self.entries.len());
    }

    /// Notifications archived since the panel was last opened.
    pub fn unread(&self) -> usize {
        self.unread
    }

    /// Everything in the history counts as seen once the panel opens.
    pub fn mark_all_read(&mut self) {
        self.unread = 0;
    }

    /// Snapshot of the archived notifications, oldest first.
    pub fn entries(&self) -> Vec<NotificationItem> {
        self.entries.iter().cloned().collect()
    }

    /// Whether any dismissed notification is still readable.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Remove one archived notification, e.g. from a row's close button.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(index) = self.entries.iter().position(|item| item.id == id) else {
            return false;
        };
        self.entries.remove(index);
        self.unread = self.unread.min(self.entries.len());
        true
    }

    /// Forget every archived notification and its unread count.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.unread = 0;
    }

    /// Drop the history of an unloaded plugin along with its live toasts.
    pub fn remove_owner(&mut self, owner: &str) {
        self.entries.retain(|item| item.owner.as_deref() != Some(owner));
        self.unread = self.unread.min(self.entries.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::notification::NotificationType;

    fn item(id: &str) -> NotificationItem {
        NotificationItem {
            id: id.into(),
            notif_type: NotificationType::Info,
            title: None,
            message: id.into(),
            timeout_ms: Some(3000),
            created_at: std::time::Instant::now(),
            is_hovered: false,
            owner: None,
        }
    }

    #[test]
    fn archiving_counts_unread_until_the_panel_opens() {
        let mut history = NotificationHistory::default();
        history.archive(item("a"));
        history.archive(item("b"));
        assert_eq!(history.unread(), 2);
        assert_eq!(history.entries().len(), 2);

        history.mark_all_read();
        assert_eq!(history.unread(), 0);
        assert_eq!(history.entries().len(), 2);
    }

    #[test]
    fn history_is_capped_and_drops_the_oldest_entry() {
        let mut history = NotificationHistory::default();
        for index in 0..(HISTORY_CAPACITY + 3) {
            history.archive(item(&format!("toast-{index}")));
        }
        let entries = history.entries();
        assert_eq!(entries.len(), HISTORY_CAPACITY);
        assert_eq!(entries.first().map(|item| item.id.as_str()), Some("toast-3"));
        assert_eq!(history.unread(), HISTORY_CAPACITY);
    }

    #[test]
    fn removing_one_entry_leaves_the_rest() {
        let mut history = NotificationHistory::default();
        history.archive(item("a"));
        history.archive(item("b"));
        assert!(history.remove("a"));
        assert!(!history.remove("a"));
        let entries = history.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "b");
        assert_eq!(history.unread(), 1);
    }

    #[test]
    fn clearing_and_owner_removal_reset_the_badge() {
        let mut history = NotificationHistory::default();
        let mut owned = item("owned");
        owned.owner = Some("plugin".into());
        history.archive(owned);
        history.archive(item("plain"));

        history.remove_owner("plugin");
        assert_eq!(history.entries().len(), 1);
        assert_eq!(history.unread(), 1);

        history.clear();
        assert!(history.is_empty());
        assert_eq!(history.unread(), 0);
    }
}
