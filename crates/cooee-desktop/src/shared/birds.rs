use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use cooee_birds::{
    BirdCue, BirdFrame, BirdLook, BirdRenderer, BirdStageState, BirdTouchState, Gpu, Image,
    OFFSCREEN_FORMAT, Offscreen, PortraitMotion,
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
    pub cue: BirdCue,
}

impl Job {
    fn still(&self, reduced: bool) -> bool {
        reduced || (self.key.starts_with("row:") && self.mood == BirdMood::Idle)
    }
}

type Batch = (Vec<(Job, BirdFrame)>, bool);
type Drawn = Vec<(String, Image)>;

/// The birds' thread and the images it last drew.
pub struct Birds {
    jobs: Sender<Batch>,
    drawn: Receiver<Drawn>,
    busy: bool,
    sent: HashMap<String, Job>,
    current: HashMap<String, Job>,
    motion: HashMap<String, PortraitMotion>,
    pub touch: BirdTouchState,
    appearance: Option<(bool, bool)>,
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
            sent: HashMap::new(),
            current: HashMap::new(),
            motion: HashMap::new(),
            touch: BirdTouchState::default(),
            appearance: None,
            shown: HashMap::new(),
            retired: Vec::new(),
            error,
        }
    }

    pub fn tick(&mut self, jobs: Vec<Job>, secs: f32, dark: bool, reduced: bool) -> bool {
        let appearance = (dark, reduced);
        let flipped = self.appearance.replace(appearance) != Some(appearance);
        let previous = std::mem::take(&mut self.current);
        self.current
            .extend(jobs.iter().map(|job| (job.key.clone(), job.clone())));
        self.shown.retain(|key, value| {
            let keep = !flipped
                && self.current.get(key).is_some_and(|new| {
                    previous.get(key).is_some_and(|old| {
                        new.look == old.look
                            && new.side == old.side
                            && (!new.still(reduced) || old == new)
                    })
                });
            if !keep {
                self.retired.push(value.clone());
            }
            keep
        });
        self.motion.retain(|key, _| {
            !reduced
                && self.current.get(key).is_some_and(|new| {
                    previous
                        .get(key)
                        .is_some_and(|old| old.look == new.look && !new.still(false))
                })
        });
        if flipped {
            self.sent.clear();
        }
        let mut changed = !self.retired.is_empty();
        while let Ok(drawn) = self.drawn.try_recv() {
            self.busy = false;
            for (key, image) in drawn {
                if !self
                    .sent
                    .get(&key)
                    .is_some_and(|job| self.current.get(&key) == Some(job))
                {
                    continue;
                }
                if let Some(old) = self.shown.insert(key, Arc::new(render_image(image))) {
                    self.retired.push(old);
                }
                changed = true;
            }
            self.sent.clear();
        }
        if !self.busy && self.error.is_none() {
            self.request(jobs, secs, dark, reduced);
        }
        changed
    }

    fn request(&mut self, jobs: Vec<Job>, secs: f32, dark: bool, reduced: bool) {
        let mut batch = Vec::new();
        let mut cold = 0;
        for job in jobs {
            let still = job.still(reduced);
            if still {
                if self.shown.contains_key(&job.key) || cold >= 6 {
                    continue;
                }
                cold += 1;
            }
            let mut frame = BirdStageState {
                species: job.look.species,
                mood: job.mood,
                elapsed_secs: if still { BirdFrame::STILL_TIME } else { secs },
                audio_level: 0.,
            }
            .frame();
            if !still {
                self.motion
                    .entry(job.key.clone())
                    .or_default()
                    .apply(job.look, job.cue, &mut frame);
                if job.key == "header" {
                    self.touch.apply(secs, &mut frame);
                }
            }
            self.sent.insert(job.key.clone(), job.clone());
            batch.push((job, frame));
        }
        if !batch.is_empty() {
            self.busy = self.jobs.send((batch, dark)).is_ok();
        }
    }

    pub(crate) fn reset_header(&mut self) {
        self.touch = BirdTouchState::default();
        for key in ["header", "activity"] {
            self.motion.remove(key);
            self.sent.remove(key);
            if let Some(image) = self.shown.remove(key) {
                self.retired.push(image);
            }
        }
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
    while let Ok((jobs, dark)) = rx.recv() {
        let drawn = jobs.into_iter().filter_map(|(job, frame)| {
            let side = gpu.fit(job.side);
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
    fn only_idle_rows_are_cached_unless_motion_is_reduced() {
        let mut job = Job {
            key: "row:thread".into(),
            look: BirdLook::new(BirdSpecies::Galah, 0),
            mood: BirdMood::Idle,
            side: 100,
            cue: BirdCue::Rest,
        };
        assert!(job.still(false));
        for mood in [BirdMood::Working, BirdMood::NeedsYou] {
            job.mood = mood;
            assert!(!job.still(false));
            assert!(job.still(true));
        }
        job.mood = BirdMood::Idle;
        for role in ["header", "pin:chief", "activity"] {
            role.clone_into(&mut job.key);
            assert!(!job.still(false));
        }
    }

    #[test]
    fn a_job_comes_back_as_a_drawn_bird_image() -> Result<(), String> {
        let mut birds = Birds::start();
        assert_eq!(birds.error, None);
        let job = Job {
            key: "header".into(),
            look: BirdLook::new(BirdSpecies::Galah, 0),
            mood: BirdMood::Idle,
            side: 96,
            cue: BirdCue::Rest,
        };
        birds.tick(vec![job], 0.5, true, false);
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
