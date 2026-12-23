use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::Poll;
use std::thread;

use egui::ColorImage;
use egui::load::{BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};

use crate::constants::icons::IMAGE_SVG_SNIFF_BYTES;

const KNOWN_RASTER_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"];

struct SvgCacheEntry {
    last_used: u64,
    state: Poll<Result<Arc<ColorImage>, String>>,
}

struct SvgLoaderState {
    pass_index: u64,
    cache: HashMap<String, HashMap<SizeHint, SvgCacheEntry>>,
}

pub struct MimeSvgImageLoader {
    state: Arc<Mutex<SvgLoaderState>>,
    options: Arc<OnceLock<resvg::usvg::Options<'static>>>,
}

impl Default for MimeSvgImageLoader {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(SvgLoaderState {
                pass_index: 0,
                cache: HashMap::new(),
            })),
            options: Arc::new(OnceLock::new()),
        }
    }
}

impl MimeSvgImageLoader {
    pub const ID: &'static str = egui::generate_loader_id!(MimeSvgImageLoader);
}

fn lock_state(state: &Mutex<SvgLoaderState>) -> std::sync::MutexGuard<'_, SvgLoaderState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn should_defer_to_builtin_loader(uri: &str) -> bool {
    if uri.starts_with("bytes://") || egui::load::has_extension(uri, "svg") {
        return true;
    }
    if uri.starts_with("file://")
        && let Some(ext) = Path::new(uri).extension().and_then(|ext| ext.to_str())
    {
        let lower = ext.to_ascii_lowercase();
        return KNOWN_RASTER_EXTENSIONS.contains(&lower.as_str());
    }
    false
}

fn is_svg_payload(mime: Option<&str>, bytes: &[u8]) -> bool {
    if let Some(raw_mime) = mime {
        let mime_type = raw_mime
            .split_once(';')
            .map_or(raw_mime, |(head, _)| head)
            .trim()
            .to_ascii_lowercase();
        if mime_type.contains("svg") {
            return true;
        }
        let sniffable_mime = matches!(
            mime_type.as_str(),
            "application/octet-stream" | "text/plain" | "text/xml" | "application/xml"
        );
        if !sniffable_mime {
            return false;
        }
    }

    let prefix_len = bytes.len().min(IMAGE_SVG_SNIFF_BYTES);
    let prefix = String::from_utf8_lossy(&bytes[..prefix_len]);
    let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("<svg") || (lower.starts_with("<?xml") && lower.contains("<svg"))
}

fn get_or_init_svg_options<'a>(
    slot: &'a OnceLock<resvg::usvg::Options<'static>>,
) -> &'a resvg::usvg::Options<'static> {
    slot.get_or_init(|| {
        let mut options = resvg::usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        options
    })
}

impl ImageLoader for MimeSvgImageLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        if should_defer_to_builtin_loader(uri) {
            return Err(LoadError::NotSupported);
        }

        let cached_outcome = {
            let mut state = lock_state(&self.state);
            let pass_index = state.pass_index;
            state
                .cache
                .get_mut(uri)
                .and_then(|bucket| bucket.get_mut(&size_hint))
                .map(|entry| {
                    entry.last_used = pass_index;
                    entry.state.clone()
                })
        };

        if let Some(outcome) = cached_outcome {
            return match outcome {
                Poll::Ready(Ok(image)) => Ok(ImagePoll::Ready { image }),
                Poll::Ready(Err(err)) => Err(LoadError::Loading(err)),
                Poll::Pending => Ok(ImagePoll::Pending { size: None }),
            };
        }

        let (bytes, mime) = match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, mime, .. }) => (bytes, mime),
            Ok(BytesPoll::Pending { size }) => return Ok(ImagePoll::Pending { size }),
            Err(err) => return Err(err),
        };

        if !is_svg_payload(mime.as_deref(), &bytes) {
            return Err(LoadError::FormatNotSupported {
                detected_format: mime,
            });
        }

        {
            let mut state = lock_state(&self.state);
            let pass_index = state.pass_index;
            state.cache.entry(uri.to_owned()).or_default().insert(
                size_hint,
                SvgCacheEntry {
                    last_used: pass_index,
                    state: Poll::Pending,
                },
            );
        }

        let ctx_clone = ctx.clone();
        let state_clone = Arc::clone(&self.state);
        let options_clone = Arc::clone(&self.options);
        let uri_owned = uri.to_owned();
        if let Err(err) = thread::Builder::new()
            .name("codify-svg-raster".to_owned())
            .spawn(move || {
                let options = get_or_init_svg_options(&options_clone);
                let result = egui_extras::image::load_svg_bytes_with_size(&bytes, size_hint, options)
                    .map(Arc::new);
                let should_repaint = {
                    let mut state = lock_state(&state_clone);
                    if let Some(entry) = state
                        .cache
                        .get_mut(&uri_owned)
                        .and_then(|bucket| bucket.get_mut(&size_hint))
                    {
                        entry.state = Poll::Ready(result);
                        true
                    } else {
                        false
                    }
                };
                if should_repaint {
                    ctx_clone.request_repaint();
                }
            })
        {
            let mut state = lock_state(&self.state);
            if let Some(bucket) = state.cache.get_mut(uri) {
                bucket.remove(&size_hint);
            }
            return Err(LoadError::Loading(err.to_string()));
        }

        Ok(ImagePoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        lock_state(&self.state).cache.remove(uri);
    }

    fn forget_all(&self) {
        lock_state(&self.state).cache.clear();
    }

    fn byte_size(&self) -> usize {
        lock_state(&self.state)
            .cache
            .values()
            .flat_map(HashMap::values)
            .map(|entry| match &entry.state {
                Poll::Ready(Ok(image)) => size_of_val(image.pixels()),
                Poll::Ready(Err(err)) => err.len(),
                Poll::Pending => 0,
            })
            .sum()
    }

    fn end_pass(&self, pass_index: u64) {
        let mut state = lock_state(&self.state);
        state.pass_index = pass_index;
        state.cache.retain(|_, bucket| {
            if bucket.len() >= 2 {
                bucket.retain(|_, entry| pass_index <= entry.last_used + 1);
            }
            !bucket.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_svg_by_mime_and_content() {
        assert!(is_svg_payload(Some("image/svg+xml"), b""));
        assert!(is_svg_payload(
            Some("image/svg+xml; charset=utf-8"),
            b"ignored"
        ));
        assert!(is_svg_payload(None, b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"));
        assert!(is_svg_payload(
            Some("text/plain"),
            b"<?xml version=\"1.0\"?><svg viewBox=\"0 0 16 16\"></svg>"
        ));
        assert!(!is_svg_payload(Some("image/png"), b"<svg></svg>"));
        assert!(!is_svg_payload(None, b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn defers_builtin_svg_and_local_raster_uris() {
        assert!(should_defer_to_builtin_loader("bytes://codify/app/logo.svg"));
        assert!(should_defer_to_builtin_loader("file:///tmp/icon.svg"));
        assert!(should_defer_to_builtin_loader("file:///tmp/preview.png"));
        assert!(should_defer_to_builtin_loader("file:///tmp/photo.JPG"));
        assert!(!should_defer_to_builtin_loader(
            "https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust"
        ));
    }
}
