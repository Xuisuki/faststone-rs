use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Instant, UNIX_EPOCH};

use crossbeam_channel::bounded;
use faststone_codecs::{decode_bytes, encode_image, is_supported_input_extension};
use image::GenericImageView;

use crate::checkpoint::CheckpointStore;
use crate::config::{BatchConfig, RenameConfig};
use crate::memory::MemoryBudget;
use crate::transforms::apply_pipeline;

#[derive(Debug, Clone)]
pub struct BatchTaskItem {
    pub path: PathBuf,
    pub relative_parent: PathBuf,
    pub sequence_index: u64,
}

#[derive(Debug, Clone)]
pub struct FileErrorEntry {
    pub path: PathBuf,
    pub error: String,
}

pub struct BatchControl {
    paused: AtomicBool,
    cancelled: AtomicBool,
    pause_lock: Mutex<()>,
    pause_cvar: Condvar,
}

impl BatchControl {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            paused: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            pause_lock: Mutex::new(()),
            pause_cvar: Condvar::new(),
        })
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
        self.pause_cvar.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
        self.pause_cvar.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn wait_if_paused(&self) -> bool {
        if self.cancelled.load(Ordering::Relaxed) {
            return false;
        }
        if !self.paused.load(Ordering::Relaxed) {
            return true;
        }
        let mut guard = self.pause_lock.lock().unwrap();
        while self.paused.load(Ordering::Relaxed) && !self.cancelled.load(Ordering::Relaxed) {
            guard = self.pause_cvar.wait(guard).unwrap();
        }
        !self.cancelled.load(Ordering::Relaxed)
    }
}

pub struct BatchMetrics {
    pub discovered: AtomicU64,
    pub processed: AtomicU64,
    pub succeeded: AtomicU64,
    pub skipped: AtomicU64,
    pub failed: AtomicU64,
    pub bytes_in: AtomicU64,
    pub bytes_out: AtomicU64,
    pub active_workers: AtomicUsize,
    pub finished: AtomicBool,
    pub started_at: Instant,
    pub ram_budget: Arc<MemoryBudget>,
    pub errors: Mutex<Vec<FileErrorEntry>>,
}

#[derive(Debug, Clone)]
pub struct BatchSnapshot {
    pub discovered: u64,
    pub processed: u64,
    pub succeeded: u64,
    pub skipped: u64,
    pub failed: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub active_workers: usize,
    pub ram_used_bytes: usize,
    pub ram_max_bytes: usize,
    pub elapsed_secs: f64,
    pub finished: bool,
    pub recent_errors: Vec<FileErrorEntry>,
}

impl BatchMetrics {
    pub fn new(ram_budget: Arc<MemoryBudget>) -> Arc<Self> {
        Arc::new(Self {
            discovered: AtomicU64::new(0),
            processed: AtomicU64::new(0),
            succeeded: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            failed: AtomicU64::new(0),
            bytes_in: AtomicU64::new(0),
            bytes_out: AtomicU64::new(0),
            active_workers: AtomicUsize::new(0),
            finished: AtomicBool::new(false),
            started_at: Instant::now(),
            ram_budget,
            errors: Mutex::new(Vec::new()),
        })
    }

    pub fn snapshot(&self) -> BatchSnapshot {
        let errs = self.errors.lock().unwrap();
        let recent = if errs.len() > 50 {
            errs[errs.len() - 50..].to_vec()
        } else {
            errs.clone()
        };
        BatchSnapshot {
            discovered: self.discovered.load(Ordering::Relaxed),
            processed: self.processed.load(Ordering::Relaxed),
            succeeded: self.succeeded.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            bytes_in: self.bytes_in.load(Ordering::Relaxed),
            bytes_out: self.bytes_out.load(Ordering::Relaxed),
            active_workers: self.active_workers.load(Ordering::Relaxed),
            ram_used_bytes: self.ram_budget.current_bytes(),
            ram_max_bytes: self.ram_budget.max_bytes(),
            elapsed_secs: self.started_at.elapsed().as_secs_f64().max(0.001),
            finished: self.finished.load(Ordering::Relaxed),
            recent_errors: recent,
        }
    }

    fn record_error(&self, path: PathBuf, error: String) {
        let mut errs = self.errors.lock().unwrap();
        if errs.len() < 5_000 {
            errs.push(FileErrorEntry { path, error });
        }
    }
}

pub fn format_output_filename(
    src_path: &Path,
    rename: &RenameConfig,
    seq_index: u64,
    out_w: u32,
    out_h: u32,
    ext: &str,
) -> String {
    let orig_stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");

    let mut stem = if rename.enabled {
        let num = rename.start_number + seq_index;
        let date = chrono::Local::now().format("%Y%m%d").to_string();
        let mut s = rename.template.clone();
        s = s.replace("{name}", orig_stem);
        s = s.replace("{date}", &date);
        s = s.replace("{w}", &out_w.to_string());
        s = s.replace("{h}", &out_h.to_string());
        s = s.replace("{num:05}", &format!("{num:05}"));
        s = s.replace("{num:04}", &format!("{num:04}"));
        s = s.replace("{num:03}", &format!("{num:03}"));
        s = s.replace("{num}", &num.to_string());
        s
    } else {
        orig_stem.to_string()
    };

    if rename.enabled && !rename.search.is_empty() {
        stem = stem.replace(&rename.search, &rename.replace);
    }

    format!("{stem}.{ext}")
}

