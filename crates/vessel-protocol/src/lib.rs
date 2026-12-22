//! Общие доменные модели (`model`) и контракт DTO (`/api/v1`, `protocol`) Vessel.
//!
//! Нулевые зависимости на HTTP, SQLite, аудио и ОС: используется одновременно
//! клиентом (`vessel-core` / `vessel`), серверными провайдерами (`vessel-providers`)
//! и сервером (`vessel-server`).

#[cfg(feature = "ipc-types")]
pub mod ipc;
pub mod model;
pub mod protocol;
#[cfg(feature = "ts-bindings")]
pub mod ts_bindings;

pub use model::PlaybackSourceKind;
