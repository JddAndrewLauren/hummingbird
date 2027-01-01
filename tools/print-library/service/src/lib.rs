//! The print library service (plan #924): a local tool over the operator's
//! 3D printing notebook. Its glossary and commands are in `../README.md`.
//!
//! Two jobs: gather ([`gather`]) copies model files from the notebook's
//! checkouts into the synced model folder, by command or by itself while
//! serve runs ([`autogather`]); serve ([`server`]) answers the
//! page on loopback with the scan ([`scan`]) of every project, writes
//! each project's `library.yaml` through [`groups`] (#929) and [`moves`]
//! (#930, which can write two at once, both or neither) and its needs through
//! [`needs`] (#953), the supplies they share through [`supplies`] (#954), the print queue through [`queue`] (#933), the board's order through
//! [`board`], and tells open pages when the notebook
//! changes ([`watch`], #935). [`fixture`]
//! builds the invented library the tests and the demo rig run on. Since
//! #931 the page also writes markdown: [`edit`] changes one field of a
//! write-up, [`new_project`] starts a project from the notebook's template,
//! and both, with the reader's raw editor, go through [`files`]' safe-write
//! rule. Since #934 the page commits what it wrote ([`commit`]), never
//! pushing. [`inbox`] files downloaded models into the library.
//! [`print_time`] works out how long each queued model takes to print.
//! Nothing here ever calls hummingbird's authority.

pub mod autogather;
pub mod board;
pub mod commit;
pub mod config;
pub mod edit;
pub mod files;
pub mod fixture;
pub mod gather;
pub mod groups;
pub mod inbox;
pub mod models;
pub mod moves;
pub mod needs;
pub mod new_project;
pub mod print_time;
pub mod queue;
pub mod scan;
pub mod server;
pub mod supplies;
pub mod watch;
pub mod writeup;
