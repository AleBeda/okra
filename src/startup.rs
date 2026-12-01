//! Signs of life while the terminal UI starts (owner): `okra 0.7.3: starting` at once and a
//! dot every half second, cleared when the UI takes the screen. Nothing else: on Windows the
//! seconds of a slow start pass before okra runs (measured by the owner; okra's own steps
//! take next to nothing).

use std::io::{IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// One dot per this much time.
const DOT_EVERY: Duration = Duration::from_millis(500);

pub struct Progress {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Progress {
    /// Starts printing to stderr, if stderr is a terminal (otherwise does nothing).
    pub fn start(version: &str) -> Progress {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::io::stderr().is_terminal().then(|| {
            eprint!("okra {version}: starting");
            let _ = std::io::stderr().flush();
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut last_dot = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                    if last_dot.elapsed() >= DOT_EVERY {
                        last_dot = Instant::now();
                        eprint!(".");
                        let _ = std::io::stderr().flush();
                    }
                }
            })
        });
        Progress { stop, thread }
    }

    /// Stops the dots and clears the line, before the UI takes the screen.
    pub fn finish(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
            eprint!("\r\x1b[2K");
            let _ = std::io::stderr().flush();
        }
    }
}
