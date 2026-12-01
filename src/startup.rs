//! Signs of life while the terminal UI starts (owner): `okra 0.7.1: starting` at once, a dot
//! every half second, and the name of a step that is still running after 0.3 s (so fast
//! steps never show). The line is cleared when the UI takes the screen. With
//! `OKRA_STARTUP_TIMES=1` each step's duration is printed instead of clearing the line, to
//! see where the seconds go on a slow machine.

use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A step is named once it has run this long.
const NAME_AFTER: Duration = Duration::from_millis(300);
/// One dot per this much time.
const DOT_EVERY: Duration = Duration::from_millis(500);

struct State {
    /// The current step, when it started, whether its name is printed.
    step: Option<(&'static str, Instant, bool)>,
    /// Finished steps and their durations.
    done: Vec<(&'static str, Duration)>,
}

pub struct Progress {
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    times: bool,
    start: Instant,
}

impl Progress {
    /// Starts printing to stderr, if stderr is a terminal (otherwise does nothing).
    pub fn start(version: &str) -> Progress {
        let state = Arc::new(Mutex::new(State {
            step: None,
            done: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let times = std::env::var_os("OKRA_STARTUP_TIMES").is_some();
        let thread = std::io::stderr().is_terminal().then(|| {
            eprint!("okra {version}: starting");
            let _ = std::io::stderr().flush();
            let (state, stop) = (state.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut last_dot = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                    let mut out = String::new();
                    if let Some((name, since, shown)) = state.lock().unwrap().step.as_mut()
                        && !*shown
                        && since.elapsed() >= NAME_AFTER
                    {
                        *shown = true;
                        out.push_str(&format!(" {name}"));
                    }
                    if last_dot.elapsed() >= DOT_EVERY {
                        last_dot = Instant::now();
                        out.push('.');
                    }
                    if !out.is_empty() {
                        eprint!("{out}");
                        let _ = std::io::stderr().flush();
                    }
                }
            })
        });
        Progress {
            state,
            stop,
            thread,
            times,
            start: Instant::now(),
        }
    }

    /// A new step begins (the previous one ends).
    pub fn step(&self, name: &'static str) {
        let mut s = self.state.lock().unwrap();
        if let Some((prev, since, _)) = s.step.take() {
            s.done.push((prev, since.elapsed()));
        }
        s.step = Some((name, Instant::now(), false));
    }

    /// Stops the dots and clears the line (or prints the step times), before the UI takes
    /// the screen.
    pub fn finish(mut self) {
        self.step("");
        self.stop.store(true, Ordering::Relaxed);
        let Some(thread) = self.thread.take() else {
            return;
        };
        let _ = thread.join();
        if self.times {
            eprintln!();
            for (name, d) in &self.state.lock().unwrap().done {
                eprintln!("  {:>6.2} s  {name}", d.as_secs_f64());
            }
            eprintln!("  {:>6.2} s  in all", self.start.elapsed().as_secs_f64());
        } else {
            eprint!("\r\x1b[2K");
            let _ = std::io::stderr().flush();
        }
    }
}
