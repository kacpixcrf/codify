use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::thread;
use std::time::Duration;

use egui::load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError};
use ureq::Agent;

use crate::constants::icons::{
    IMAGE_HTTP_ACCEPT_HEADER, IMAGE_HTTP_MAX_BYTES, IMAGE_HTTP_TIMEOUT_SEC,
};
use crate::i18n::en::APP_NAME;

#[derive(Clone)]
struct CachedHttpAsset {
    bytes: Arc<[u8]>,
    mime: Option<String>,
}

type CacheEntry = Poll<Result<CachedHttpAsset, String>>;

#[derive(Default)]
pub struct HttpBytesLoader {
    cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
}

impl HttpBytesLoader {
    pub const ID: &'static str = egui::generate_loader_id!(HttpBytesLoader);
}

fn is_http_uri(uri: &str) -> bool {
    uri.starts_with("https://") || uri.starts_with("http://")
}

fn build_image_agent() -> Agent {
    let timeout = Duration::from_secs(IMAGE_HTTP_TIMEOUT_SEC);
    Agent::config_builder()
        .http_status_as_error(true)
        .timeout_connect(Some(timeout))
        .timeout_global(Some(timeout))
        .user_agent(APP_NAME)
        .build()
        .into()
}

fn fetch_http_asset(uri: &str) -> Result<CachedHttpAsset, String> {
    let agent = build_image_agent();
    let mut response = agent
        .get(uri)
        .header("Accept", IMAGE_HTTP_ACCEPT_HEADER)
        .call()
        .map_err(|err| err.to_string())?;
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response
        .body_mut()
        .with_config()
        .limit(IMAGE_HTTP_MAX_BYTES)
        .read_to_vec()
        .map_err(|err| err.to_string())?;
    Ok(CachedHttpAsset {
        bytes: Arc::from(body),
        mime,
    })
}

fn lock_cache(
    cache: &Mutex<HashMap<String, CacheEntry>>,
) -> std::sync::MutexGuard<'_, HashMap<String, CacheEntry>> {
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl BytesLoader for HttpBytesLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !is_http_uri(uri) {
            return Err(LoadError::NotSupported);
        }

        let existing = lock_cache(&self.cache).get(uri).cloned();
        if let Some(entry) = existing {
            return match entry {
                Poll::Ready(Ok(asset)) => Ok(BytesPoll::Ready {
                    size: None,
                    bytes: Bytes::Shared(asset.bytes),
                    mime: asset.mime,
                }),
                Poll::Ready(Err(err)) => Err(LoadError::Loading(err)),
                Poll::Pending => Ok(BytesPoll::Pending { size: None }),
            };
        }

        lock_cache(&self.cache).insert(uri.to_owned(), Poll::Pending);

        let ctx_clone = ctx.clone();
        let cache_clone = Arc::clone(&self.cache);
        let uri_owned = uri.to_owned();
        if let Err(err) = thread::Builder::new()
            .name("codify-http-image".to_owned())
            .spawn(move || {
                let result = fetch_http_asset(&uri_owned);
                let should_repaint = {
                    let mut cache = lock_cache(&cache_clone);
                    if let Some(slot) = cache.get_mut(&uri_owned) {
                        *slot = Poll::Ready(result);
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
            lock_cache(&self.cache).remove(uri);
            return Err(LoadError::Loading(err.to_string()));
        }

        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        lock_cache(&self.cache).remove(uri);
    }

    fn forget_all(&self) {
        lock_cache(&self.cache).clear();
    }

    fn byte_size(&self) -> usize {
        lock_cache(&self.cache)
            .values()
            .map(|entry| match entry {
                Poll::Ready(Ok(asset)) => {
                    asset.bytes.len() + asset.mime.as_ref().map_or(0, String::len)
                }
                Poll::Ready(Err(err)) => err.len(),
                Poll::Pending => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        lock_cache(&self.cache).values().any(Poll::is_pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_http_and_https_uris() {
        assert!(is_http_uri("https://img.shields.io/badge/Rust-000000"));
        assert!(is_http_uri("http://example.com/image.png"));
        assert!(!is_http_uri("file:///tmp/image.png"));
        assert!(!is_http_uri("bytes://codify/app/logo.svg"));
        assert!(!is_http_uri("data:image/png;base64,AAAA"));
    }
}
