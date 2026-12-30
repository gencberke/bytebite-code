//! Window-scoped usage demand and the inspector's single shared panel setting.
pub mod panels;
mod usage;

use bytebite_code_engine::Engine;
pub use usage::{UsageView, UsageWatch};

#[derive(Clone)]
pub struct LocalSettings {
    engine: Engine,
}

impl LocalSettings {
    pub(crate) fn new(engine: Engine) -> Self {
        Self { engine }
    }
}

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
