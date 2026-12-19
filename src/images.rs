use crate::{AppWindow, catalog};
use slint::{Image, Model, SharedPixelBuffer};
use std::thread;
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
    sync::{Arc, Condvar, Mutex},
};

pub const CHIBIS: [i32; 30] = [
    29, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72,
    73, 74, 75, 76, 77, 78,
];
fn chibi(id: i32) -> Option<&'static [u8]> {
    macro_rules! files {
        ($($n:literal),*) => {
            match id {
                $($n=> Some(include_bytes!(concat!("../assets/chibi/",stringify!($n),".png")))),*,
                _=>None
            }
        };
    }
    files!(
        29, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71,
        72, 73, 74, 75, 76, 77, 78
    )
}
struct Job {
    generation: u64,
    index: usize,
    url: String,
    local: Option<i32>,
}
struct Completed {
    index: usize,
    pixels: Option<image::RgbaImage>,
}

#[derive(Default)]
struct Queue {
    generation: u64,
    window: Range<usize>,
    pending: VecDeque<Job>,
    running: HashSet<(u64, usize)>,
    ready: Vec<Completed>,
    paint_posted: bool,
    closed: bool,
}
impl Queue {
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.window = 0..0;
        self.pending.clear();
        self.ready.clear();
        // Running requests may finish; their generation prevents a stale paint.
    }
    fn schedule(
        &mut self,
        window: Range<usize>,
        visible: Range<usize>,
        jobs: impl Iterator<Item = (usize, String, Option<i32>)>,
    ) {
        self.pending.retain(|j| window.contains(&j.index));
        self.ready.retain(|j| window.contains(&j.index));
        self.window = window;
        for (index, url, local) in jobs {
            if self.window.contains(&index)
                && (local.is_some() || !url.is_empty())
                && !self.running.contains(&(self.generation, index))
                && !self.pending.iter().any(|j| j.index == index)
                && !self.ready.iter().any(|j| j.index == index)
            {
                self.pending.push_back(Job {
                    generation: self.generation,
                    index,
                    url,
                    local,
                });
            }
        }
        // A scrollbar drag replaces the old backlog, even if no worker has run yet.
        self.pending
            .make_contiguous()
            .sort_by_key(|j| !visible.contains(&j.index));
    }
    fn take(&mut self) -> Option<Job> {
        let job = self.pending.pop_front()?;
        self.running.insert((job.generation, job.index));
        Some(job)
    }
    fn complete(&mut self, job: Job, pixels: Option<image::RgbaImage>) -> bool {
        self.running.remove(&(job.generation, job.index));
        if self.closed || self.generation != job.generation || !self.window.contains(&job.index) {
            return false;
        }
        self.ready.push(Completed {
            index: job.index,
            pixels,
        });
        !std::mem::replace(&mut self.paint_posted, true)
    }
    fn paint(&mut self) -> Vec<Completed> {
        self.paint_posted = false;
        std::mem::take(&mut self.ready)
    }
}
#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    available: Condvar,
}
pub struct Images(Arc<Shared>);
impl Images {
    pub fn start(window: slint::Weak<AppWindow>) -> Self {
        let pool = Arc::<Shared>::default();
        for _ in 0..3 {
            let pool = pool.clone();
            let ui = window.clone();
            thread::spawn(move || {
                loop {
                    let job = {
                        let q = pool.queue.lock().unwrap();
                        let mut q = pool
                            .available
                            .wait_while(q, |q| !q.closed && q.pending.is_empty())
                            .unwrap();
                        if q.closed {
                            break;
                        }
                        q.take().unwrap()
                    };
                    let pixels = if let Some(id) = job.local {
                        chibi(id).and_then(|bytes| catalog::thumbnail(bytes).ok())
                    } else {
                        catalog::picture(&job.url).ok()
                    };
                    if pool.queue.lock().unwrap().complete(job, pixels) {
                        let batch = pool.clone();
                        if ui.upgrade_in_event_loop(move |app| {
                        let results = batch.queue.lock().unwrap().paint();
                        let model = app.get_tiles();
                        for image in results {
                            if let Some(mut t) = model.row_data(image.index) {
                                if let Some(p) = image.pixels {
                                    let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                                        p.as_raw(), p.width(), p.height());
                                    t.photo = Image::from_rgba8(buf);
                                } else {
                                    t.failed = true
                                }
                                model.set_row_data(image.index, t);
                            }
                        }
                    }).is_err() { break }
                    }
                }
            });
        }
        Self(pool)
    }
    pub fn schedule(
        &self,
        window: Range<usize>,
        visible: Range<usize>,
        jobs: impl Iterator<Item = (usize, String, Option<i32>)>,
    ) {
        let mut q = self.0.queue.lock().unwrap();
        q.schedule(window, visible, jobs);
        if !q.pending.is_empty() {
            self.0.available.notify_all();
        }
    }
    pub fn cancel(&self) {
        self.0.queue.lock().unwrap().cancel()
    }
}
impl Drop for Images {
    fn drop(&mut self) {
        let mut q = self.0.queue.lock().unwrap();
        q.closed = true;
        q.cancel();
        self.0.available.notify_all();
    }
}
#[cfg(test)]
#[test]
fn scroll_queue_is_bounded_and_deduplicated() {
    let mut q = Queue::default();
    let jobs = |r: Range<usize>| r.map(|i| (i, String::new(), Some(29)));
    // 10k entries; updates arrive faster than the three occupied workers.
    q.schedule(0..24, 6..18, jobs(0..24));
    let running: Vec<_> = (0..3).map(|_| q.take().unwrap()).collect();
    assert!(running.iter().all(|j| (6..18).contains(&j.index)));
    for i in (0..9973).step_by(6).chain((0..9973).step_by(6).rev()) {
        q.schedule(i..i + 24, i + 6..i + 18, jobs(i..i + 24));
        assert!(q.pending.len() <= 24);
        assert!(q.pending.iter().all(|p| (i..i + 24).contains(&p.index)));
        assert_eq!(q.running.len(), 3);
    }
    assert_eq!(q.pending.len(), 21);
    for (i, j) in running.into_iter().enumerate() {
        assert_eq!(q.complete(j, None), i == 0); // One event-loop wakeup for all three.
    }
    q.schedule(0..24, 6..18, jobs(0..24));
    assert_eq!(q.ready.len(), 3);
    assert_eq!(q.pending.len(), 21);
    q.schedule(9976..10000, 9982..9994, jobs(9976..10000));
    assert!(q.paint().is_empty());
    let old = q.take().unwrap();
    q.cancel();
    assert!(!q.complete(old, None));
}
#[cfg(test)]
#[test]
fn embedded_icons_decode() {
    for id in CHIBIS {
        let pixels = catalog::thumbnail(chibi(id).unwrap()).unwrap();
        assert!(pixels.width() <= 192);
    }
}
