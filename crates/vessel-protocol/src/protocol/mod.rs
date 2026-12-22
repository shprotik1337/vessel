//! Общий контракт Vessel Client ↔ Vessel Server (`/api/v1`).
//!
//! Только сериализуемые DTO — HTTP-зависимостей здесь нет, чтобы и клиент
//! (vessel-core), и сервер (crate vessel-server) использовали один источник
//! истины форм.

mod auth;
mod billing;
mod catalog;
mod community;
pub mod image_hosts;
mod telemetry;
mod user;
mod workshop;

#[cfg(test)]
mod tests;

pub use auth::*;
pub use billing::*;
pub use catalog::*;
pub use community::*;
pub use image_hosts::{
    detect_image_provider_segment, is_allowed_image_host, is_allowed_image_url_with_official,
    sanitize_allowed_image_url,
};
pub use telemetry::*;
pub use user::*;
pub use workshop::*;

pub(super) fn redacted_opt<T>(v: &Option<T>) -> &'static str {
    if v.is_some() { "[REDACTED]" } else { "None" }
}
