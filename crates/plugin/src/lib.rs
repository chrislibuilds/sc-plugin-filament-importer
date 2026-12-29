//! SolidCraft plugin "filament-library". The logic is plain Rust behind the [`ops::Host`] trait,
//! so it is tested natively; `guest` connects it to SolidCraft in the wasm build.

pub mod library;
pub mod ops;
pub mod panel;

#[cfg(target_arch = "wasm32")]
mod guest;
