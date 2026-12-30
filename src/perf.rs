use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

/// Smoothed live frame rate for the status bar (hundredths of FPS).
/// Starts at 60 so the label is sane before the first continuous frames.
static LIVE_FPS_X100: AtomicU32 = AtomicU32::new(6000);
static LIVE_LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);

/// Records the start of a rendered frame for the live FPS readout. Gaps over
/// 250 ms are idle periods (caret blink / no work) and do not drag the value
/// down; only continuous frame cadence (scrolling, typing, animations) moves it.
pub fn record_frame(now: Instant) {
    if let Ok(mut last) = LIVE_LAST_FRAME.lock() {
        if let Some(prev) = *last {
            let ms = now.duration_since(prev).as_secs_f32() * 1000.0;
            if ms > 0.5 && ms < 250.0 {
                let inst = 1000.0 / ms;
                let prev_fps = LIVE_FPS_X100.load(Relaxed) as f32 / 100.0;
                let next = prev_fps + (inst - prev_fps) * 0.18;
                LIVE_FPS_X100.store((next * 100.0).round().max(100.0) as u32, Relaxed);
            }
        }
        *last = Some(now);
    }
}

/// Rounded live FPS for the status bar.
pub fn live_fps() -> u32 {
    (LIVE_FPS_X100.load(Relaxed) + 50) / 100
}

#[derive(Default)]
pub struct PerfCounters {
    pub parse_calls: AtomicU64,
    pub span_rebuilds: AtomicU64,
    pub blocks_invalidated: AtomicU64,
    pub shape_calls: AtomicU64,
    pub shape_cache_hits: AtomicU64,
    pub layout_cache_hit: AtomicU64,
    pub layout_cache_miss: AtomicU64,
    pub notify_calls: AtomicU64,
    pub render_frame_count: AtomicU64,
}

pub static PERF: PerfCounters = PerfCounters {
    parse_calls: AtomicU64::new(0),
    span_rebuilds: AtomicU64::new(0),
    blocks_invalidated: AtomicU64::new(0),
    shape_calls: AtomicU64::new(0),
    shape_cache_hits: AtomicU64::new(0),
    layout_cache_hit: AtomicU64::new(0),
    layout_cache_miss: AtomicU64::new(0),
    notify_calls: AtomicU64::new(0),
    render_frame_count: AtomicU64::new(0),
};

impl PerfCounters {
    pub fn snapshot_and_reset(&self) -> [u64; 8] {
        [
            self.parse_calls.swap(0, Relaxed),
            self.span_rebuilds.swap(0, Relaxed),
            self.blocks_invalidated.swap(0, Relaxed),
            self.shape_calls.swap(0, Relaxed),
            self.shape_cache_hits.swap(0, Relaxed),
            self.layout_cache_hit.swap(0, Relaxed),
            self.layout_cache_miss.swap(0, Relaxed),
            self.notify_calls.swap(0, Relaxed),
        ]
    }

    pub fn reset(&self) {
        let _ = self.snapshot_and_reset();
    }

    pub fn log_snapshot(&self, tag: &str, elapsed: std::time::Duration) {
        if !*PERF_LOG_ENABLED { return; }
        let dt = delta_time_str();
        let c = self.snapshot_and_reset();
        eprintln!(
            "[+{dt}] [{tag}] elapsed={:?} parse={} spans={} inval={} shape={} shape_hits={} lay_hit={} lay_miss={} notify={}",
            elapsed, c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]
        );
    }

    pub fn log_key_navigation(
        &self,
        key: &str,
        elapsed: std::time::Duration,
        v_row: usize,
        v_col: usize,
        line: usize,
        col: usize,
        offset: usize,
    ) {
        if !*PERF_LOG_ENABLED { return; }
        let dt = delta_time_str();
        let c = self.snapshot_and_reset();
        eprintln!(
            "[+{dt}] [caret_key:{key}] caret_visual=(row:{v_row}, col:{v_col}) doc=(line:{line}, col:{col}, off:{offset}) elapsed={:?} shape={} notify={}",
            elapsed, c[3], c[7]
        );
    }

    pub fn log_render_frame(
        &self,
        active_v_row: usize,
        active_v_col: usize,
        caret_x: f32,
        visible_start: usize,
        visible_end: usize,
        total_rows: usize,
        elapsed: std::time::Duration,
    ) {
        if !*PERF_LOG_ENABLED { return; }
        let dt = delta_time_str();
        let frame_id = self.render_frame_count.fetch_add(1, Relaxed) + 1;
        let is_visible = active_v_row >= visible_start && active_v_row < visible_end;
        eprintln!(
            "[+{dt}] [caret_render #{frame_id}] caret_visual=(row:{active_v_row}, col:{active_v_col}, x:{caret_x:.1}px) visible_rows={visible_start}..{visible_end}/{total_rows} in_view={is_visible} frame_time={:?}",
            elapsed
        );
    }
}

pub static PERF_LOG_ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    cfg!(debug_assertions) || std::env::var_os("VIBECODIUM_PERF").is_some()
});

/// Per-region render counters for redraw audits (`VIBECODIUM_REDRAW_TRACE=1`).
pub static REDRAW_TRACE_ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    std::env::var_os("VIBECODIUM_REDRAW_TRACE").is_some()
});

