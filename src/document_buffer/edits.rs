//! Multi-range edit recording: one undo step for a set of disjoint changes.

use smallvec::SmallVec;
use std::time::Instant;

use crate::state::NoteEditEvent;
use crate::workspace::session_core::ops::{EditEvent, TextOp};
use crate::workspace::session_core::undo::{Selection, Step, TextChange};
use crate::workspace::TabId;

use super::{BufferEvent, DocumentBuffer, Edit};

impl DocumentBuffer {
    /// Records one undo step that replaces several disjoint ranges at once.
    ///
    /// `changes` are `(at, removed, inserted)` where `at` is measured in the
    /// text **before** any of them, in ascending order, and the ranges must not
    /// overlap. They are applied in that order and every stored offset is
    /// translated into the text state at its turn, because `undo_step` replays
    /// a step right-to-left and needs positions that were valid forwards.
    /// One `Step` is recorded, so a column-block edit undoes in one go.
    pub fn record_changes_with_selection(
        &mut self,
        changes: Vec<(usize, String, String)>,
        sel_before: Selection,
        sel_after: Selection,
        origin: Option<TabId>,
    ) -> (BufferEvent, Vec<NoteEditEvent>, EditEvent) {
        let first_at = changes.first().map(|(at, _, _)| *at).unwrap_or(0);
        if changes.is_empty() {
            let edit_line = self.line_of_byte(first_at);
            return (
                BufferEvent::Edited {
                    edit: Edit { start: first_at, old_len: 0, new_len: 0 },
                    source: origin,
                    version: self.version,
                },
                vec![NoteEditEvent { edit_line, at: first_at, old_len: 0, new_len: 0, line_diff: 0 }],
                EditEvent { doc: self.id, version: self.version, ops: SmallVec::new(), origin, cursor_after: Some(sel_after.cursor) },
            );
        }

        let mut note_edits = Vec::with_capacity(changes.len());
        let mut stored = Vec::with_capacity(changes.len());
        let mut ops = SmallVec::new();
        let mut delta: isize = 0;
        self.version += 1;
        for (old_at, removed, inserted) in changes.iter() {
            let at = (*old_at as isize + delta).max(0) as usize;
            delta += inserted.len() as isize - removed.len() as isize;

            let edit_line = self.line_of_byte(at);
            let line_diff = (inserted.matches('\n').count() as isize) - (removed.matches('\n').count() as isize);

            self.rope.replace(at..at + removed.len(), inserted);
            self.line_index.splice_rope(&self.rope, at);
            self.code_checkpoints.truncate_to(edit_line);
            let edit_end_line = self.line_of_byte(at + inserted.len());
            self.table_index
                .borrow_mut()
                .apply_edit(self.version, edit_line, edit_end_line, line_diff, &self.rope);

            note_edits.push(NoteEditEvent {
                edit_line,
                at,
                old_len: removed.len(),
                new_len: inserted.len(),
                line_diff,
            });
            if !removed.is_empty() {
                ops.push(TextOp::Delete { at, len: removed.len() });
            }
            if !inserted.is_empty() {
                ops.push(TextOp::Insert { at, len: inserted.len() });
            }
            stored.push(TextChange { at, removed: removed.clone(), inserted: inserted.clone() });
        }

        self.is_dirty = true;
        if self.first_dirty_time.is_none() {
            self.first_dirty_time = Some(Instant::now());
        }
        self.stats_cache.set(None);

        let first_removed = changes.first().map(|(_, removed, _)| removed.len()).unwrap_or(0);
        let first_inserted = changes.first().map(|(_, _, inserted)| inserted.len()).unwrap_or(0);
        let edit_event = EditEvent {
            doc: self.id,
            version: self.version,
            ops,
            origin,
            cursor_after: Some(sel_after.cursor),
        };
        let buffer_event = BufferEvent::Edited {
            edit: Edit { start: first_at, old_len: first_removed, new_len: first_inserted },
            source: origin,
            version: self.version,
        };

        self.history.record(Step { changes: stored, sel_before, sel_after });

        (buffer_event, note_edits, edit_event)
    }
}
