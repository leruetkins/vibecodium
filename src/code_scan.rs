//! Fence-parity checkpoints, so a window can start mid-document.
//!
//! The renderer draws a window around the viewport (see [`crate::editor_window`]),
//! and the window's code-fence states used to be computed from `in_code_block =
//! false` — correct only if the window starts at the top of the file. A window
//! placed in the middle of a 400 MB note therefore painted the inside of a code
//! block as plain text.
//!
//! Knowing the state at an arbitrary line normally means scanning from line 0,
//! which is exactly the O(document) work the whole plan exists to remove. So the
//! scan is kept, but *checkpointed*: the state is recorded every
//! [`CHECKPOINT_LINES`] lines, and resolving any line costs a jump to the
//! nearest checkpoint plus at most one block of lines.
//!
//! The table is filled **lazily and in bounded slices**: only as far as the
//! window actually reaches, plus a little ahead of it per frame. Nothing here
//! ever scans the whole document on the way in, and nothing blocks on it.

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};

use crate::line_index::LineIndex;
use crate::markdown::{CodeScanState, CodeScanner};

/// Lines between two stored checkpoint states.
///
/// The same trade-off as [`crate::line_index::LINE_BLOCK`]: larger means less
/// memory and a longer roll-forward. 1024 keeps the roll-forward well under the
/// cost of shaping a row.
pub const CHECKPOINT_LINES: usize = 1024;

/// Lines a single opportunistic extension may consume.
///
/// This is the "scan ahead while the user reads" budget. It is deliberately
/// small enough to be invisible inside a frame — a few tens of microseconds —
/// so the document is walked in the background of normal rendering rather than
/// in one blocking pass.
pub const SCAN_SLICE_LINES: usize = 4096;

/// Distance a forward checkpoint request may scan on the calling thread.
///
/// Normal wheel scrolling and ordinary notes stay inside this budget and get
/// exact fence states immediately. A scrollbar jump across a huge file is much
/// farther, so it hands the distance to a background thread and returns at
/// once instead of freezing the UI for a full pass over the skipped text.
pub const SYNC_SCAN_LINES: usize = 131_072;

/// Checkpoint states per message from the background scanner. Each checkpoint
/// is [`CHECKPOINT_LINES`] lines, so a batch is ~64k lines: small enough to be
/// picked up promptly, large enough to keep channel traffic negligible.
const SCAN_BATCH: usize = 64;

/// Message from the background checkpoint scanner.
#[derive(Debug)]
enum ScanBatch {
    /// Checkpoints `(line, state before line)` in document order.
    Points(Vec<(usize, CodeScanState)>),
    /// The scan consumed lines up to `scanned`; `cursor` is the state after
    /// that prefix.
    Done { scanned: usize, cursor: CodeScanState },
}

/// Fence state every [`CHECKPOINT_LINES`] lines, filled on demand.
///
/// Filling is incremental: short forward steps and small notes are scanned
/// synchronously, while a far jump (scrollbar, search hit, restore) starts a
/// background scan over the rope and returns immediately with the last known
/// state. Callers poll [`CodeCheckpoints::poll_rope`] and rebuild once the
/// scan has reached the line they need.
#[derive(Debug)]
pub struct CodeCheckpoints {
    /// `blocks[k]` is the scanner state **before** line `k * CHECKPOINT_LINES`.
    /// Always non-empty: index 0 is the state before the first line.
    blocks: Vec<CodeScanState>,
    /// Lines the scan has consumed. The state before line `scanned` is known.
    scanned: usize,
    /// The state after `scanned` lines -- the resume point for the next slice.
    cursor: CodeScanState,
    /// Farthest line any caller has asked for; the background scan runs here.
    wanted: usize,
    /// Running background scan, if any.
    scan: Option<Receiver<ScanBatch>>,
    /// Persisted checkpoint hint `(line, state before line)` validated against
    /// the file's `(len, mtime)` on open, so mid-document windows render code
    /// blocks with their real font and backdrop from the very first frame
    /// while the background scan populates the full table.
    hint: Option<(usize, CodeScanState)>,
}

impl Clone for CodeCheckpoints {
    fn clone(&self) -> Self {
        Self {
            blocks: self.blocks.clone(),
            scanned: self.scanned,
            cursor: self.cursor,
            wanted: self.wanted,
            scan: None,
            hint: self.hint,
        }
    }
}

impl Default for CodeCheckpoints {
    fn default() -> Self {
        Self::new()
    }
}

