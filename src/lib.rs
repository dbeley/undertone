//! Undertone - a Subsonic/Navidrome client for very weak Linux hardware.
//!
//! The crate is split into a library (client, player, render pipeline, state)
//! and a thin binary, so integration tests can drive the real code paths.

pub mod app;
pub mod art;
pub mod cli;
pub mod config;
pub mod event;
pub mod listen_later;
pub mod loader;
pub mod player;
pub mod process;
pub mod queue;
pub mod render;
pub mod session;
pub mod subsonic;
pub mod ui;
