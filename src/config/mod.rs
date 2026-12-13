mod endpoints;
mod paths;
mod release_sig;
mod settings;
mod ssrf;

pub use endpoints::*;
pub use paths::*;
pub use release_sig::*;
pub use settings::*;
pub use ssrf::*;

#[cfg(test)]
use endpoints::{
    collect_unique_entries, probe_official_health, select_best_candidate_with_probe,
};
#[cfg(test)]
use ssrf::is_forbidden_dns_result_ip;

#[cfg(test)]
mod tests;
