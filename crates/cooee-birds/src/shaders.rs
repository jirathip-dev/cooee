//! WGSL sources ported from `assets/birds/shaders/`.
//!
//! WGSL has no `#include`, so each module is the MSL headers concatenated in dependency order.

/// The bird ray-marcher: `fullscreenVertex` + `birdFragment` (port of `Birds.metal` and `include/*.h`).
pub(crate) const BIRDS_WGSL: &str = concat!(
    include_str!("shaders/uniforms.wgsl"),
    include_str!("shaders/sdf.wgsl"),
    include_str!("shaders/pose.wgsl"),
    include_str!("shaders/shape.wgsl"),
    include_str!("shaders/egg.wgsl"),
    include_str!("shaders/map.wgsl"),
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/birds.wgsl"),
);

/// The voice waveform: `fullscreenVertex` + `waveformFragment` (port of `Waveform.metal`).
pub(crate) const WAVEFORM_WGSL: &str = concat!(
    include_str!("shaders/uniforms.wgsl"),
    include_str!("shaders/waveform.wgsl"),
);

/// Shared vertex entry point (port of `Fullscreen.metal`).
pub(crate) const VERTEX_ENTRY: &str = "fullscreenVertex";
/// Bird fragment entry point.
pub(crate) const BIRD_FRAGMENT: &str = "birdFragment";
/// Waveform fragment entry point.
pub(crate) const WAVEFORM_FRAGMENT: &str = "waveformFragment";

#[cfg(test)]
mod tests {
    use super::{BIRDS_WGSL, WAVEFORM_WGSL};

    fn validate(name: &str, source: &str) -> Result<naga::Module, String> {
        let module = naga::front::wgsl::parse_str(source).map_err(|e| e.emit_to_string(source))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .map_err(|e| format!("{name}: {}", e.emit_to_string(source)))?;
        Ok(module)
    }

    #[test]
    fn bird_shader_validates_with_naga() -> Result<(), String> {
        let module = validate("birds", BIRDS_WGSL)?;
        let entries: Vec<_> = module
            .entry_points
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert!(entries.contains(&"fullscreenVertex") && entries.contains(&"birdFragment"));
        Ok(())
    }

    #[test]
    fn waveform_shader_validates_with_naga() -> Result<(), String> {
        let module = validate("waveform", WAVEFORM_WGSL)?;
        assert!(
            module
                .entry_points
                .iter()
                .any(|e| e.name == "waveformFragment")
        );
        Ok(())
    }
}
