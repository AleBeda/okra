//! Progress bars for the command line (`okra process`, `okra watch`): the current file's
//! pages and the total over all files, redrawn in place below the messages (which print
//! above them). Off with `--no-progress`, and when stderr is not a terminal (logs, pipes):
//! then only the messages print.

use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use std::io::IsTerminal;

pub struct Bars {
    multi: MultiProgress,
    file: ProgressBar,
    total: ProgressBar,
    files: u64,
    done: u64,
    shown: bool,
}

impl Bars {
    pub fn new(enabled: bool) -> Bars {
        let shown = enabled && std::io::stderr().is_terminal();
        let target = if shown {
            ProgressDrawTarget::stderr()
        } else {
            ProgressDrawTarget::hidden()
        };
        let multi = MultiProgress::with_draw_target(target);
        let style = |t: &str| {
            ProgressStyle::with_template(t)
                .unwrap_or_else(|_| ProgressStyle::default_bar())
                .progress_chars("█▓░")
        };
        let file = multi.add(
            ProgressBar::new(0).with_style(style("{wide_msg} {bar:30} {pos:>4}/{len:4} pages")),
        );
        let total = multi.add(ProgressBar::new(0).with_style(style(
            "total: {prefix} files {bar:30} {pos:>4}/{len:4} pages · {elapsed_precise} · ETA {eta}",
        )));
        Bars {
            multi,
            file,
            total,
            files: 0,
            done: 0,
            shown,
        }
    }

    /// A message line, above the bars.
    pub fn println(&self, line: &str) {
        if self.shown {
            let _ = self.multi.println(line);
        } else {
            eprintln!("{line}");
        }
    }

    fn files_prefix(&self) {
        self.total
            .set_prefix(format!("{}/{}", self.done, self.files));
    }

    pub fn queued(&mut self) {
        self.files += 1;
        self.files_prefix();
    }

    /// A file's pages became known.
    pub fn started(&mut self, pages: usize) {
        self.total.inc_length(pages as u64);
    }

    /// Page `done` of `total` of the file `name` is done.
    pub fn page(&self, name: &str, done: usize, total: usize) {
        let name = std::path::Path::new(name)
            .file_name()
            .map_or_else(|| name.to_string(), |n| n.to_string_lossy().to_string());
        self.file.set_message(name);
        self.file.set_length(total as u64);
        self.file.set_position(done as u64);
        self.total.inc(1);
    }

    /// A file is done (finished, skipped, failed or removed).
    pub fn finished(&mut self) {
        self.done += 1;
        self.files_prefix();
    }

    /// The bars go; messages stay.
    pub fn clear(&self) {
        self.file.finish_and_clear();
        self.total.finish_and_clear();
    }
}
