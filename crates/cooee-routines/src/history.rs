//! History search (`cooee-store`) and where each routine stands in it.

mod watermark;

pub use cooee_store::history::*;
pub use watermark::{Beat, Watermark, watermark};
