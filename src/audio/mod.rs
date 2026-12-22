#[cfg(feature = "desktop-client")]
mod convert;
#[cfg(feature = "desktop-client")]
mod decoder;
#[cfg(feature = "desktop-client")]
mod engine;
pub mod equalizer;
#[cfg(feature = "desktop-client")]
mod http_source;
mod media;
#[cfg(feature = "desktop-client")]
mod output;
mod types;

#[cfg(feature = "desktop-client")]
pub use engine::AudioEngine;
pub use equalizer::SharedEqualizer;
pub use vessel_common::hls::HlsSource;
#[cfg(feature = "desktop-client")]
#[allow(unused_imports)]
pub(crate) use http_source::HttpRangeSource;
pub(crate) use media::is_hls;
pub use types::{AudioError, AudioErrorKind, AudioEvent, AudioStatus};

#[cfg(all(test, feature = "desktop-client"))]
mod tests;
