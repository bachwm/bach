pub mod icons;
pub mod inside;
pub mod run;

mod ink;
mod known;
mod shape;
mod sign;
pub mod tmux;

pub use ink::{Ink, draws, rounded};
pub use sign::{App, Kind, Sign, Signs};
