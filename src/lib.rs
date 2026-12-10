//! Core of the Uzbek Keyboard Helper.
//!
//! Everything in this library is platform independent and unit tested. The
//! Windows keyboard hook, tray icon and egui window live in the binary.

pub mod engine;
pub mod icon;
pub mod rules;
pub mod settings;
pub mod shared;
