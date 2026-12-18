use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use crossbeam_channel::{bounded, Receiver, Sender};
use faststone_codecs::{apply_exif_orientation, decode_file, encode_image, EncodeSettings, OutputFormat};
use faststone_pipeline::{apply_resize_simd, ResampleFilter, ResizeConfig, ResizeMode};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

const THUMB_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("thumbs_v1");

pub struct ReadyThumb {
    pub path: PathBuf,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Asynchronous multi-threaded thumbnail engine backed by a pure-Rust `redb` disk cache.
/// Keeps the Image Viewer gallery at 60-120 FPS even on folders with 50,000+ high-res photos.
pub struct ThumbnailCache {
    req_tx: Sender<PathBuf>,
    res_rx: Receiver<ReadyThumb>,
    in_flight: HashSet<PathBuf>,
    pub textures: HashMap<PathBuf, egui::TextureHandle>,
}

impl ThumbnailCache {
    pub fn new(thumb_size: u32) -> Self {
        let db_path = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("faststone-rs")
            .join("thumbnails.redb");

        let db = open_cache_db(&db_path).map(|d| Arc::new(Mutex::new(d)));

        let (req_tx, req_rx) = bounded::<PathBuf>(512);
        let (res_tx, res_rx) = bounded::<ReadyThumb>(256);

        let workers = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 6))
            .unwrap_or(2);

        for _ in 0..workers {
            let rx = req_rx.clone();
            let tx = res_tx.clone();
            let db_clone = db.clone();
            std::thread::spawn(move || {
                while let Ok(path) = rx.recv() {
                    if let Some(thumb) = load_or_generate_thumb(&path, thumb_size, db_clone.as_ref()) {
                        let _ = tx.send(thumb);
                    }
                }
            });
        }

        Self {
            req_tx,
            res_rx,
            in_flight: HashSet::new(),
            textures: HashMap::new(),
        }
    }

    pub fn request(&mut self, path: &Path) {
        if self.textures.contains_key(path) || self.in_flight.contains(path) {
            return;
        }
        if self.req_tx.try_send(path.to_path_buf()).is_ok() {
            self.in_flight.insert(path.to_path_buf());
        }
    }

    /// Upload up to `max_per_frame` decoded thumbnails to GPU textures without causing frame drops.
    pub fn poll_upload(&mut self, ctx: &egui::Context, max_per_frame: usize) -> bool {
        let mut uploaded = 0;
        while uploaded < max_per_frame {
            match self.res_rx.try_recv() {
                Ok(ready) => {
                    self.in_flight.remove(&ready.path);
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                        [ready.width, ready.height],
                        &ready.rgba,
                    );
                    let key = format!("thumb::{}", ready.path.display());
                    let handle =
                        ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR);
                    self.textures.insert(ready.path, handle);
                    uploaded += 1;
                }
                Err(_) => break,
            }
        }
        // Evict old GPU textures if cache grows huge
        if self.textures.len() > 2000 {
            self.textures.clear();
        }
        uploaded > 0
    }

    pub fn clear_memory(&mut self) {
        self.textures.clear();
        self.in_flight.clear();
    }
}

fn open_cache_db(path: &Path) -> Option<Database> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let db = Database::create(path).ok()?;
    let txn = db.begin_write().ok()?;
    {
        let _ = txn.open_table(THUMB_TABLE).ok()?;
    }
    txn.commit().ok()?;
    Some(db)
}

fn cache_key(path: &Path, thumb_size: u32) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = blake3::Hasher::new();
    h.update(path.to_string_lossy().as_bytes());
    h.update(&meta.len().to_le_bytes());
    h.update(&mtime.to_le_bytes());
    h.update(&thumb_size.to_le_bytes());
    Some(h.finalize().to_hex().to_string())
}

fn load_or_generate_thumb(
    path: &Path,
    thumb_size: u32,
    db: Option<&Arc<Mutex<Database>>>,
) -> Option<ReadyThumb> {
    let key = cache_key(path, thumb_size)?;

    // 1. Try disk cache
    if let Some(db_arc) = db {
        if let Ok(guard) = db_arc.lock() {
            if let Ok(read_txn) = guard.begin_read() {
                if let Ok(table) = read_txn.open_table(THUMB_TABLE) {
                    if let Ok(Some(val)) = table.get(key.as_str()) {
                        if let Ok(decoded) = faststone_codecs::decode_bytes(val.value(), Some("jpg")) {
                            let rgba = decoded.image.to_rgba8();
                            return Some(ReadyThumb {
                                path: path.to_path_buf(),
                                width: rgba.width() as usize,
                                height: rgba.height() as usize,
                                rgba: rgba.into_raw(),
                            });
                        }
                    }
                }
            }
        }
    }

    // 2. Decode and SIMD-downscale
    let decoded = decode_file(path).ok()?;
    let oriented = apply_exif_orientation(decoded.image, decoded.metadata.orientation);
    let rcfg = ResizeConfig {
        enabled: true,
        mode: ResizeMode::FitBox {
            max_width: thumb_size,
            max_height: thumb_size,
        },
        preserve_aspect: true,
        do_not_enlarge: true,
        filter: ResampleFilter::Bilinear,
    };
    let thumb_img = apply_resize_simd(&oriented, &rcfg).ok()?;

    // 3. Persist compressed JPEG thumbnail into redb
    if let Some(db_arc) = db {
        let enc_cfg = EncodeSettings {
            format: OutputFormat::Jpeg,
            jpeg: faststone_codecs::JpegOptions {
                quality: 75,
                preset: faststone_codecs::JpegPreset::Fastest,
                progressive: false,
                trellis: false,
                optimize_huffman: false,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Ok(bytes) = encode_image(&thumb_img, &enc_cfg, None) {
            if let Ok(guard) = db_arc.lock() {
                if let Ok(write_txn) = guard.begin_write() {
                    if let Ok(mut table) = write_txn.open_table(THUMB_TABLE) {
                        let _ = table.insert(key.as_str(), bytes.as_slice());
                    }
                    let _ = write_txn.commit();
                }
            }
        }
    }

    let rgba = thumb_img.to_rgba8();
    Some(ReadyThumb {
        path: path.to_path_buf(),
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        rgba: rgba.into_raw(),
    })
}
