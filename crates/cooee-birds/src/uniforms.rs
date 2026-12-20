//! GPU uniform blocks (port of `Uniforms.swift` / `include/Uniforms.h`).
//!
//! Every field is `f32`/`vec4<f32>`, so the WGSL uniform layout is the plain field order with no padding.

/// A 4-wide float vector, laid out like `SIMD4<Float>` / `vec4<f32>`.
pub type Vec4 = [f32; 4];

/// Per-bird shader inputs (`BirdData`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdData {
    pub pos_and_scale: Vec4,
    pub body_and_seed: Vec4,
    pub crest_and_kind: Vec4,
    pub beak_and_pose: Vec4,
    pub wing_and_flags: Vec4,
    pub motion: Vec4,
    pub gaze: Vec4,
    pub feel: Vec4,
    pub moves: Vec4,
    pub mood: Vec4,
    pub hatch: Vec4,
    pub shell: Vec4,
}

impl Default for BirdData {
    fn default() -> Self {
        Self {
            pos_and_scale: [0.0, 0.0, 0.0, 1.0],
            body_and_seed: [0.0; 4],
            crest_and_kind: [0.0; 4],
            beak_and_pose: [0.0; 4],
            wing_and_flags: [0.0; 4],
            motion: [0.0; 4],
            gaze: [0.0; 4],
            feel: [0.0; 4],
            moves: [0.0; 4],
            mood: [0.0; 4],
            hatch: [0.0; 4],
            shell: [0.0; 4],
        }
    }
}

/// The bird fragment's uniform block (`BirdUniforms`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdUniforms {
    pub resolution: [f32; 2],
    pub time: f32,
    pub grain: f32,
    pub camera: Vec4,
    pub target: Vec4,
    pub bird: BirdData,
}

impl BirdUniforms {
    /// Byte size of the WGSL `BirdUniforms` struct.
    pub(crate) const SIZE: usize = 240;
    /// Default film grain.
    pub(crate) const GRAIN: f32 = 0.45;
    /// Default camera: eye position and focal length.
    pub(crate) const CAMERA: Vec4 = [0.0, 0.70, 2.85, 4.05];

    /// Packs the block in WGSL uniform layout (native endianness, as the GPU reads it).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let b = &self.bird;
        let head = [
            self.resolution[0],
            self.resolution[1],
            self.time,
            self.grain,
        ];
        let quads = [
            head,
            self.camera,
            self.target,
            b.pos_and_scale,
            b.body_and_seed,
            b.crest_and_kind,
            b.beak_and_pose,
            b.wing_and_flags,
            b.motion,
            b.gaze,
            b.feel,
            b.moves,
            b.mood,
            b.hatch,
            b.shell,
        ];
        pack(&quads)
    }
}

/// The waveform fragment's uniform block (`EffectUniforms`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectUniforms {
    pub resolution: [f32; 2],
    pub time: f32,
    pub scale: f32,
    pub color_a: Vec4,
    pub color_b: Vec4,
    pub params: Vec4,
}

impl EffectUniforms {
    /// Byte size of the WGSL `EffectUniforms` struct.
    pub(crate) const SIZE: usize = 64;

    /// Packs the block in WGSL uniform layout.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let head = [
            self.resolution[0],
            self.resolution[1],
            self.time,
            self.scale,
        ];
        pack(&[head, self.color_a, self.color_b, self.params])
    }
}

fn pack(quads: &[Vec4]) -> Vec<u8> {
    quads
        .iter()
        .flatten()
        .flat_map(|v| v.to_ne_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_pack_to_the_wgsl_struct_sizes() {
        let bird = BirdUniforms {
            resolution: [1.0, 2.0],
            time: 3.0,
            grain: BirdUniforms::GRAIN,
            camera: BirdUniforms::CAMERA,
            target: [0.0; 4],
            bird: BirdData::default(),
        };
        let bytes = bird.to_bytes();
        assert_eq!(bytes.len(), BirdUniforms::SIZE);
        assert_eq!(bytes[8..12], 3.0_f32.to_ne_bytes());
        assert_eq!(
            bytes[60..64],
            1.0_f32.to_ne_bytes(),
            "posAndScale.w follows camera and target"
        );
        let effect = EffectUniforms {
            resolution: [1.0, 1.0],
            time: 0.0,
            scale: 2.0,
            color_a: [0.0; 4],
            color_b: [0.0; 4],
            params: [0.0; 4],
        };
        assert_eq!(effect.to_bytes().len(), EffectUniforms::SIZE);
    }
}