impl CodeCheckpoints {
    pub fn new() -> Self {
        Self {
            blocks: vec![CodeScanState::default()],
            scanned: 0,
            cursor: CodeScanState::default(),
            wanted: 0,
            scan: None,
            hint: None,
        }
    }

    /// Lines the scan has reached. The state before any line below this is known.
    pub fn scanned_lines(&self) -> usize {
        self.scanned
    }

    /// State after the scanned prefix. Once the scan reaches the end, its
    /// `block_id` is the number of fence pairs seen; an open last block still
    /// carries that id. Callers use it to enumerate every block in a note
    /// without scanning the text a second time.
    pub fn cursor_state(&self) -> CodeScanState {
        self.cursor
    }

    /// Whether the scan has reached the end of the document.
    pub fn is_complete(&self, lines_total: usize) -> bool {
        self.scanned >= lines_total
    }

    /// Drop every checkpoint after `line`.
    ///
    /// An edit at line `E` leaves lines before `E` untouched, so checkpoints at
    /// or before it stay valid and the rest are simply forgotten; the next
    /// extension re-consumes them from the text. An in-flight background scan
    /// is cancelled (its receiver is dropped, so the worker stops at its next
    /// batch) and restarted from the surviving prefix on demand.
    pub fn truncate_to(&mut self, line: usize) {
        let keep = (line / CHECKPOINT_LINES).min(self.blocks.len().saturating_sub(1));
        self.blocks.truncate(keep + 1);
        self.scanned = keep * CHECKPOINT_LINES;
        self.cursor = self.blocks[keep];
        self.wanted = self.scanned;
        self.scan = None;
        if self.hint.is_some_and(|(hl, _)| hl > line) {
            self.hint = None;
        }
    }

    /// Forget everything. Used when the whole text is replaced wholesale, as in
    /// undo/redo, where no prefix can be trusted.
    pub fn reset(&mut self) {
        self.blocks.truncate(1);
        self.blocks[0] = CodeScanState::default();
        self.scanned = 0;
        self.cursor = CodeScanState::default();
        self.wanted = 0;
        self.scan = None;
        self.hint = None;
    }

    /// Seeds a persisted checkpoint hint `(line, state before line)` when the
    /// exact scan has not reached `line` yet.
    pub fn set_hint(&mut self, line: usize, state: CodeScanState) {
        if line > self.scanned {
            self.hint = Some((line, state));
        }
    }

    /// Returns the best known checkpoint at or before `line` (either from the
    /// exact table or from a persisted hint within `SYNC_SCAN_LINES`), for
    /// persisting across restarts.
    pub fn best_checkpoint_at_or_before(&self, line: usize) -> Option<(usize, CodeScanState)> {
        if line <= self.scanned {
            let k = (line / CHECKPOINT_LINES).min(self.blocks.len() - 1);
            return Some((k * CHECKPOINT_LINES, self.blocks[k]));
        }
        if let Some((hint_line, hint_state)) = self.hint {
            if hint_line <= line && line - hint_line <= SYNC_SCAN_LINES {
                return Some((hint_line, hint_state));
            }
        }
        None
    }

    /// State before `line`, or `None` if the scan has not reached it yet.
    ///
    /// Costs one checkpoint jump plus at most [`CHECKPOINT_LINES`] lines of
    /// scanning — never a scan from the top of the file.
    pub fn state_at(
        &self,
        content: &str,
        line_index: &LineIndex,
        line: usize,
    ) -> Option<CodeScanState> {
        if line > self.scanned {
            return None;
        }
        let k = (line / CHECKPOINT_LINES).min(self.blocks.len() - 1);
        let base = k * CHECKPOINT_LINES;
        if base >= line {
            return Some(self.blocks[k]);
        }
        let mut scanner = CodeScanner::from_state(self.blocks[k]);
        consume(&mut scanner, content, line_index, base, line, |_, _| {});
        Some(scanner.state())
    }

    /// Extend the scan until it has reached `to_line`, in one go.
    ///
    /// Synchronous entry point for in-memory text (tests and helpers that do
    /// not own a rope).
    pub fn ensure(&mut self, content: &str, line_index: &LineIndex, to_line: usize) {
        if to_line > self.scanned {
            self.extend_by(content, line_index, to_line - self.scanned);
        }
    }

