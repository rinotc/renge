#[allow(clippy::module_inception)] // Preserve the existing public module path.
pub mod participant;
pub mod participant_attendance;
pub mod participant_id;
pub mod participant_name;
pub mod participant_repository;

pub use participant::Participant;
pub use participant_attendance::ParticipantAttendance;
pub use participant_id::ParticipantId;
pub use participant_name::{ParticipantName, ParticipantNameError};
pub use participant_repository::ParticipantRepository;
