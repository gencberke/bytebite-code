use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalErrorLogSnapshot {
    pub path: String,
    pub content: String,
    pub warning: Option<String>,
}
