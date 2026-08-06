use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub upstream_status: u16,
    pub body: T,
    pub set_cookies: Vec<String>,
    pub ssa_code: Option<String>,
    pub request_id: Option<String>,
}