    /// Request checkpoints up to `to_line` on the window-build path.
    ///
    /// A short forward step is scanned synchronously -- a few thousand lines are
    /// far cheaper than a frame. A far jump starts a background scan over a
    /// cloned rope and returns immediately; the caller builds the window with
    /// the last known state and polls until the scan reaches its first line.
    pub fn ensure_rope(&mut self, rope: &crop::Rope, to_line: usize) {
        self.poll_rope(rope);
        let lines_total = rope_lines(rope);
        let to_line = to_line.min(lines_total);
        if to_line <= self.scanned {
            return;
        }
        self.wanted = self.wanted.max(to_line);
        if self.scan.is_none() && to_line - self.scanned <= SYNC_SCAN_LINES {
            self.extend_by_rope(rope, to_line - self.scanned);
            return;
        }
        if self.scan.is_none() {
            self.start_scan(rope);
        }
    }

    /// Drains finished background-scan batches and resumes scanning if the
    /// requested frontier moved past the completed prefix.
    ///
    /// Returns `true` when any new checkpoint or frontier arrived.
    pub fn poll_rope(&mut self, rope: &crop::Rope) -> bool {
        let changed = self.poll();
        if self.scan.is_none() && self.wanted > self.scanned {
            self.start_scan(rope);
        }
        changed
    }

    /// Returns `true` when a background scan is still running.
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Scans the rest of the document on the calling thread in bounded slices.
    ///
    /// Used where the total block count is needed (fold-all) and the result
    /// cannot wait for frame-by-frame polling.
    pub fn finish_rope(&mut self, rope: &crop::Rope) {
        self.scan = None;
        let lines_total = rope_lines(rope);
        while self.scanned < lines_total {
            let step = (lines_total - self.scanned).min(SCAN_SLICE_LINES);
            if self.extend_by_rope(rope, step) == 0 {
                break;
            }
        }
        self.wanted = self.wanted.max(self.scanned);
    }

