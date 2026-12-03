use serde::{Serialize, Serializer};
use std::fmt;

/// Every error the core can return. `code()` is the stable identifier the UI maps to Spanish copy.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreError {
    InvalidInput(String),
    ServiceNotFound,
    InvalidFormat,
    OrderNotFound,
    OrderAlreadyRedeemed,
    OrderCancelled,
    OrderExpired,
    OrderNotIdentified,
    Db(String),
}

impl CoreError {
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::InvalidInput(_) => "invalid_input",
            CoreError::ServiceNotFound => "service_not_found",
            CoreError::InvalidFormat => "invalid_format",
            CoreError::OrderNotFound => "order_not_found",
            CoreError::OrderAlreadyRedeemed => "order_already_redeemed",
            CoreError::OrderCancelled => "order_cancelled",
            CoreError::OrderExpired => "order_expired",
            CoreError::OrderNotIdentified => "order_not_identified",
            CoreError::Db(_) => "db_error",
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::InvalidInput(m) | CoreError::Db(m) => write!(f, "{}: {m}", self.code()),
            _ => write!(f, "{}", self.code()),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<sqlx::Error> for CoreError {
    fn from(e: sqlx::Error) -> Self {
        CoreError::Db(e.to_string())
    }
}

/// Serialized as `{ "code": "...", "message": "..." }` for the frontend.
impl Serialize for CoreError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serde_json::json!({ "code": self.code(), "message": self.to_string() }).serialize(s)
    }
}
