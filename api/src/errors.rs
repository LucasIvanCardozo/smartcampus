use axum::{
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Every error the API can return, rendered as `{"error": code, "message": texto}`.
#[derive(Debug)]
pub enum ApiError {
    InvalidCredentials,
    AccountInactive,
    Unauthorized,
    InvalidAmount,
    InvalidRequest,
    InsufficientBalance,
    OrderNotFound,
    OrderNotCancellable,
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            ApiError::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
                "Email o contraseña incorrectos.",
            ),
            ApiError::AccountInactive => (
                StatusCode::FORBIDDEN,
                "account_inactive",
                "Tu cuenta está inactiva. Contactá a la administración.",
            ),
            ApiError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Tu sesión no es válida o expiró. Iniciá sesión nuevamente.",
            ),
            ApiError::InvalidAmount => (
                StatusCode::BAD_REQUEST,
                "invalid_amount",
                "El monto debe estar entre 1 y 5.000.000 centavos.",
            ),
            ApiError::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "La solicitud es inválida.",
            ),
            ApiError::InsufficientBalance => (
                StatusCode::CONFLICT,
                "insufficient_balance",
                "Saldo insuficiente para pagar el pedido con la billetera. Cargá saldo o elegí pagar en efectivo.",
            ),
            ApiError::OrderNotFound => (
                StatusCode::NOT_FOUND,
                "order_not_found",
                "No encontramos ese pedido.",
            ),
            ApiError::OrderNotCancellable => (
                StatusCode::CONFLICT,
                "order_not_cancellable",
                "Este pedido ya fue retirado o cancelado y no se puede cancelar.",
            ),
            ApiError::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Ocurrió un error inesperado. Intentá de nuevo más tarde.",
            ),
        };
        (status, Json(json!({ "error": code, "message": message }))).into_response()
    }
}

/// DB details are logged, never returned to the client.
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("database error: {e}");
        ApiError::Internal
    }
}

impl From<JsonRejection> for ApiError {
    fn from(_: JsonRejection) -> Self {
        ApiError::InvalidRequest
    }
}
