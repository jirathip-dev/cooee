//! Contact sheets and PNG golden comparison for the headless render tests.
//!
//! `COOEE_RECORD=1 cargo test -p cooee-birds --test golden` rewrites `tests/golden/*.png`.

use cooee_birds::Image;
use std::path::PathBuf;

/// Cells laid out in rows, each `cell` pixels square.
pub struct Sheet {
    cell: u32,
    columns: u32,
    rows: Vec<Vec<Image>>,
}

impl Sheet {
    pub fn new(cell: u32, columns: u32) -> Self {
        Self {
            cell,
            columns,
            rows: Vec::new(),
        }
    }

    pub fn row(&mut self, cells: Vec<Image>) {
        self.rows.push(cells);
    }

    pub fn image(&self) -> Image {
        let width = self.cell * self.columns;
        let height = self.cell * u32::try_from(self.rows.len()).unwrap_or(0);
        let mut rgba = vec![0_u8; to_usize(width * height * 4)];
        for (r, row) in (0_u32..).zip(&self.rows) {
            for (c, cell) in (0_u32..).zip(row) {
                for y in 0..cell.height.min(self.cell) {
                    let from = to_usize(y * cell.width * 4);
                    let to = to_usize(((r * self.cell + y) * width + c * self.cell) * 4);
                    let len = to_usize(cell.width.min(self.cell) * 4);
                    if let (Some(dst), Some(src)) =
                        (rgba.get_mut(to..to + len), cell.rgba.get(from..from + len))
                    {
                        dst.copy_from_slice(src);
                    }
                }
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// Share of pixels in the middle half of the image that are opaque.
pub fn covered(image: &Image) -> f32 {
    let (w, h) = (image.width, image.height);
    let (mut hit, mut all) = (0_u32, 0_u32);
    for y in h / 4..h * 3 / 4 {
        for x in w / 4..w * 3 / 4 {
            all += 1;
            let alpha = image
                .rgba
                .get(to_usize((y * w + x) * 4 + 3))
                .copied()
                .unwrap_or(0);
            hit += u32::from(alpha > 200);
        }
    }
    ratio(hit, all)
}

fn u32_to_f32(n: u32) -> f32 {
    let hi = u16::try_from(n >> 16).unwrap_or(u16::MAX);
    let lo = u16::try_from(n & 0xFFFF).unwrap_or(u16::MAX);
    f32::from(hi).mul_add(65536.0, f32::from(lo))
}

fn ratio(part: u32, all: u32) -> f32 {
    u32_to_f32(part) / u32_to_f32(all.max(1))
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn write_png(path: &std::path::Path, image: &Image) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&image.rgba)
        .map_err(|e| e.to_string())
}

fn read_png(path: &std::path::Path) -> Result<Image, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .map_err(|e| e.to_string())?;
    let mut rgba = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut rgba).map_err(|e| e.to_string())?;
    rgba.truncate(info.buffer_size());
    Ok(Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Compares against `tests/golden/<name>.png`, allowing small GPU rounding differences.
pub fn check_golden(name: &str, image: &Image) -> Result<(), String> {
    let path = golden_dir().join(format!("{name}.png"));
    if std::env::var_os("COOEE_RECORD").is_some() {
        return write_png(&path, image);
    }
    let golden = read_png(&path).map_err(|e| format!("{e} (record with COOEE_RECORD=1)"))?;
    if (golden.width, golden.height) != (image.width, image.height) {
        return Err(format!(
            "{name}: size {}x{} != golden {}x{}",
            image.width, image.height, golden.width, golden.height
        ));
    }
    let pairs = image.rgba.iter().zip(&golden.rgba);
    let total: u64 = pairs.clone().map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    let far = pairs.filter(|(a, b)| a.abs_diff(**b) > 6).count();
    let channels = u64::try_from(image.rgba.len().max(1)).unwrap_or(1);
    // Mean channel difference in hundredths, and the share of channels off by more than 6 in thousandths.
    let mean = total * 100 / channels;
    let far = u64::try_from(far).unwrap_or(u64::MAX) * 1000 / channels;
    if mean > 20 || far > 2 {
        let actual = std::env::temp_dir().join(format!("cooee-birds-{name}.png"));
        write_png(&actual, image)?;
        return Err(format!(
            "{name}: mean diff {mean}/100, {far}/1000 channels far off; actual at {}",
            actual.display()
        ));
    }
    Ok(())
}
