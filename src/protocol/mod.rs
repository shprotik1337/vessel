//! Общий контракт Vessel Client ↔ Vessel Server (`/api/v1`).
//!
//! Только сериализуемые DTO — HTTP-зависимостей здесь нет, чтобы и клиент
//! (vessel-core), и сервер (crate vessel-server) использовали один источник
//! истины форм.

mod auth;
mod billing;
mod catalog;
mod community;
mod telemetry;
mod user;

#[cfg(test)]
mod tests;

pub use auth::*;
pub use billing::*;
pub use catalog::*;
pub use community::*;
pub use telemetry::*;
pub use user::*;

pub(super) fn redacted_opt<T>(v: &Option<T>) -> &'static str {
    if v.is_some() { "[REDACTED]" } else { "None" }
}
