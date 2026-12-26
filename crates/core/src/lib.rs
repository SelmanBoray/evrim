//! EVRİM'in çekirdeği: fizik, atımlı beyin, evrim ve ekrana servis. Ekran kodu yoktur.
pub mod body;
pub mod brain;
pub mod engine;
pub mod evolve;
pub mod mj;
mod mj_ofset;
pub mod rng;
pub mod save;
pub mod world;

pub use engine::Simulation;
pub use evrim_kontrat as kontrat;
