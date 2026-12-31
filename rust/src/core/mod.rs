//! Pure detection and decision logic.
//!
//! Nothing below this module may depend on the `windows` crate, perform I/O
//! or reach for global state. That is the whole point of `core`: the part
//! of the tool that decides *what to press* can be unit tested without a
//! desktop, a game or DXGI.
//!
//! The capture layer hands the core plain data (`types::Frame`) and the
//! core answers with plain data again (`types::Observation` in,
//! `types::Action` out). The inject layer carries the actions out.

// The core is not wired into the runtime yet; the next commit does that.
#![allow(dead_code)]

pub mod color;
pub mod decision;
pub mod detect;
pub mod fixture;
pub mod geometry;
pub mod profile;
pub mod types;

#[cfg(test)]
mod tests;
