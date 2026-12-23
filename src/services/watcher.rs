use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::constants::filesystem::WATCHER_DEBOUNCE_MS;
use crate::models::workspace_search::WatcherEvent;
use crate::services::workspace_search::should_ignore_path;

pub struct WorkspaceWatcher {
    watched_root: Option<String>,
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    _watcher: Option<RecommendedWatcher>,
}

impl Default for WorkspaceWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceWatcher {
    pub fn new() -> Self {
        Self {
            watched_root: None,
            stop_flag: None,
            worker: None,
            _watcher: None,
        }
    }

    pub fn watched_root(&self) -> Option<&str> {
        self.watched_root.as_deref()
    }

    pub fn watch(&mut self, root_path: Option<&str>, tx: Sender<WatcherEvent>, ctx: egui::Context) {
        if self.watched_root.as_deref() == root_path {
            return;
        }
        self.stop();

        let Some(root) = root_path else {
            return;
        };
        let root_buf = PathBuf::from(root);
        if !root_buf.is_dir() {
            return;
        }

        let (raw_tx, raw_rx) = mpsc::channel::<notify::Result<Event>>();
        let watcher_result = notify::recommended_watcher(move |res| {
            let _ = raw_tx.send(res);
        });
        let mut watcher = match watcher_result {
            Ok(w) => w,
            Err(err) => {
                let _ = tx.send(WatcherEvent::Error(err.to_string()));
                ctx.request_repaint();
                return;
            }
        };
        if let Err(err) = watcher.watch(&root_buf, RecursiveMode::Recursive) {
            let _ = tx.send(WatcherEvent::Error(err.to_string()));
            ctx.request_repaint();
            return;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_flag);
        let root_for_thread = root_buf.clone();
        let worker = thread::spawn(move || {
            run_debounce_loop(root_for_thread, raw_rx, tx, ctx, worker_stop);
        });

        self.watched_root = Some(root.to_owned());
        self.stop_flag = Some(stop_flag);
        self.worker = Some(worker);
        self._watcher = Some(watcher);
    }

    pub fn stop(&mut self) {
        self.watched_root = None;
        self._watcher = None;
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for WorkspaceWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_debounce_loop(
    root: PathBuf,
    raw_rx: mpsc::Receiver<notify::Result<Event>>,
    tx: Sender<WatcherEvent>,
    ctx: egui::Context,
    stop: Arc<AtomicBool>,
) {
    let debounce = Duration::from_millis(WATCHER_DEBOUNCE_MS);
    let mut tree_dirty = false;
    let mut changed_files = BTreeSet::<String>::new();
    let mut removed_files = BTreeSet::<String>::new();
    let mut has_pending = false;

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let timeout = if has_pending {
            debounce
        } else {
            Duration::from_millis(WATCHER_DEBOUNCE_MS)
        };
        match raw_rx.recv_timeout(timeout) {
            Ok(Ok(event)) => {
                if classify_event(
                    &root,
                    &event,
                    &mut tree_dirty,
                    &mut changed_files,
                    &mut removed_files,
                ) {
                    has_pending = true;
                }
            }
            Ok(Err(err)) => {
                let _ = tx.send(WatcherEvent::Error(err.to_string()));
                ctx.request_repaint();
            }
            Err(RecvTimeoutError::Timeout) => {
                if !has_pending {
                    continue;
                }
                let mut sent_any = false;
                if tree_dirty {
                    let _ = tx.send(WatcherEvent::TreeChanged);
                    tree_dirty = false;
                    sent_any = true;
                }
                for path in std::mem::take(&mut changed_files) {
                    if !removed_files.contains(&path) {
                        let _ = tx.send(WatcherEvent::FileChanged(path));
                        sent_any = true;
                    }
                }
                for path in std::mem::take(&mut removed_files) {
                    let _ = tx.send(WatcherEvent::FileRemoved(path));
                    sent_any = true;
                }
                has_pending = false;
                if sent_any {
                    ctx.request_repaint();
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn classify_event(
    root: &Path,
    event: &Event,
    tree_dirty: &mut bool,
    changed_files: &mut BTreeSet<String>,
    removed_files: &mut BTreeSet<String>,
) -> bool {
    let mut relevant = false;
    let is_tree_kind = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(notify::event::ModifyKind::Name(_))
    );
    let is_remove_kind = matches!(event.kind, EventKind::Remove(_));
    let is_rename_kind = matches!(event.kind, EventKind::Modify(notify::event::ModifyKind::Name(_)));
    let is_modify_kind = matches!(
        event.kind,
        EventKind::Create(_)
            | EventKind::Modify(notify::event::ModifyKind::Data(_))
            | EventKind::Modify(notify::event::ModifyKind::Any)
            | EventKind::Modify(notify::event::ModifyKind::Name(_))
    );

    for path in &event.paths {
        if should_ignore_path(root, path) {
            continue;
        }
        relevant = true;
        if is_tree_kind {
            *tree_dirty = true;
        }
        let path_str = path.to_string_lossy().into_owned();
        if is_remove_kind {
            removed_files.insert(path_str);
        } else if is_rename_kind {
            if path.exists() {
                removed_files.remove(&path_str);
                changed_files.insert(path_str);
            } else {
                removed_files.insert(path_str);
            }
        } else if is_modify_kind {
            removed_files.remove(&path_str);
            changed_files.insert(path_str);
        }
    }
    relevant
}
