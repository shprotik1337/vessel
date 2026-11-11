pub mod blocking_stream;
mod convert;
mod decoder;
mod engine;
mod hls;
pub mod http_fetcher;
mod http_source;
mod media;
mod output;
pub mod session;
pub mod shared_stream;
pub mod storage;
pub mod stream_loader;
mod types;

pub use blocking_stream::BlockingSharedStreamAdapter;
pub use engine::AudioEngine;
pub use hls::HlsSource;
pub use http_fetcher::{HttpRangeFetcher, ParsedContentRange, parse_content_range};
pub(crate) use http_source::HttpRangeSource;
pub(crate) use media::is_hls;
pub use session::TrackStreamingSession;
pub use shared_stream::{ReadStatus, SharedStreamAdapter};
pub use storage::{RangeSet, STORAGE_BLOCK_SIZE, StorageError, TrackStorage};
pub use stream_loader::{
    CancellationToken, FetchError, FetchRequest, FetchResponse, LoaderConfig, LoaderEvent,
    LoaderState, MockRangeFetcher, RangeFetcher, SequentialPreloader, StreamLoader,
};
pub use types::{AudioEvent, AudioStatus};

#[cfg(test)]
mod tests;
