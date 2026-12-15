//! Core data types shared across the Spire workspace.

pub mod domain;
pub mod error;
pub mod models;
pub mod settings;

pub use domain::{normalize_domain, Domain, RuleValue};
pub use error::{SpireError, SpireResult};
pub use models::*;
pub use settings::*;
