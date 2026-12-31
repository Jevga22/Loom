#![forbid(unsafe_code)]
mod budget;
#[cfg(any(feature = "desktop", test))]
mod glass;
#[cfg(feature = "desktop")]
mod gradient;
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
extern crate loom_bridge as _;
#[cfg(all(feature = "desktop", feature = "capture"))]
pub fn surface_lifecycle() -> bool {
    desktop::surface_lifecycle()
}

#[cfg(feature = "desktop")]
pub use desktop::runtime_render;

#[cfg(feature = "desktop")]
pub use desktop::program;
