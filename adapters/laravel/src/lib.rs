pub const CRATE_NAME: &str = env!("CARGO_CRATE_NAME");

pub mod models;
pub mod web;
use domains_event::calendar;

mod console;
mod events;
mod google;
mod handover;
pub mod line;
mod members;
mod people;
mod registration;
mod sample;
mod sharing;
mod tasks;
mod tenant;
mod transfer;
