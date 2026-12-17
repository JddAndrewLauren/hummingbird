//! The print library service (plan #924): a local tool over the operator's
//! 3D printing notebook. Its glossary and commands are in `../README.md`.
//!
//! Today it has one command, gather ([`gather`]), which copies model files
//! from the notebook's checkouts into the synced model folder. Later slices
//! add the loopback page; nothing here ever calls hummingbird's authority.

pub mod config;
pub mod gather;
pub mod models;
