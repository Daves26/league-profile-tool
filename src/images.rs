use crate::{AppWindow, catalog};
use slint::{Image, Model, SharedPixelBuffer};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Sender},
};
use std::thread;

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

// Discard stale work twice: before decoding and before painting the new model.
pub struct Images {
    generation: Arc<AtomicU64>,
    sender: Sender<Job>,
}
impl Images {
    pub fn start(window: slint::Weak<AppWindow>) -> Self {
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let generation = Arc::new(AtomicU64::new(0));
        for _ in 0..3 {
            let queue = receiver.clone();
            let epoch = generation.clone();
            let ui = window.clone();
            thread::spawn(move || {
                loop {
                    let next = queue.lock().unwrap().recv();
                    let Ok(job) = next else { break };
                    if job.generation != epoch.load(Ordering::Relaxed) {
                        continue;
                    }
                    let pixels = if let Some(id) = job.local {
                        chibi(id).and_then(|bytes| catalog::thumbnail(bytes).ok())
                    } else {
                        catalog::picture(&job.url).ok()
                    };
                    let current = epoch.clone();
                    if ui
                        .upgrade_in_event_loop(move |app| {
                            if job.generation != current.load(Ordering::Relaxed) {
                                return;
                            }
                            let model = app.get_tiles();
                            if let Some(mut t) = model.row_data(job.index) {
                                if let Some(p) = pixels {
                                    let buf =
                                        SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                                            p.as_raw(),
                                            p.width(),
                                            p.height(),
                                        );
                                    t.photo = Image::from_rgba8(buf);
                                } else {
                                    t.failed = true
                                }
                                model.set_row_data(job.index, t);
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        Self { generation, sender }
    }
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
    pub fn enqueue(&self, index: usize, url: &str, local: Option<i32>) {
        if local.is_some() || !url.is_empty() {
            let _ = self.sender.send(Job {
                generation: self.generation.load(Ordering::Relaxed),
                index,
                url: url.into(),
                local,
            });
        }
    }
}
#[cfg(test)]
#[test]
fn embedded_icons_decode() {
    for id in CHIBIS {
        let pixels = catalog::thumbnail(chibi(id).unwrap()).unwrap();
        assert!(pixels.width() <= 192);
    }
}
