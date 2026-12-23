use std::error::Error;
use std::fs::{File, create_dir_all};
use std::io::BufWriter;
use std::path::Path;

use cooee_birds::{
    BirdFrame, BirdLook, BirdPose, BirdRenderer, Gpu, OFFSCREEN_FORMAT, Offscreen, SHADER_SPECIES,
};

const SIDE: u32 = 256;
const SS: u32 = 3;
const WIDTH: u32 = SIDE * 4;
const HEIGHT: u32 = SIDE * 5;

fn downsample(bytes: &[u8], side: usize, ss: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(side * side * 4);
    for lines in bytes.chunks_exact(side * 4 * ss * ss) {
        for x in 0..side {
            let mut sum = [0u32; 4];
            for row in lines.chunks_exact(side * 4 * ss) {
                for pixel in row.as_chunks::<4>().0.iter().skip(x * ss).take(ss) {
                    for (channel, v) in sum.iter_mut().zip(pixel) {
                        *channel += u32::from(*v);
                    }
                }
            }
            let [r, g, b, a] = sum;
            let samples = SS * SS;
            let alpha = (a + samples / 2) / samples;
            for v in [r, g, b] {
                let straight = (v * 255 + a / 2) / a.max(1);
                out.push(u8::try_from(straight).unwrap_or(255));
            }
            out.push(u8::try_from(alpha).unwrap_or(255));
        }
    }
    out
}

fn bake(gpu: &Gpu, renderer: &BirdRenderer, dark: bool, path: &Path) -> Result<(), Box<dyn Error>> {
    let stride = usize::try_from(WIDTH * 4)?;
    let side = usize::try_from(SIDE)?;
    let mut sheet = vec![0u8; stride * usize::try_from(HEIGHT)?];
    let frame = BirdFrame::new(BirdPose::Idle);
    for species in SHADER_SPECIES {
        for paint in 0..BirdLook::COLORWAYS {
            let bird = BirdLook::new(species, paint);
            let image = gpu.image(
                renderer,
                Offscreen::Bird {
                    bird,
                    frame: &frame,
                    dark,
                },
                [SIDE * SS; 2],
            )?;
            let offset = usize::from(bird.portrait(dark).index);
            let sprite = downsample(&image.rgba, side, usize::try_from(SS)?);
            let base = (offset / 4) * side * stride + (offset % 4) * side * 4;
            for (row, line) in sprite.chunks_exact(side * 4).enumerate() {
                let from = base + row * stride;
                sheet
                    .get_mut(from..from + line.len())
                    .ok_or("invalid sheet position")?
                    .copy_from_slice(line);
            }
        }
    }
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&sheet)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apple/Sources/CooeeUI/Portraits");
    create_dir_all(&dir)?;
    let gpu = Gpu::new()?;
    let renderer = BirdRenderer::new(&gpu.device, OFFSCREEN_FORMAT);
    bake(&gpu, &renderer, true, &dir.join("dark.png"))?;
    bake(&gpu, &renderer, false, &dir.join("light.png"))
}