    fn poll(&mut self) -> bool {
        let Some(job) = self.scan.as_ref() else {
            return false;
        };
        let mut changed = false;
        let mut finished = false;
        loop {
            match job.try_recv() {
                Ok(ScanBatch::Points(points)) => {
                    for (line, state) in points {
                        let idx = line / CHECKPOINT_LINES;
                        if idx == self.blocks.len() {
                            self.blocks.push(state);
                        }
                        if line >= self.scanned {
                            self.scanned = line;
                            self.cursor = state;
                            changed = true;
                        }
                    }
                }
                Ok(ScanBatch::Done { scanned, cursor }) => {
                    if scanned >= self.scanned {
                        self.scanned = scanned;
                        self.cursor = cursor;
                        changed = true;
                    }
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if self.hint.is_some_and(|(hl, _)| self.scanned >= hl) {
            self.hint = None;
        }
        if finished {
            self.scan = None;
        }
        changed
    }

    fn start_scan(&mut self, rope: &crop::Rope) {
        let lines_total = rope_lines(rope);
        let target = self.wanted.min(lines_total);
        if target <= self.scanned {
            return;
        }
        let (tx, rx) = channel();
        let (from, state) = (self.scanned, self.cursor);
        let thread_rope = rope.clone();
        let spawned = crate::dictation::threads::background("code-checkpoints", move || {
            scan_rope(thread_rope, from, state, target, tx);
        });
        if spawned.is_ok() {
            self.scan = Some(rx);
        } else {
            self.extend_by_rope(rope, target - from);
        }
    }

    /// Fence state before `line`, scanning forward from the nearest checkpoint using `crop::Rope`.
    pub fn state_at_rope(&self, rope: &crop::Rope, line: usize) -> Option<CodeScanState> {
        let (base, base_state) = if line <= self.scanned {
            let k = (line / CHECKPOINT_LINES).min(self.blocks.len().saturating_sub(1));
            (k * CHECKPOINT_LINES, self.blocks[k])
        } else if let Some((hint_line, hint_state)) = self.hint {
            if hint_line <= line && line - hint_line <= SYNC_SCAN_LINES {
                (hint_line, hint_state)
            } else {
                return None;
            }
        } else {
            return None;
        };
        if base >= line {
            return Some(base_state);
        }
        let mut scanner = CodeScanner::from_state(base_state);
        let base_byte = if base < rope.line_len() { rope.byte_of_line(base) } else { rope.byte_len() };
        let line_byte = if line < rope.line_len() { rope.byte_of_line(line) } else { rope.byte_len() };
        let slice = if base_byte < line_byte { rope.byte_slice(base_byte..line_byte).to_string() } else { String::new() };
        consume_slice(&mut scanner, &slice, base, line, |_, _| {});
        Some(scanner.state())
    }

    /// Extend the scan by at most `max_lines`, returning how many were consumed.
    ///
    /// The opportunistic half of the design: called once per frame so that a
    /// document is walked ahead of the user without any thread, any channel and
    /// any copy of the text — the text is already here, and a slice of a few
    /// thousand lines is far too small to be noticed in a frame.
    pub fn extend_slice(
        &mut self,
        content: &str,
        line_index: &LineIndex,
        max_lines: usize,
    ) -> usize {
        self.extend_by(content, line_index, max_lines)
    }

    /// Extend the scan by at most `max_lines` using a `crop::Rope`.
    ///
    /// While a background scan is running it owns the prefix, so this only
    /// polls and reports no synchronous progress; the scan continues on its
    /// own thread.
    pub fn extend_slice_rope(&mut self, rope: &crop::Rope, max_lines: usize) -> usize {
        self.poll_rope(rope);
        if self.scan.is_some() {
            return 0;
        }
        let consumed = self.extend_by_rope(rope, max_lines);
        self.wanted = self.wanted.max(self.scanned);
        consumed
    }

    fn extend_by_rope(&mut self, rope: &crop::Rope, max_lines: usize) -> usize {
        let lines_total = rope_lines(rope);
        if max_lines == 0 || self.scanned >= lines_total {
            return 0;
        }
        let from = self.scanned;
        let to = from.saturating_add(max_lines).min(lines_total);

        let from_byte = if from < rope.line_len() { rope.byte_of_line(from) } else { rope.byte_len() };
        let to_byte = if to < rope.line_len() { rope.byte_of_line(to) } else { rope.byte_len() };
        let slice = if from_byte < to_byte { rope.byte_slice(from_byte..to_byte).to_string() } else { String::new() };

        let mut scanner = CodeScanner::from_state(self.cursor);
        let consumed = consume_slice(
            &mut scanner,
            &slice,
            from,
            to,
            |line, state| {
                if line % CHECKPOINT_LINES == 0 {
                    self.blocks.push(state);
                }
            },
        );

        self.cursor = scanner.state();
        self.scanned = from + consumed;
        self.wanted = self.wanted.max(self.scanned);
        consumed
    }

    fn extend_by(&mut self, content: &str, line_index: &LineIndex, max_lines: usize) -> usize {
        let lines_total = line_index.lines();
        if max_lines == 0 || self.scanned >= lines_total {
            return 0;
        }
        let from = self.scanned;
        let to = from.saturating_add(max_lines).min(lines_total);

        let mut scanner = CodeScanner::from_state(self.cursor);
        let consumed = consume(
            &mut scanner,
            content,
            line_index,
            from,
            to,
            |line, state| {
                if line % CHECKPOINT_LINES == 0 {
                    self.blocks.push(state);
                }
            },
        );

        self.cursor = scanner.state();
        self.scanned = from + consumed;
        consumed
    }

    /// Bytes held, for the open-path benchmark.
    pub fn bytes(&self) -> usize {
        self.blocks.capacity() * std::mem::size_of::<CodeScanState>()
    }
}

fn rope_lines(rope: &crop::Rope) -> usize {
    let len = rope.byte_len();
    rope.line_len() + usize::from(len == 0 || rope.byte(len - 1) == b'\n')
}

/// Streams the rope from `from` to `until` on a background thread, emitting
/// one checkpoint every [`CHECKPOINT_LINES`] lines in batches.
///
/// Uses `memchr` to scan raw chunk bytes for `b"```"` and `b'\n'`, skipping
/// per-line trimming on the vast majority of lines that cannot contain a fence
/// and avoiding any whole-span `String` copy for huge notes.
fn scan_rope(
    rope: crop::Rope,
    from: usize,
    state: CodeScanState,
    until: usize,
    tx: Sender<ScanBatch>,
) {
    let lines_total = rope_lines(&rope);
    let to = until.min(lines_total).max(from);
    let from_byte = if from < rope.line_len() { rope.byte_of_line(from) } else { rope.byte_len() };
    let to_byte = if to < rope.line_len() { rope.byte_of_line(to) } else { rope.byte_len() };

    let finder = memchr::memmem::Finder::new(b"```");
    let mut state = state;
    let mut line = from;
    let mut batch: Vec<(usize, CodeScanState)> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let disconnected = std::cell::Cell::new(false);

    let mut emit = |cp_line: usize, cp_state: CodeScanState| {
        if disconnected.get() {
            return;
        }
        batch.push((cp_line, cp_state));
        if batch.len() >= SCAN_BATCH
            && tx.send(ScanBatch::Points(std::mem::take(&mut batch))).is_err()
        {
            disconnected.set(true);
        }
    };

    if from_byte < to_byte {
        let slice = rope.byte_slice(from_byte..to_byte);
        for chunk in slice.chunks() {
            let bytes = chunk.as_bytes();
            let Some(last_nl) = memchr::memrchr(b'\n', bytes) else {
                pending.extend_from_slice(bytes);
                continue;
            };
            let mut body_start = 0usize;
            if !pending.is_empty() {
                let first_nl = memchr::memchr(b'\n', bytes).unwrap_or(last_nl);
                pending.extend_from_slice(&bytes[..first_nl]);
                step_fence_line_bytes(&pending, &mut state, &finder);
                pending.clear();
                line += 1;
                if line % CHECKPOINT_LINES == 0 {
                    emit(line, state);
                    if disconnected.get() {
                        break;
                    }
                }
                body_start = first_nl + 1;
            }
            if body_start <= last_nl {
                scan_complete_lines_bytes(
                    &bytes[body_start..=last_nl],
                    &finder,
                    &mut line,
                    &mut state,
                    &mut emit,
                );
                if disconnected.get() {
                    break;
                }
            }
            if last_nl + 1 < bytes.len() {
                pending.extend_from_slice(&bytes[last_nl + 1..]);
            }
        }
        if !disconnected.get() && line < to && !pending.is_empty() {
            step_fence_line_bytes(&pending, &mut state, &finder);
            line += 1;
            if line % CHECKPOINT_LINES == 0 {
                emit(line, state);
            }
        }
    }
    if disconnected.get() {
        return;
    }
    if !batch.is_empty() {
        let _ = tx.send(ScanBatch::Points(batch));
    }
    let _ = tx.send(ScanBatch::Done {
        scanned: to,
        cursor: state,
    });
}

#[inline]
fn step_fence_line_bytes(
    line_bytes: &[u8],
    state: &mut CodeScanState,
    finder: &memchr::memmem::Finder<'_>,
) {
    if finder.find(line_bytes).is_none() {
        return;
    }
    let Ok(line_str) = std::str::from_utf8(line_bytes) else {
        return;
    };
    if line_str.trim().starts_with("```") {
        if state.in_code_block {
            state.in_code_block = false;
            state.block_id += 1;
        } else {
            state.in_code_block = true;
        }
    }
}

#[inline]
fn advance_lines_with_checkpoints(
    line: &mut usize,
    nls: usize,
    state: CodeScanState,
    emit: &mut impl FnMut(usize, CodeScanState),
) {
    if nls == 0 {
        return;
    }
    let new_line = *line + nls;
    let mut next_cp = ((*line / CHECKPOINT_LINES) + 1) * CHECKPOINT_LINES;
    while next_cp <= new_line {
        emit(next_cp, state);
        next_cp += CHECKPOINT_LINES;
    }
    *line = new_line;
}

/// Scans a byte slice guaranteed to end with `b'\n'`, skipping all lines that
/// do not contain `b"```"` via SIMD newline counting.
fn scan_complete_lines_bytes(
    bytes: &[u8],
    finder: &memchr::memmem::Finder<'_>,
    line: &mut usize,
    state: &mut CodeScanState,
    emit: &mut impl FnMut(usize, CodeScanState),
) {
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel) = finder.find(&bytes[pos..]) else {
            let nls = memchr::memchr_iter(b'\n', &bytes[pos..]).count();
            advance_lines_with_checkpoints(line, nls, *state, emit);
            break;
        };
        let hit = pos + rel;
        let line_start = memchr::memrchr(b'\n', &bytes[pos..hit]).map_or(pos, |i| pos + i + 1);
        if line_start > pos {
            let nls_before = memchr::memchr_iter(b'\n', &bytes[pos..line_start]).count();
            advance_lines_with_checkpoints(line, nls_before, *state, emit);
        }
        let line_end = memchr::memchr(b'\n', &bytes[hit..]).map_or(bytes.len(), |i| hit + i);
        step_fence_line_bytes(&bytes[line_start..line_end], state, finder);
        *line += 1;
        if *line % CHECKPOINT_LINES == 0 {
            emit(*line, *state);
        }
        pos = (line_end + 1).min(bytes.len());
    }
}

/// Body line counts of code blocks, cached by document revision.
///
/// A block header shows how many lines the block holds, and the body can be as
/// long as the document, so the walk runs once per block per revision instead
/// of once per frame.
#[derive(Debug, Clone, Default)]
pub struct CodeLineCounts {
    rev: u64,
    /// Body lines of each block, keyed by the scanner's block id.
    counts: std::collections::HashMap<usize, usize>,
}

impl CodeLineCounts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Body lines of the block whose opening fence is `fence_line`.
    pub fn body_lines(
        &mut self,
        rope: &crop::Rope,
        rev: u64,
        block_id: usize,
        fence_line: usize,
    ) -> usize {
        if self.rev != rev {
            self.rev = rev;
            self.counts.clear();
        }
        if let Some(&lines) = self.counts.get(&block_id) {
            return lines;
        }
        let lines = count_body_lines(rope, fence_line);
        self.counts.insert(block_id, lines);
        lines
    }
}

