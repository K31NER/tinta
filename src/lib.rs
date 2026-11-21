pub mod ai;
pub mod app;
pub mod cloud;
pub mod collab;
pub mod compile;
pub mod config;
pub mod deps;
pub mod history;
pub mod http;
pub mod import;
pub mod join;
pub mod library;
pub mod organize;
pub mod paths;
pub mod projects;
pub mod remote;
pub mod server;
pub mod search;
pub mod symbols;
pub mod synctex;
pub mod templates;
pub mod translate;
pub mod tunnel;
pub mod voice;

/// `CREATE_NO_WINDOW`: lanzar procesos de consola sin abrir una ventana.
#[cfg(windows)]
pub const NO_WINDOW: u32 = 0x0800_0000;
