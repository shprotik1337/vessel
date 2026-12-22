#[cfg(feature = "desktop-client")]
mod paths;
#[cfg(feature = "desktop-client")]
mod release_sig;
#[cfg(feature = "desktop-client")]
mod settings;

pub use vessel_common::config::ProviderRuntimeConfig;
pub use vessel_common::ssrf::*;

#[cfg(feature = "desktop-client")]
pub use crate::endpoints::*;
#[cfg(feature = "desktop-client")]
pub use paths::*;
#[cfg(feature = "desktop-client")]
pub use release_sig::*;
#[cfg(feature = "desktop-client")]
pub use settings::*;

#[cfg(all(test, feature = "desktop-client"))]
use crate::endpoints::{
    collect_unique_entries, probe_official_health, select_best_candidate_with_probe,
};

#[cfg(all(test, feature = "desktop-client"))]
mod tests;