/// Lines between `fence_line` and the block's closing fence.
///
/// Reads whole lines in chunks, so a long block costs one copy of its bytes
/// rather than one rope lookup per line.
fn count_body_lines(rope: &crop::Rope, fence_line: usize) -> usize {
    const CHUNK_LINES: usize = 256;
    let total = rope.line_len();
    let mut line = fence_line + 1;
    let mut lines = 0;
    while line < total {
        let end = (line + CHUNK_LINES).min(total);
        let chunk = rope.line_slice(line..end).to_string();
        match count_until_closing_fence(chunk.lines()) {
            Some(in_chunk) => return lines + in_chunk,
            None => lines += chunk.lines().count(),
        }
        line = end;
    }
    lines
}

/// Body lines of a block, over lines the caller already holds: how many lines
/// come before the closing fence, or `None` if the iterator ends first.
pub fn count_until_closing_fence<'a>(lines: impl Iterator<Item = &'a str>) -> Option<usize> {
    for (before, text) in lines.enumerate() {
        if text.trim().starts_with("```") {
            return Some(before);
        }
    }
    None
}

/// Consume lines `from..to`, reporting the state after each checkpoint line.
///
/// Walks the text with `memchr` instead of building a `Vec<&str>`: this runs on
/// the window-build path, so it must not allocate. Returns the number of lines
/// actually consumed, which is `to - from` unless `to` is past the end of the
/// text.
fn consume(
    scanner: &mut CodeScanner,
    content: &str,
    line_index: &LineIndex,
    from: usize,
    to: usize,
    mut at_checkpoint: impl FnMut(usize, CodeScanState),
) -> usize {
    if to <= from {
        return 0;
    }
    let lines_total = line_index.lines();
    let bytes = content.as_bytes();
    let begin = line_index.start(content, from).min(bytes.len());
    let end = line_index.start(content, to).min(bytes.len());

    let mut cursor = begin;
    let mut line = from;
    let mut newlines = memchr::memchr_iter(b'\n', &bytes[begin..end]);
    while line < to {
        let line_end = match newlines.next() {
            Some(nl) => begin + nl,
            // No more newlines: either the slice stops on a line boundary
            // (nothing left to consume here) or this is the document's last,
            // unterminated line, which still counts as a line.
            None if to < lines_total => break,
            None => bytes.len(),
        };
        scanner.step(&content[cursor..line_end]);
        cursor = line_end + 1;
        line += 1;
        at_checkpoint(line, scanner.state());
    }
    line - from
}

fn consume_slice(
    scanner: &mut CodeScanner,
    slice: &str,
    from: usize,
    to: usize,
    mut at_checkpoint: impl FnMut(usize, CodeScanState),
) -> usize {
    if to <= from || slice.is_empty() {
        return 0;
    }
    let mut line = from;
    let mut cursor = 0;
    for (nl_idx, _) in slice.match_indices('\n') {
        let line_text = &slice[cursor..nl_idx];
        scanner.step(line_text);
        cursor = nl_idx + 1;
        line += 1;
        at_checkpoint(line, scanner.state());
        if line >= to {
            break;
        }
    }
    if line < to && cursor < slice.len() {
        scanner.step(&slice[cursor..]);
        line += 1;
        at_checkpoint(line, scanner.state());
    }
    line - from
}

#[cfg(test)]
mod tests;
