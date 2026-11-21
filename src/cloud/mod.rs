//! Respaldo en la nube: backends de almacenamiento y motor de sincronización.

pub mod backend;

pub use backend::{test_connection, Backend, BoxFut, MemBackend};

pub mod s3;
pub mod util;
pub mod webdav;
pub mod config;
pub mod merge;
pub mod format;
pub mod engine;
mod viewer;
mod fold;
pub mod scheduler;