/// Discover supported image files across any mix of files and folders.
pub fn collect_input_files(inputs: &[PathBuf]) -> Vec<BatchTaskItem> {
    let mut items = Vec::new();
    let mut seq = 0u64;
    for input in inputs {
        if input.is_file() {
            if is_supported_file(input) {
                items.push(BatchTaskItem {
                    path: input.clone(),
                    relative_parent: PathBuf::new(),
                    sequence_index: seq,
                });
                seq += 1;
            }
        } else if input.is_dir() {
            for entry in jwalk::WalkDir::new(input).into_iter().flatten() {
                if entry.file_type().is_file() {
                    let p = entry.path();
                    if is_supported_file(&p) {
                        let rel_parent = p
                            .strip_prefix(input)
                            .ok()
                            .and_then(|r| r.parent())
                            .map(Path::to_path_buf)
                            .unwrap_or_default();
                        items.push(BatchTaskItem {
                            path: p,
                            relative_parent: rel_parent,
                            sequence_index: seq,
                        });
                        seq += 1;
                    }
                }
            }
        }
    }
    items
}

fn is_supported_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(is_supported_input_extension)
        .unwrap_or(false)
}

/// Run a streaming, backpressured, memory-bounded batch compression job.
/// Designed to handle hundreds of thousands of images without exhausting RAM or starving the OS.
pub fn run_batch_streaming(
    inputs: Vec<PathBuf>,
    config: BatchConfig,
    control: Arc<BatchControl>,
    metrics: Arc<BatchMetrics>,
) -> anyhow::Result<BatchSnapshot> {
    std::fs::create_dir_all(&config.output_dir)?;

    let workers = config.effective_workers();
    let preset_hash = config.preset_fingerprint();
    let checkpoint = match &config.checkpoint_db {
        Some(path) => Some(Arc::new(CheckpointStore::open(path)?)),
        None => None,
    };

    let (tx, rx) = bounded::<BatchTaskItem>(workers * 4);
    let ctrl_scan = Arc::clone(&control);
    let metrics_scan = Arc::clone(&metrics);

    // Stage 1: Streaming directory walker with bounded channel backpressure
    let scanner_handle = std::thread::spawn(move || {
        let mut seq = 0u64;
        'outer: for input in inputs {
            if ctrl_scan.is_cancelled() {
                break;
            }
            if input.is_file() {
                if is_supported_file(&input) {
                    metrics_scan.discovered.fetch_add(1, Ordering::Relaxed);
                    let item = BatchTaskItem {
                        path: input,
                        relative_parent: PathBuf::new(),
                        sequence_index: seq,
                    };
                    seq += 1;
                    if tx.send(item).is_err() {
                        break;
                    }
                }
            } else if input.is_dir() {
                for entry in jwalk::WalkDir::new(&input).into_iter().flatten() {
                    if ctrl_scan.is_cancelled() {
                        break 'outer;
                    }
                    if entry.file_type().is_file() {
                        let p = entry.path();
                        if is_supported_file(&p) {
                            let rel_parent = p
                                .strip_prefix(&input)
                                .ok()
                                .and_then(|r| r.parent())
                                .map(Path::to_path_buf)
                                .unwrap_or_default();
                            metrics_scan.discovered.fetch_add(1, Ordering::Relaxed);
                            let item = BatchTaskItem {
                                path: p,
                                relative_parent: rel_parent,
                                sequence_index: seq,
                            };
                            seq += 1;
                            if tx.send(item).is_err() {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
    });

    // Stage 2: Dedicated worker pool (leaves system cores free per config)
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let rx_w = rx.clone();
        let cfg_w = config.clone();
        let ctrl_w = Arc::clone(&control);
        let met_w = Arc::clone(&metrics);
        let ckpt_w = checkpoint.clone();
        let phash = preset_hash.clone();

        handles.push(std::thread::spawn(move || {
            while let Ok(item) = rx_w.recv() {
                if !ctrl_w.wait_if_paused() {
                    break;
                }
                met_w.active_workers.fetch_add(1, Ordering::Relaxed);
                let res = process_single_file(&item, &cfg_w, &met_w, ckpt_w.as_deref(), &phash);
                met_w.active_workers.fetch_sub(1, Ordering::Relaxed);
                met_w.processed.fetch_add(1, Ordering::Relaxed);

                match res {
                    Ok(FileOutcome::Succeeded { in_bytes, out_bytes }) => {
                        met_w.succeeded.fetch_add(1, Ordering::Relaxed);
                        met_w.bytes_in.fetch_add(in_bytes, Ordering::Relaxed);
                        met_w.bytes_out.fetch_add(out_bytes, Ordering::Relaxed);
                    }
                    Ok(FileOutcome::Skipped { in_bytes }) => {
                        met_w.skipped.fetch_add(1, Ordering::Relaxed);
                        met_w.bytes_in.fetch_add(in_bytes, Ordering::Relaxed);
                        met_w.bytes_out.fetch_add(in_bytes, Ordering::Relaxed);
                    }
                    Err(e) => {
                        met_w.failed.fetch_add(1, Ordering::Relaxed);
                        met_w.record_error(item.path, e.to_string());
                    }
                }
            }
        }));
    }

    drop(rx);
    let _ = scanner_handle.join();
    for h in handles {
        let _ = h.join();
    }

    metrics.finished.store(true, Ordering::SeqCst);
    Ok(metrics.snapshot())
}

enum FileOutcome {
    Succeeded { in_bytes: u64, out_bytes: u64 },
    Skipped { in_bytes: u64 },
}

fn process_single_file(
    item: &BatchTaskItem,
    cfg: &BatchConfig,
    metrics: &BatchMetrics,
    checkpoint: Option<&CheckpointStore>,
    preset_hash: &str,
) -> anyhow::Result<FileOutcome> {
    let fs_meta = std::fs::metadata(&item.path)?;
    let in_bytes = fs_meta.len();
    let mtime_secs = fs_meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let ckpt_key = checkpoint.map(|_| {
        CheckpointStore::file_key(&item.path, in_bytes, mtime_secs, preset_hash)
    });

    if let (Some(store), Some(key)) = (checkpoint, ckpt_key.as_deref()) {
        if store.is_completed(key) {
            return Ok(FileOutcome::Skipped { in_bytes });
        }
    }

    // Fast lossless Batch Rename path (1-to-1 with FastStone Photo Resizer Batch Rename tab)
    if cfg.rename_only {
        let orig_ext = item
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        let (w, h) = if cfg.rename.template.contains("{w}") || cfg.rename.template.contains("{h}") {
            image::image_dimensions(&item.path).unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        let file_name =
            format_output_filename(&item.path, &cfg.rename, item.sequence_index, w, h, orig_ext);
        let out_dir =
            if cfg.preserve_folder_structure && !item.relative_parent.as_os_str().is_empty() {
                cfg.output_dir.join(&item.relative_parent)
            } else {
                cfg.output_dir.clone()
            };
        std::fs::create_dir_all(&out_dir)?;
        let out_path = out_dir.join(&file_name);
        if !cfg.overwrite_existing && out_path.exists() {
            return Ok(FileOutcome::Skipped { in_bytes });
        }
        let tmp_path = out_dir.join(format!(".{file_name}.fsrs_tmp"));
        std::fs::copy(&item.path, &tmp_path)?;
        std::fs::rename(&tmp_path, &out_path)?;
        if let (Some(store), Some(key)) = (checkpoint, ckpt_key.as_deref()) {
            let _ = store.mark_completed(key, in_bytes);
        }
        return Ok(FileOutcome::Succeeded {
            in_bytes,
            out_bytes: in_bytes,
        });
    }

    // Reserve RAM permit before decoding uncompressed raster (estimate ~6x compressed size, min 4MB)
    let estimated_ram = ((in_bytes as usize).saturating_mul(6)).max(4 * 1024 * 1024);
    let _permit = metrics.ram_budget.acquire(estimated_ram);

    let raw_bytes = std::fs::read(&item.path)?;
    let ext = item.path.extension().and_then(|e| e.to_str());
    let decoded = decode_bytes(&raw_bytes, ext)?;

    let transformed = apply_pipeline(&decoded, cfg)?;
    let (out_w, out_h) = transformed.dimensions();

    let out_ext = cfg.encode.format.extension();
    let file_name = format_output_filename(
        &item.path,
        &cfg.rename,
        item.sequence_index,
        out_w,
        out_h,
        out_ext,
    );

    let out_dir = if cfg.preserve_folder_structure && !item.relative_parent.as_os_str().is_empty() {
        cfg.output_dir.join(&item.relative_parent)
    } else {
        cfg.output_dir.clone()
    };
    std::fs::create_dir_all(&out_dir)?;
    let out_path = out_dir.join(&file_name);

    if !cfg.overwrite_existing && out_path.exists() {
        return Ok(FileOutcome::Skipped { in_bytes });
    }

    let encoded = encode_image(&transformed, &cfg.encode, Some(&decoded.metadata))?;

    let final_bytes = if cfg.skip_if_larger
        && encoded.len() as u64 >= in_bytes
        && ext
            .map(|e| e.eq_ignore_ascii_case(out_ext))
            .unwrap_or(false)
    {
        raw_bytes
    } else {
        encoded
    };

    let out_bytes = final_bytes.len() as u64;

    // Atomic write (write temp sibling -> rename)
    let tmp_name = format!(".{file_name}.fsrs_tmp");
    let tmp_path = out_dir.join(tmp_name);
    std::fs::write(&tmp_path, &final_bytes)?;
    std::fs::rename(&tmp_path, &out_path)?;

    if let (Some(store), Some(key)) = (checkpoint, ckpt_key.as_deref()) {
        let _ = store.mark_completed(key, out_bytes);
    }

    Ok(FileOutcome::Succeeded {
        in_bytes,
        out_bytes,
    })
}