#[derive(Default)]
pub struct RedrawCounters {
    pub root_view: AtomicU64,
    pub app_view: AtomicU64,
    pub sidebar_tree: AtomicU64,
    pub workspace_node: AtomicU64,
    pub central_editor: AtomicU64,
    pub properties_panel: AtomicU64,
    pub right_sidebar: AtomicU64,
    pub status_bar: AtomicU64,
    pub sync_indicator: AtomicU64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RedrawSnapshot {
    pub root_view: u64,
    pub app_view: u64,
    pub sidebar_tree: u64,
    pub workspace_node: u64,
    pub central_editor: u64,
    pub properties_panel: u64,
    pub right_sidebar: u64,
    pub status_bar: u64,
    pub sync_indicator: u64,
}

pub static REDRAW: RedrawCounters = RedrawCounters {
    root_view: AtomicU64::new(0),
    app_view: AtomicU64::new(0),
    sidebar_tree: AtomicU64::new(0),
    workspace_node: AtomicU64::new(0),
    central_editor: AtomicU64::new(0),
    properties_panel: AtomicU64::new(0),
    right_sidebar: AtomicU64::new(0),
    status_bar: AtomicU64::new(0),
    sync_indicator: AtomicU64::new(0),
};

impl RedrawCounters {
    #[inline]
    pub fn record(counter: &AtomicU64) {
        counter.fetch_add(1, Relaxed);
    }

    pub fn snapshot_and_reset(&self) -> RedrawSnapshot {
        RedrawSnapshot {
            root_view: self.root_view.swap(0, Relaxed),
            app_view: self.app_view.swap(0, Relaxed),
            sidebar_tree: self.sidebar_tree.swap(0, Relaxed),
            workspace_node: self.workspace_node.swap(0, Relaxed),
            central_editor: self.central_editor.swap(0, Relaxed),
            properties_panel: self.properties_panel.swap(0, Relaxed),
            right_sidebar: self.right_sidebar.swap(0, Relaxed),
            status_bar: self.status_bar.swap(0, Relaxed),
            sync_indicator: self.sync_indicator.swap(0, Relaxed),
        }
    }

    pub fn maybe_log_tick(&self) {
        if !*REDRAW_TRACE_ENABLED {
            return;
        }
        static LAST: std::sync::OnceLock<Mutex<Instant>> = std::sync::OnceLock::new();
        let mutex = LAST.get_or_init(|| Mutex::new(Instant::now()));
        if let Ok(mut last) = mutex.try_lock() {
            if last.elapsed() >= std::time::Duration::from_secs(1) {
                let elapsed = last.elapsed();
                *last = Instant::now();
                let s = self.snapshot_and_reset();
                eprintln!(
                    "[redraw_trace] {:?} root={} app={} sidebar={} ws={} editor={} props={} right_sb={} status={} sync={}",
                    elapsed,
                    s.root_view,
                    s.app_view,
                    s.sidebar_tree,
                    s.workspace_node,
                    s.central_editor,
                    s.properties_panel,
                    s.right_sidebar,
                    s.status_bar,
                    s.sync_indicator,
                );
            }
        }
    }
}

/// Per-phase trace of editor window rebuilds (checkpoint scan, slice copy,
/// table scan, visual-row build) and scrollbar drag events. Gated separately
/// because a scrollbar drag emits one event per pointer move.
pub static WINDOW_TRACE_ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    std::env::var_os("VIBECODIUM_PERF_WINDOW").is_some()
});

/// Whether a window rebuild should be logged: always in the detailed trace,
/// otherwise only when it takes longer than one 60 Hz frame (so debug builds
/// surface freezes without spamming every ordinary rebuild).
pub fn log_window_rebuild(elapsed: std::time::Duration) -> bool {
    *WINDOW_TRACE_ENABLED
        || (*PERF_LOG_ENABLED && elapsed >= std::time::Duration::from_millis(16))
}

pub static LAST_LOG_INSTANT: std::sync::OnceLock<std::sync::Mutex<std::time::Instant>> = std::sync::OnceLock::new();

/// Coalesces freed heap blocks and trims uncommitted pages from the Windows
/// working set after heavy temporary structures (e.g. a large graph) are
/// dropped, so Task Manager reflects the reclaimed RAM right away.
pub(crate) fn trim_process_memory() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::Memory::{
            GetProcessHeap, HeapCompact, SetProcessWorkingSetSizeEx,
        };
        const CURRENT_PROCESS: HANDLE = -1isize as HANDLE;
        HeapCompact(GetProcessHeap(), 0);
        SetProcessWorkingSetSizeEx(CURRENT_PROCESS, usize::MAX, usize::MAX, 0);
    }
}

fn delta_time_str() -> String {
    let mutex = LAST_LOG_INSTANT.get_or_init(|| std::sync::Mutex::new(std::time::Instant::now()));
    let mut guard = mutex.lock().unwrap();
    let now = std::time::Instant::now();
    let elapsed = now.duration_since(*guard);
    *guard = now;
    if elapsed.as_millis() >= 1000 {
        format!("{:.2}s", elapsed.as_secs_f32())
    } else {
        format!("{:.1}ms", elapsed.as_secs_f32() * 1000.0)
    }
}

pub fn generate_test_doc(lines: usize) -> String {
    let mut s = String::new();
    for i in 0..lines {
        match i % 5 {
            0 => s.push_str(&format!("# Заголовок {i}\n\n")),
            1 => s.push_str("Текст с **жирным**, *курсивом* и [ссылкой](https://example.com).\n\n"),
            2 => s.push_str("- пункт списка\n- ещё пункт\n\n"),
            3 => s.push_str("```rust\nfn main() {}\n```\n\n"),
            _ => s.push_str("Обычный абзац без разметки.\n\n"),
        }
    }
    s
}

#[cfg(test)]
mod tests;
