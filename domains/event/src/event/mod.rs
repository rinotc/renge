#[allow(clippy::module_inception)] // Preserve the existing public module path.
pub mod event;
pub mod event_description;
pub mod event_id;
pub mod event_location;
pub mod event_repository;
pub mod event_title;

pub use event::Event;
