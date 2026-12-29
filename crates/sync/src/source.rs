//! A place filaments come from. To add one, implement `Source` in its own module
//! and list it in `main`.

use filament_core::Filament;

#[derive(Debug, Default)]
pub struct Fetched {
    pub filaments: Vec<Filament>,
    /// Malformed records that were left out.
    pub skipped: usize,
}

pub trait Source {
    /// Short id, stored in every catalog line.
    fn id(&self) -> &'static str;
    /// Credit and licence text, written beside the catalog.
    fn notice(&self) -> &'static str;
    /// Changes when the data changes; `None` if the source cannot tell.
    fn version(&self) -> Result<Option<String>, String>;
    /// The whole catalog. A partial result must be an error.
    fn fetch(&self) -> Result<Fetched, String>;
}
