//! The live birds: `cooee-birds` draws each frame offscreen on its own thread (the GPU waits there, never on the
//! window's), and the window shows the pixels as GPUI images. Every pixel comes from the one WGSL renderer the
//! Apple apps' `CAMetalLayer` uses.
//!
//! A batch goes out only when the last one came back, so a slow GPU drops frames instead of queueing them.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use cooee_birds::{
    BirdLook, BirdRenderer, BirdStageState, Gpu, Image, OFFSCREEN_FORMAT, Offscreen,
};
use cooee_proto::BirdMood;
use gpui::{RenderImage, Window};
use image::{Frame, RgbaImage};

/// One bird to draw: where it shows (`key`), which bird, how it acts and its size in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub key: String,
    pub look: BirdLook,
    pub mood: BirdMood,
    pub side: u32,
}

type Batch = (Vec<Job>, f32, bool);
type Drawn = Vec<(String, Image)>;

/// The birds' thread and the images it last drew.
pub struct Birds {
    jobs: Sender<Batch>,
    drawn: Receiver<Drawn>,
    busy: bool,
    shown: HashMap<String, Arc<RenderImage>>,
    retired: Vec<Arc<RenderImage>>,
    pub error: Option<String>,
}

impl Birds {
    /// Starts the thread; without a GPU the birds stay blank and [`Self::error`] says why.
    #[must_use]
    pub fn start() -> Self {
        let (jobs, rx) = channel::<Batch>();
        let (tx, drawn) = channel();
        let (ready_tx, ready) = channel();
        let spawned = std::thread::Builder::new()
            .name("cooee-birds".into())
            .spawn(move || draw_loop(&rx, &tx, &ready_tx));
        let error = match spawned {
            Err(e) => Some(e.to_string()),
            Ok(_) => ready
                .recv()
                .unwrap_or_else(|_| Some("the birds' thread stopped".into())),
        };
        Self {
            jobs,
            drawn,
            busy: false,
            shown: HashMap::new(),
            retired: Vec::new(),
            error,
        }
    }

    /// Takes what the thread drew; sends the next batch (`jobs` at `secs`, `dark`) if it is free. `true` when an
    /// image changed.
    pub fn tick(&mut self, jobs: Vec<Job>, secs: f32, dark: bool) -> bool {
        let mut changed = false;
        while let Ok(drawn) = self.drawn.try_recv() {
            self.busy = false;
            for (key, image) in drawn {
                if let Some(old) = self.shown.insert(key, Arc::new(render_image(image))) {
                    self.retired.push(old);
                }
                changed = true;
            }
        }
        if !self.busy && !jobs.is_empty() && self.error.is_none() {
            self.busy = self.jobs.send((jobs, secs, dark)).is_ok();
        }
        changed
    }

    /// The image last drawn for `key`.
    #[must_use]
    pub fn image(&self, key: &str) -> Option<Arc<RenderImage>> {
        self.shown.get(key).cloned()
    }

    /// Frees the images no longer shown from the window's atlas (called while drawing, which holds the window).
    pub fn release(&mut self, window: &mut Window) {
        for old in self.retired.drain(..) {
            window.drop_image(old).ok();
        }
    }
}

fn draw_loop(rx: &Receiver<Batch>, tx: &Sender<Drawn>, ready: &Sender<Option<String>>) {
    let gpu = match Gpu::new() {
        Ok(gpu) => gpu,
        Err(e) => {
            ready.send(Some(e.to_string())).ok();
            return;
        }
    };
    let renderer = BirdRenderer::new(&gpu.device, OFFSCREEN_FORMAT);
    ready.send(None).ok();
    while let Ok((jobs, secs, dark)) = rx.recv() {
        let drawn = jobs.into_iter().filter_map(|job| {
            let side = gpu.fit(job.side);
            let state = BirdStageState {
                species: job.look.species,
                mood: job.mood,
                elapsed_secs: secs,
                audio_level: 0.0,
            };
            let frame = state.frame();
            let image = gpu
                .image(
                    &renderer,
                    Offscreen::Bird {
                        bird: job.look,
                        frame: &frame,
                        dark,
                    },
                    [side, side],
                )
                .ok()?;
            Some((job.key, image))
        });
        if tx.send(drawn.collect()).is_err() {
            return;
        }
    }
}

/// The renderer's premultiplied RGBA as GPUI's BGRA frame.
fn render_image(image: Image) -> RenderImage {
    let mut bgra = image.rgba;
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let buffer = RgbaImage::from_raw(image.width, image.height, bgra).unwrap_or_default();
    RenderImage::new([Frame::new(buffer)])
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cooee_proto::BirdSpecies;

    use super::*;

    #[test]
    fn a_job_comes_back_as_a_drawn_bird_image() -> Result<(), String> {
        let mut birds = Birds::start();
        assert_eq!(birds.error, None);
        let job = Job {
            key: "header".into(),
            look: BirdLook::new(BirdSpecies::Galah, 0),
            mood: BirdMood::Idle,
            side: 96,
        };
        birds.tick(vec![job], 0.5, true);
        let drawn = birds
            .drawn
            .recv_timeout(Duration::from_secs(20))
            .map_err(|e| format!("no bird came back: {e}"))?;
        birds.busy = false;
        for (key, image) in drawn {
            birds.shown.insert(key, Arc::new(render_image(image)));
        }
        let image = birds
            .image("header")
            .ok_or_else(|| "header bird missing".to_owned())?;
        let bytes = image
            .as_bytes(0)
            .ok_or_else(|| "bird frame bytes missing".to_owned())?;
        assert_eq!(bytes.len(), 96 * 96 * 4);
        assert!(
            bytes.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
            "the bird is blank"
        );
        Ok(())
    }
}
