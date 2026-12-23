mod cache;
mod decode;
#[cfg(target_os = "macos")]
mod encode;
mod table;
#[cfg(test)]
pub(crate) mod tests;

use gpui::BackdropEffect;
use std::cell::RefCell;

thread_local! {
    static CACHE: RefCell<cache::Cache> = RefCell::default();
}

#[cfg(feature = "desktop")]
pub fn reset() {
    CACHE.set(cache::Cache::default());
}

pub fn decode(bytes: &[u8]) -> Option<BackdropEffect> {
    CACHE.with_borrow_mut(|cache| decode::decode(bytes, cache))
}

pub fn reset() {
    CACHE.with_borrow_mut(|cache| *cache = cache::Cache::default());
}

#[cfg(test)]
pub(crate) fn cached_totals() -> (usize, u64) {
    CACHE.with_borrow(cache::Cache::totals)
}
