pub mod analytics;
mod commands;
pub mod dni;
pub mod error;
pub mod service;

pub use service::Core;

pub fn run() {
    commands::run()
}
