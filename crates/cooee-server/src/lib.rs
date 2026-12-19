//! Typed HTTP/SSE/APNs server for Cooee (zero server-driven `blocks`).

use serde::{Deserialize, Serialize};

/// Health payload returned by `/api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthStatus {
    pub ok: bool,
    pub version: &'static str,
}

/// Returns the server health status.
#[must_use]
pub const fn health() -> HealthStatus {
    HealthStatus {
        ok: true,
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_reports_ok() {
        assert!(health().ok);
    }
}
