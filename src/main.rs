mod cli_progress;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use cli_progress::Bars;
use okra::config::{self, Settings};
use okra::fsops::Retry;
use okra::job::{self, Outcome};
use okra::pipeline::{
    self, Summary, engines::Engines, imaging::render::Render, lang::Lang, md::MdName,
};
use okra::sched::{Config, Event, FileId, Scheduler};
use okra::state::State;
use okra::tui;
use okra::version::LONG_VERSION;
use okra::watch::{self, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "okra",
    version = LONG_VERSION,
    about,
    long_about = okra::help_overview!(),
    after_help = concat!(
        okra::help_commands!(),
        "\n\nMore: okra --help. Feedback, bug reports, ideas: https://github.com/AleBeda/okra/issues"
    ),
    after_long_help = concat!(
        okra::help_notes!(),
        "\n\n",
        okra::help_commands!(),
        "\n\nIn the terminal UI press ? for the keys. Short help: okra -h."
    )
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Monitored directory or pattern (~, foo*, foo/*, foo/** inside foo, foo/**/ foo too;
    /// quote it),
    /// repeat for more (highest priority first).
    /// --dir, --cores, --lang, --text and --md-name override the saved settings for this
    /// session only. Except --dir and --settings, these options also work before a command
    /// (okra --text md process X.pdf); the command's own options win.
    #[arg(long = "dir", help_heading = "Terminal UI options")]
    dirs: Vec<PathBuf>,
    /// Worker threads (cores), at most the machine's.
    #[arg(long, help_heading = "Terminal UI options")]
    cores: Option<usize>,
    /// `auto` or one of eng, deu, fra, jpn, kor, chi_sim, chi_tra.
    #[arg(short, long, help_heading = "Terminal UI options")]
    lang: Option<String>,
    /// Text outputs, comma-separated (`none`: only the PDF).
    #[arg(long, value_delimiter = ',', help_heading = "Terminal UI options")]
    text: Option<Vec<TextFormat>>,
    /// File name of the Markdown output.
    #[arg(long, help_heading = "Terminal UI options")]
    md_name: Option<MdName>,
    /// Mermaid charts in the text files: claim trees, flowcharts and block diagrams.
    #[arg(long, help_heading = "Terminal UI options")]
    mermaid: bool,
    /// Leave scanned pages as they are (no straightening, cropping, resizing).
    #[arg(long, help_heading = "Terminal UI options")]
    no_deskew: bool,
    /// Speed or accuracy: `fast` for everyday transcription, `accurate` for archiving (adds
    /// costlier passes: damaged scans read a second time with PaddleOCR) [default: fast].
    #[arg(long, value_enum, help_heading = "Terminal UI options")]
    preset: Option<pipeline::Preset>,
    /// Take the line numbers (margin or gutter) out of the PDF's text, so a passage can be
    /// selected and copied without them; born-digital PDFs are rewritten too (original kept).
    #[arg(long, help_heading = "Terminal UI options")]
    reorder_pdf: bool,
    /// Turn landscape drawing sheets upright in born-digital PDFs and pages with text over a
    /// scan (`/Rotate`; the PDF is rewritten, original kept). Scans are turned anyway.
    #[arg(long, help_heading = "Terminal UI options")]
    turn_sheets: bool,
    /// With --mermaid, in non-patent literature also read the figures of born-digital pages
    /// by OCR to find charts drawn as images (slow: seconds per figure; few charts).
    #[arg(long, help_heading = "Terminal UI options")]
    npl_figure_charts: bool,
    /// Read the chemical structures drawn on scanned pages of patents as SMILES (needs the
    /// chemistry model add-on in the models directory; about 0.2 s a structure).
    #[arg(long, help_heading = "Terminal UI options")]
    smiles: bool,
    /// Read lone display formulas on scanned pages as LaTeX (needs the formula model
    /// add-on in the models directory; about 3 s a formula).
    #[arg(long, help_heading = "Terminal UI options")]
    latex: bool,
    /// Struck and inserted text of marked-up documents as CriticMarkup ({--…--}, {++…++})
    /// instead of ~~…~~ and <ins>…</ins>.
    #[arg(long, help_heading = "Terminal UI options")]
    critic_markup: bool,
    /// Don't watch the folders that aliases, shortcuts and links in a watched directory lead
    /// to (by default they are watched too).
    #[arg(long, help_heading = "Terminal UI options")]
    no_follow_links: bool,
    /// Stitch a folder's collections by its recipes once its documents are converted
    /// (stitch.toml in okra's preferences, okra-stitch.toml in the folder or above it).
    #[arg(long, help_heading = "Terminal UI options")]
    auto_stitch: bool,
    /// With --auto-stitch: move the texts that went into a collection to the folder's
    /// STITCHED subfolder.
    #[arg(long, help_heading = "Terminal UI options")]
    set_aside_stitched: bool,
    /// Check once a day for a newer release of okra (asks api.github.com; off by default).
    #[arg(long, help_heading = "Terminal UI options")]
    check_updates: bool,
    /// Directory for the OCR'd PDF [default: the input file's folder]; relative paths are
    /// relative to each input file's folder (as for the next three).
    #[arg(long, value_name = "DIR", help_heading = "Terminal UI options")]
    pdf_dir: Option<String>,
    /// Directory for the originals, X.ORIG.pdf [default: ORIGINALS].
    #[arg(long, value_name = "DIR", help_heading = "Terminal UI options")]
    originals_dir: Option<String>,
    /// Directory for X.txt [default: the input file's folder].
    #[arg(long, value_name = "DIR", help_heading = "Terminal UI options")]
    txt_dir: Option<String>,
    /// Directory for the Markdown file [default: the input file's folder].
    #[arg(long, value_name = "DIR", help_heading = "Terminal UI options")]
    md_dir: Option<String>,
    /// A log file per PDF, X.okra.log, and the same as JSON, X.okra.json: `summary` (pages,
    /// language, counts, checks, outputs, times) or `detail` (also each page: drawing sheets,
    /// charts, tables) [default: off].
    #[arg(long, value_enum, help_heading = "Terminal UI options")]
    log: Option<job::LogLevel>,
    /// Directory for the per-file logs [default: LOGS].
    #[arg(long, value_name = "DIR", help_heading = "Terminal UI options")]
    log_dir: Option<String>,
    /// Settings file [default: okra/settings.toml in the user's config directory].
    #[arg(long, help_heading = "Terminal UI options")]
    settings: Option<PathBuf>,
    /// State database [default: $OKRA_STATE, else okra/state.sqlite in the user's local
    /// data directory].
    #[arg(long, help_heading = "Terminal UI options")]
    state: Option<PathBuf>,
    /// Directory with <lang>.traineddata and osd.traineddata [default: $TESSDATA_PREFIX,
    /// else `tessdata` next to the executable].
    #[arg(long, help_heading = "Terminal UI options")]
    tessdata: Option<PathBuf>,
    /// Directory with the PaddleOCR models [default: $OKRA_MODELS, else `models` next to
    /// the executable].
    #[arg(long, help_heading = "Terminal UI options")]
    models: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// OCR PDF files in place.
    ///
    /// X.pdf gets a text layer, the original is kept as X.ORIG.pdf, and X.txt (and/or the
    /// Markdown file) is written next to it. Files processed before (state database or
    /// okra's marker in the PDF) are skipped. With --output, one file is written to OUTPUT
    /// instead, without backup or state database.
    Process {
        /// The PDF files (one only with --output).
        #[arg(required = true, value_name = "FILE")]
        input: Vec<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Language: `auto` (detected per document, checked per page), or one of eng, deu,
        /// fra, jpn, kor, chi_sim, chi_tra for every page [default: auto].
        #[arg(short, long)]
        lang: Option<String>,
        /// Directory with <lang>.traineddata and osd.traineddata
        /// [default: $TESSDATA_PREFIX, else `tessdata` next to the executable].
        #[arg(long)]
        tessdata: Option<PathBuf>,
        /// Directory with the PaddleOCR models (Chinese, Japanese, Korean)
        /// [default: $OKRA_MODELS, else `models` next to the executable].
        #[arg(long)]
        models: Option<PathBuf>,
        /// Text outputs, comma-separated; `none` writes only the PDF [default: txt,md].
        #[arg(long, value_delimiter = ',')]
        text: Option<Vec<TextFormat>>,
        /// File name of the Markdown output [default: md].
        #[arg(long)]
        md_name: Option<MdName>,
        /// State database [default: $OKRA_STATE, else okra/state.sqlite in the user's
        /// local data directory].
        #[arg(long)]
        state: Option<PathBuf>,
        /// Worker threads (cores) [default: all; at most the machine's].
        #[arg(long)]
        cores: Option<usize>,
        /// Mermaid charts in the text files: claim trees, flowcharts and block diagrams.
        #[arg(long)]
        mermaid: bool,
        /// Leave scanned pages as they are (no straightening, cropping, resizing).
        #[arg(long)]
        no_deskew: bool,
        /// Speed or accuracy: `fast` (everyday) or `accurate` (archiving: costlier passes,
        /// damaged scans read again) [default: fast].
        #[arg(long, value_enum)]
        preset: Option<pipeline::Preset>,
        /// Take the line numbers (margin or gutter) out of the PDF's text, so a passage can be
        /// selected and copied without them; born-digital PDFs are rewritten too.
        #[arg(long)]
        reorder_pdf: bool,
        /// Turn landscape drawing sheets upright in born-digital PDFs and pages with text over
        /// a scan (`/Rotate`; the PDF is rewritten, original kept). Scans are turned anyway.
        #[arg(long)]
        turn_sheets: bool,
        /// With --mermaid, in non-patent literature also read the figures of born-digital
        /// pages by OCR to find charts drawn as images (slow; few charts).
        #[arg(long)]
        npl_figure_charts: bool,
        /// Read the chemical structures drawn on scanned pages of patents as SMILES (needs
        /// the chemistry model add-on in the models directory; about 0.2 s a structure).
        #[arg(long)]
        smiles: bool,
        /// Read lone display formulas on scanned pages as LaTeX (needs the formula model
        /// add-on in the models directory; about 3 s a formula).
        #[arg(long)]
        latex: bool,
        /// Struck and inserted text of marked-up documents as CriticMarkup ({--…--},
        /// {++…++}) instead of ~~…~~ and <ins>…</ins>.
        #[arg(long)]
        critic_markup: bool,
        /// Directory for the OCR'd PDF [default: the input file's folder]; relative paths are
        /// relative to each input file's folder (as for the next three).
        #[arg(long, value_name = "DIR")]
        pdf_dir: Option<String>,
        /// Directory for the originals, X.ORIG.pdf [default: ORIGINALS].
        #[arg(long, value_name = "DIR")]
        originals_dir: Option<String>,
        /// Directory for X.txt [default: the input file's folder].
        #[arg(long, value_name = "DIR")]
        txt_dir: Option<String>,
        /// Directory for the Markdown file [default: the input file's folder].
        #[arg(long, value_name = "DIR")]
        md_dir: Option<String>,
        /// A log file per PDF, X.okra.log (and X.okra.json): `summary` or `detail` [default:
        /// off].
        #[arg(long, value_enum)]
        log: Option<job::LogLevel>,
        /// Directory for the per-file logs [default: LOGS].
        #[arg(long, value_name = "DIR")]
        log_dir: Option<String>,
        /// No progress bars (the messages stay); off anyway when stderr is not a terminal.
        #[arg(long)]
        no_progress: bool,
    },
    /// Watch directories and OCR new PDF files in place, without the terminal UI.
    ///
    /// Top level only, as `process` does. The first directory has priority: the next one
    /// gets workers only when the ones before it have no work. A DIR can be a pattern
    /// (quote it so the shell leaves it alone): ~ for the home folder, foo* (names
    /// beginning with foo), foo/* (one level under foo), foo/*/* (two levels), foo/** (every
    /// folder inside foo, at any depth, but not foo itself), foo/**/ (the same, and foo
    /// itself; a trailing separator matters only after **: for a plain folder, foo and foo/
    /// are the same); new matching folders are picked up within 30 seconds. Runs until
    /// interrupted (Ctrl-C).
    Watch {
        /// Directories or patterns to watch (~, foo*, foo/*, foo/** inside foo, foo/**/ foo
        /// too; quote patterns),
        /// highest priority first.
        #[arg(required = true, value_name = "DIR")]
        dirs: Vec<PathBuf>,
        /// Language: `auto` or one of eng, deu, fra, jpn, kor, chi_sim, chi_tra
        /// [default: auto].
        #[arg(short, long)]
        lang: Option<String>,
        /// Directory with <lang>.traineddata and osd.traineddata.
        #[arg(long)]
        tessdata: Option<PathBuf>,
        /// Directory with the PaddleOCR models.
        #[arg(long)]
        models: Option<PathBuf>,
        /// Text outputs, comma-separated; `none` writes only the PDF [default: txt,md].
        #[arg(long, value_delimiter = ',')]
        text: Option<Vec<TextFormat>>,
        /// File name of the Markdown output [default: md].
        #[arg(long)]
        md_name: Option<MdName>,
        #[arg(long)]
        state: Option<PathBuf>,
        /// Worker threads (cores) [default: all; at most the machine's].
        #[arg(long)]
        cores: Option<usize>,
        /// Mermaid charts in the text files: claim trees, flowcharts and block diagrams.
        #[arg(long)]
        mermaid: bool,
        /// Leave scanned pages as they are (no straightening, cropping, resizing).
        #[arg(long)]
        no_deskew: bool,
        /// Speed or accuracy: `fast` (everyday) or `accurate` (archiving: costlier passes,
        /// damaged scans read again) [default: fast].
        #[arg(long, value_enum)]
        preset: Option<pipeline::Preset>,
        /// Take the line numbers (margin or gutter) out of the PDF's text, so a passage can be
        /// selected and copied without them; born-digital PDFs are rewritten too.
        #[arg(long)]
        reorder_pdf: bool,
        /// Turn landscape drawing sheets upright in born-digital PDFs and pages with text over
        /// a scan (`/Rotate`; the PDF is rewritten, original kept). Scans are turned anyway.
        #[arg(long)]
        turn_sheets: bool,
        /// With --mermaid, in non-patent literature also read the figures of born-digital
        /// pages by OCR to find charts drawn as images (slow; few charts).
        #[arg(long)]
        npl_figure_charts: bool,
        /// Read the chemical structures drawn on scanned pages of patents as SMILES (needs
        /// the chemistry model add-on in the models directory; about 0.2 s a structure).
        #[arg(long)]
        smiles: bool,
        /// Read lone display formulas on scanned pages as LaTeX (needs the formula model
        /// add-on in the models directory; about 3 s a formula).
        #[arg(long)]
        latex: bool,
        /// Struck and inserted text of marked-up documents as CriticMarkup ({--…--},
        /// {++…++}) instead of ~~…~~ and <ins>…</ins>.
        #[arg(long)]
        critic_markup: bool,
        /// Don't watch the folders that aliases, shortcuts and links in a watched directory
        /// lead to (by default they are watched too).
        #[arg(long)]
        no_follow_links: bool,
        /// Stitch a folder's collections by its recipes once its documents are converted
        /// (stitch.toml in okra's preferences, okra-stitch.toml in the folder or above it).
        #[arg(long)]
        auto_stitch: bool,
        /// With --auto-stitch: move the texts that went into a collection to the folder's
        /// STITCHED subfolder.
        #[arg(long)]
        set_aside_stitched: bool,
        /// Check once a day for a newer release of okra (asks api.github.com).
        #[arg(long)]
        check_updates: bool,
        /// Directory for the OCR'd PDF [default: the input file's folder]; relative paths are
        /// relative to each input file's folder (as for the next three).
        #[arg(long, value_name = "DIR")]
        pdf_dir: Option<String>,
        /// Directory for the originals, X.ORIG.pdf [default: ORIGINALS].
        #[arg(long, value_name = "DIR")]
        originals_dir: Option<String>,
        /// Directory for X.txt [default: the input file's folder].
        #[arg(long, value_name = "DIR")]
        txt_dir: Option<String>,
        /// Directory for the Markdown file [default: the input file's folder].
        #[arg(long, value_name = "DIR")]
        md_dir: Option<String>,
        /// A log file per PDF, X.okra.log (and X.okra.json): `summary` or `detail` [default:
        /// off].
        #[arg(long, value_enum)]
        log: Option<job::LogLevel>,
        /// Directory for the per-file logs [default: LOGS].
        #[arg(long, value_name = "DIR")]
        log_dir: Option<String>,
        /// No progress bars (the messages stay); off anyway when stderr is not a terminal.
        #[arg(long)]
        no_progress: bool,
    },
    /// Stitch several text or Markdown files into one collection file, for upload limits.
    ///
    /// For LLM tools that accept only a few files: the collection starts with a warning that
    /// it is a composite and an index of its documents with the line each begins on; every
    /// document stands between its own BEGIN and END lines naming it. A folder gives its
    /// .md, .md.txt, _md.txt and .txt files; patterns (*.md.txt) work on Windows too. The
    /// output can be .md or .md.txt (for tools that refuse .md uploads); with --max-size it
    /// is split into parts (collection-1.md, collection-2.md, …), each complete in itself.
    ///
    /// With --recipes, each folder given is stitched by its recipes (stitch.toml in okra's
    /// preferences, okra-stitch.toml in the folder or above it): which documents go into
    /// which collection, by their names and the dates in them; the collections are written
    /// in the folder. --explain shows what the recipes would take, and why not the rest.
    Stitch {
        /// The files, folders or patterns to stitch, in this order (with --recipes: folders).
        #[arg(value_name = "FILE")]
        inputs: Vec<PathBuf>,
        /// The collection file.
        #[arg(short, long, default_value = "collection.md")]
        output: PathBuf,
        /// Largest part, e.g. 2MB or 500KB: split the collection into parts no bigger.
        #[arg(long, value_name = "SIZE")]
        max_size: Option<String>,
        /// Also stitch the files LIST names, one per line, after those given (`-`: read the
        /// names from standard input).
        #[arg(long, value_name = "LIST")]
        files_from: Option<PathBuf>,
        /// Stitch each folder given by its recipes; the collections are written in it.
        #[arg(long)]
        recipes: bool,
        /// The recipe file to use instead of stitch.toml in okra's preferences (the folders'
        /// okra-stitch.toml still apply over it).
        #[arg(long, value_name = "FILE")]
        recipe_file: Option<PathBuf>,
        /// With --recipes: show the collections the recipes would make, the files in each
        /// with their dates, and why anything is left out; write nothing.
        #[arg(long)]
        explain: bool,
        /// Print the documents a collection holds, in order, one per line.
        #[arg(long, value_name = "COLLECTION", conflicts_with_all = ["recipes", "files_from", "explain"])]
        list: Option<PathBuf>,
    },
    /// Compare okra's text of a document with another text of it.
    ///
    /// The other text can be a patent office's text layer (a PDF), its XML (EPO, USPTO, WIPO,
    /// OPS full text), a plain text, or another okra output (.txt or .md). Neither side is taken as right: page furniture (running
    /// headers, page and column numbers, margin line numbers left in the text) and okra's
    /// markup are counted but not compared, the words are aligned so that a difference stays
    /// local, and each difference is listed with its page and context. --summary prints only
    /// the summary: paragraph numbers and claims on each side, furniture, agreement and the
    /// differences by kind; --html FILE writes it as a page with charts. --review FILE writes
    /// a page to settle a sample of the differences against the scan.
    Compare {
        /// The first text (usually okra's .txt or .md).
        #[arg(required_unless_present = "pairs")]
        first: Option<PathBuf>,
        /// The second text: a PDF with a text layer, office XML, a .txt, or another okra
        /// output.
        #[arg(required_unless_present = "pairs")]
        second: Option<PathBuf>,
        /// Compare several documents and report them together: a list with one document a
        /// line, `first<TAB>second[<TAB>decisions.json]`, paths relative to the list, `#`
        /// for comments. --html then writes the combined page.
        #[arg(long, value_name = "LIST", conflicts_with_all = ["first", "second", "review", "decisions", "scan", "errors"])]
        pairs: Option<PathBuf>,
        /// Print only the summary, not the differences.
        #[arg(long)]
        summary: bool,
        /// Also write the summary as an HTML page with charts and the list of differences.
        #[arg(long, value_name = "FILE")]
        html: Option<PathBuf>,
        /// Also write a review page: a random sample of the differences, each with both
        /// readings and the snippet of the scan, settled one key at a time; it estimates
        /// each side's errors.
        #[arg(long, value_name = "FILE")]
        review: Option<PathBuf>,
        /// Differences on the review page: a number for a random sample, or `all` for every
        /// difference in reading order.
        #[arg(long, default_value = "100", value_name = "N|all")]
        sample: String,
        /// Samples of each discrepancy pattern on the review page (the same differing words,
        /// `said` → `Said`: each sample then stands for its pattern), or `all`.
        #[arg(long, default_value = "3", value_name = "N|all")]
        per_pattern: String,
        /// PDF with a text layer over the scan, for the review snippets [default: an input
        /// that is a PDF, else okra's output PDF next to its text].
        #[arg(long, value_name = "PDF")]
        scan: Option<PathBuf>,
        /// Decisions saved from the review page: the summary then tells how often each side
        /// was right where they differ and estimates each side's errors.
        #[arg(long, value_name = "JSON")]
        decisions: Option<PathBuf>,
        /// Write the first text's errors, grouped by cause, most frequent first: those judged
        /// wrong with --decisions, else automatic hints (a non-word where the second text has
        /// an English word).
        #[arg(long, value_name = "FILE")]
        errors: Option<PathBuf>,
        /// Compare the drawing sheets too (left out by default: the text of a figure has no
        /// one right form).
        #[arg(long)]
        drawings: bool,
    },
    /// Try okra on two sample patents: copies them into a folder, converts them and opens it.
    ///
    /// The samples are two patents of okra's author, cleared for publication: a scanned US
    /// grant and a born-digital German patent. Each gets an invisible text layer (the
    /// original kept in ORIGINALS), a .txt and a .md file.
    Demo {
        /// The folder for the samples [default: okra-demo in the home folder].
        #[arg(value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// Show the newest crash report and a link to send it as a GitHub issue.
    ///
    /// When okra hits an internal error it writes a report (the error, the backtrace,
    /// okra's version, the OS, the last log entries without file names) in crash-reports/
    /// beside the state database. Nothing is sent: open the link, read the report in the
    /// issue form, and submit it if you agree.
    CrashReport {
        /// Open the link in the browser.
        #[arg(long)]
        open: bool,
        /// State database [default: $OKRA_STATE, else okra/state.sqlite in the user's
        /// local data directory]; the reports are beside it.
        #[arg(long)]
        state: Option<PathBuf>,
    },
    /// Forget files in the state database, so failed and dismissed ones are retried.
    ///
    /// FILE... forgets those files (as originals or as okra's output); --all forgets every
    /// processed, failed and dismissed file. Files okra converted still carry its marker
    /// and stay skipped; to OCR one again, copy its backup X.ORIG.pdf to a new name.
    Forget {
        /// The PDF files to forget (originals or okra's output).
        #[arg(
            required_unless_present = "all",
            conflicts_with = "all",
            value_name = "FILE"
        )]
        files: Vec<PathBuf>,
        /// Forget every processed, failed and dismissed file.
        #[arg(long)]
        all: bool,
        /// State database [default: $OKRA_STATE, else okra/state.sqlite in the user's
        /// local data directory].
        #[arg(long)]
        state: Option<PathBuf>,
    },
}

impl Cli {
    /// `--state`, given after the command or before it.
    fn state_option(&self) -> Option<&PathBuf> {
        let of_command = match &self.command {
            Some(
                Command::Process { state, .. }
                | Command::Watch { state, .. }
                | Command::CrashReport { state, .. }
                | Command::Forget { state, .. },
            ) => state.as_ref(),
            _ => None,
        };
        of_command.or(self.state.as_ref())
    }
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum TextFormat {
    Txt,
    Md,
    None,
}

fn parse_lang(lang: &str) -> Result<Option<Lang>> {
    Ok(match lang {
        "auto" => None,
        code => Some(Lang::from_code(code).with_context(|| {
            format!("unknown language {code} (auto, eng, deu, fra, jpn, kor, chi_sim, chi_tra)")
        })?),
    })
}

/// `--cores`, at most the machine's cores; all of them by default.
fn cores(arg: Option<usize>) -> usize {
    let all = config::available_cores();
    arg.map_or(all, |n| n.min(all)).max(1)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if cli.command.is_some() && (!cli.dirs.is_empty() || cli.settings.is_some()) {
        bail!(
            "--dir and --settings are for the terminal UI (okra without a command); \
             `okra watch` takes its directories after the command"
        );
    }
    // Options before a command apply to it too; the command's own options win.
    let (top_text, top_md_name) = (cli.text.clone(), cli.md_name);
    let text_outputs = move |text: Option<Vec<TextFormat>>, md_name: Option<MdName>| {
        let text = text
            .or_else(|| top_text.clone())
            .unwrap_or(vec![TextFormat::Txt, TextFormat::Md]);
        let md_name = md_name.or(top_md_name).unwrap_or(MdName::Md);
        (
            text.contains(&TextFormat::Txt),
            text.contains(&TextFormat::Md).then_some(md_name),
        )
    };
    let top_lang = cli.lang.clone();
    let lang_of = move |lang: Option<String>| -> Result<Option<Lang>> {
        parse_lang(
            lang.or_else(|| top_lang.clone())
                .as_deref()
                .unwrap_or("auto"),
        )
    };
    if let Ok(p) = state_path(cli.state_option().cloned()) {
        okra::crash::install(p);
    }
    match cli.command {
        None => {
            let progress = okra::startup::Progress::start(okra::version::VERSION);
            let path = cli
                .settings
                .clone()
                .or_else(|| config::config_file("settings.toml"));
            let saved = match &path {
                Some(p) => Settings::load(p)?,
                None => Settings::default(),
            };
            let mut session = saved.clone();
            if !cli.dirs.is_empty() {
                session.dirs = cli.dirs.clone();
            }
            if let Some(n) = cli.cores {
                session.cores = n;
            }
            if let Some(l) = &cli.lang {
                parse_lang(l)?;
                session.language = l.clone();
            }
            if let Some(t) = &cli.text {
                session.txt = t.contains(&TextFormat::Txt);
                session.md = t.contains(&TextFormat::Md);
            }
            if cli.mermaid {
                session.mermaid = true;
            }
            if cli.no_deskew {
                session.deskew = false;
            }
            if let Some(p) = cli.preset {
                session.preset = p;
            }
            if cli.reorder_pdf {
                session.reorder_pdf = true;
            }
            if cli.turn_sheets {
                session.turn_sheets = true;
            }
            if cli.npl_figure_charts {
                session.npl_figure_charts = true;
            }
            if cli.smiles {
                session.smiles = true;
            }
            if cli.latex {
                session.latex = true;
            }
            if cli.critic_markup {
                session.critic_markup = true;
            }
            if cli.no_follow_links {
                session.follow_links = false;
            }
            if cli.auto_stitch {
                session.auto_stitch = true;
            }
            if cli.set_aside_stitched {
                session.set_aside_stitched = true;
            }
            if cli.check_updates {
                session.check_updates = true;
            }
            if let Some(l) = cli.log {
                session.log = l;
            }
            if let Some(m) = cli.md_name {
                session.md_name = m;
            }
            for (arg, field) in [
                (&cli.pdf_dir, &mut session.pdf_dir),
                (&cli.originals_dir, &mut session.orig_dir),
                (&cli.txt_dir, &mut session.txt_dir),
                (&cli.md_dir, &mut session.md_dir),
                (&cli.log_dir, &mut session.log_dir),
            ] {
                if let Some(d) = arg {
                    *field = d.clone();
                }
            }
            let render = Render::start()?;
            let (sched, events) = scheduler(
                cli.tessdata,
                cli.models,
                cli.state,
                tui::options(&session),
                session.effective_cores(),
                render,
            )?;
            let result = tui::run(&sched, &events, session, saved, path.as_deref(), progress);
            // Quit at once (owner): files writing their outputs finish, the pages being read
            // are abandoned rather than waited for (minutes for a Japanese scan on a slow PC).
            sched.quit();
            if let Err(e) = &result {
                eprintln!("okra: {e:#}");
            }
            okra::priority::exit(i32::from(result.is_err()));
        }
        Some(Command::Process {
            input,
            output,
            lang,
            tessdata,
            models,
            text,
            md_name,
            state,
            cores: n,
            mermaid,
            no_deskew,
            preset,
            reorder_pdf,
            turn_sheets,
            npl_figure_charts,
            smiles,
            latex,
            critic_markup,
            pdf_dir,
            originals_dir,
            txt_dir,
            md_dir,
            log,
            log_dir,
            no_progress,
        }) => {
            let outputs = job::Dirs {
                pdf: pdf_dir.or(cli.pdf_dir.clone()).unwrap_or_default(),
                orig: originals_dir
                    .or(cli.originals_dir.clone())
                    .unwrap_or_else(|| job::ORIGINALS.into()),
                txt: txt_dir.or(cli.txt_dir.clone()).unwrap_or_default(),
                md: md_dir.or(cli.md_dir.clone()).unwrap_or_default(),
                log: log_dir
                    .or(cli.log_dir.clone())
                    .unwrap_or_else(|| job::LOGS.into()),
            };
            let log = log.or(cli.log).unwrap_or_default();
            let language = lang_of(lang)?;
            let (txt, md) = text_outputs(text, md_name);
            let (tessdata, models) = (tessdata.or(cli.tessdata), models.or(cli.models));
            let (state, n) = (state.or(cli.state), n.or(cli.cores));
            let (mermaid, no_deskew) = (mermaid || cli.mermaid, no_deskew || cli.no_deskew);
            let preset = preset.or(cli.preset).unwrap_or_default();
            let reorder_pdf = reorder_pdf || cli.reorder_pdf;
            let turn_sheets = turn_sheets || cli.turn_sheets;
            let npl_figure_charts = npl_figure_charts || cli.npl_figure_charts;
            let smiles = smiles || cli.smiles;
            check_addon(
                &okra::pipeline::content::smiles::ADDON,
                smiles,
                models.clone(),
            )?;
            let latex = latex || cli.latex;
            check_addon(
                &okra::pipeline::content::latex::ADDON,
                latex,
                models.clone(),
            )?;
            let critic_markup = critic_markup || cli.critic_markup;
            let render = Render::start()?;
            match output {
                Some(output) => {
                    let [input] = &input[..] else {
                        bail!("--output takes exactly one input file");
                    };
                    let mut engines = engines(tessdata, models)?;
                    let workers = cores(n);
                    process_to(
                        &render,
                        input,
                        &output,
                        txt,
                        md,
                        &mut engines,
                        language,
                        workers,
                        mermaid,
                        !no_deskew,
                        preset,
                        reorder_pdf,
                        turn_sheets,
                        npl_figure_charts,
                        smiles,
                        latex,
                        critic_markup,
                        (log, &outputs),
                        !no_progress,
                    )?
                }
                None => {
                    let opts = job::Options {
                        language,
                        txt,
                        md,
                        retry: Retry::default(),
                        mermaid,
                        deskew: !no_deskew,
                        preset,
                        reorder_pdf,
                        turn_sheets,
                        npl_figure_charts,
                        smiles,
                        latex,
                        critic_markup,
                        log,
                        dirs: outputs,
                    };
                    let (sched, events) =
                        scheduler(tessdata, models, state, opts, cores(n), render)?;
                    for path in &input {
                        sched.enqueue(0, path);
                    }
                    let mut bars = Bars::new(!no_progress);
                    let failed = report_until_idle(&sched, &events, &mut bars);
                    bars.clear();
                    if failed > 0 {
                        bail!("{failed} file(s) failed (details in the state database log)");
                    }
                }
            }
        }
        Some(Command::Compare {
            first,
            second,
            pairs,
            summary,
            html,
            review,
            sample,
            per_pattern,
            scan,
            drawings,
            decisions,
            errors,
        }) => {
            let is_pdf = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
            if let Some(list) = &pairs {
                let pairs = okra::compare::batch::read_list(list)?;
                let pdfium = if pairs.iter().any(|p| is_pdf(&p.first) || is_pdf(&p.second)) {
                    Some(okra::pipeline::imaging::raster::bind_pdfium()?)
                } else {
                    None
                };
                let rows = okra::compare::batch::run(&pairs, pdfium.as_ref(), drawings)?;
                print!("{}", okra::compare::batch::text(&rows));
                if let Some(path) = &html {
                    std::fs::write(path, okra::compare::batch::page(&rows))
                        .with_context(|| format!("cannot write {}", path.display()))?;
                }
                return Ok(());
            }
            let (Some(first), Some(second)) = (first, second) else {
                bail!("compare needs a first and a second text, or --pairs LIST");
            };
            let pdfium = if is_pdf(&first) || is_pdf(&second) || review.is_some() {
                Some(okra::pipeline::imaging::raster::bind_pdfium()?)
            } else {
                None
            };
            let mut c = okra::compare::compare(&first, &second, pdfium.as_ref(), drawings)?;
            if let Some(path) = &decisions {
                let r = okra::compare::decisions::load(path, &c)?;
                if !r.same_comparison {
                    eprintln!(
                        "note: the decisions were saved for another comparison (other texts or okra version); differences matched by number"
                    );
                }
                c.review = Some(r);
            }
            if let Some(path) = &errors {
                let verdicts = c
                    .review
                    .as_ref()
                    .filter(|r| r.same_comparison)
                    .map(|r| r.verdicts.as_slice());
                let (source, spots) = okra::compare::errors::collect(&c, verdicts);
                std::fs::write(
                    path,
                    okra::compare::errors::report(source, &spots, &c.sides[0].label),
                )
                .with_context(|| format!("cannot write {}", path.display()))?;
            }
            if let Some(path) = &html {
                std::fs::write(path, okra::compare::html::page(&c))
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
            if let Some(path) = &review {
                let okra_side = usize::from(!c.sides[0].okra && c.sides[1].okra);
                let scan =
                    okra::compare::scan_for_review(&first, &second, okra_side, scan.as_deref());
                // The other side's own PDF over the same scan, for its words' places.
                let other_pdf = scan.as_ref().and_then(|(p, s)| {
                    let other = if *s == 0 { &second } else { &first };
                    okra::compare::own_pdf(other).filter(|o| o != p)
                });
                if scan.is_none() {
                    eprintln!(
                        "no PDF with a text layer for the snippets: the review page has none (--scan)"
                    );
                }
                let sample =
                    match sample.as_str() {
                        "all" => None,
                        n => Some(n.parse::<usize>().with_context(|| {
                            format!("--sample takes a number or `all`, not `{n}`")
                        })?),
                    };
                let per =
                    match per_pattern.as_str() {
                        "all" => None,
                        n => Some(n.parse::<usize>().ok().filter(|&n| n > 0).with_context(
                            || format!("--per-pattern takes a number above 0 or `all`, not `{n}`"),
                        )?),
                    };
                let page = okra::compare::review::page(
                    &c,
                    scan.as_ref().zip(pdfium.as_ref()).map(|((p, s), pdf)| {
                        okra::compare::review::Scan {
                            path: p.as_path(),
                            side: *s,
                            is_input: p == &first || p == &second,
                            pdfium: pdf,
                            other: other_pdf.as_deref(),
                        }
                    }),
                    sample,
                    per,
                )?;
                std::fs::write(path, page)
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
            if !summary {
                print!("{}", okra::compare::report::differences(&c));
                println!();
            }
            print!("{}", okra::compare::report::summary(&c));
        }
        Some(Command::Stitch {
            inputs,
            output,
            max_size,
            files_from,
            recipes,
            recipe_file,
            explain,
            list,
        }) => {
            if let Some(c) = list {
                let text = std::fs::read_to_string(&c)
                    .with_context(|| format!("cannot read {}", c.display()))?;
                let names = okra::recipes::listed(&text).with_context(|| {
                    format!("{} is not a collection okra stitched", c.display())
                })?;
                for n in names {
                    println!("{n}");
                }
            } else if recipes || recipe_file.is_some() || explain {
                stitch_by_recipes(
                    &inputs,
                    recipe_file.as_deref(),
                    explain,
                    max_size.as_deref(),
                )?;
            } else {
                let mut inputs = inputs;
                if let Some(l) = files_from {
                    let text = if l.as_os_str() == "-" {
                        std::io::read_to_string(std::io::stdin())?
                    } else {
                        std::fs::read_to_string(&l)
                            .with_context(|| format!("cannot read {}", l.display()))?
                    };
                    inputs.extend(
                        text.lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(PathBuf::from),
                    );
                }
                if inputs.is_empty() {
                    bail!("no files to stitch");
                }
                stitch(&inputs, &output, max_size.as_deref())?
            }
        }
        Some(Command::Demo { dir }) => {
            let dir = match dir {
                Some(d) => d,
                None => okra::demo::folder().context("no home folder")?,
            };
            let files = okra::demo::prepare(&dir).map_err(anyhow::Error::msg)?;
            println!(
                "samples in {}; converting them (about a minute)…",
                dir.display()
            );
            let status = std::process::Command::new(std::env::current_exe()?)
                .arg("process")
                .args(&files)
                .args(["--text", "txt,md"])
                .status()?;
            if !status.success() {
                bail!("okra process failed on the samples");
            }
            println!(
                "\nDone. In {}: each PDF now has an invisible text layer (searchable, \
                 the original kept in ORIGINALS), and X.txt and X.md hold its text in reading \
                 order, the Markdown with markers for pages, claims and drawings.",
                dir.display()
            );
            if okra::demo::open(&dir).is_err() {
                println!("(open {} to look at them)", dir.display());
            }
        }
        Some(Command::CrashReport { open, state }) => {
            let dir = okra::crash::dir(&state_path(state.or(cli.state))?);
            let Some(p) = okra::crash::newest(&dir) else {
                println!("no crash report in {}", dir.display());
                return Ok(());
            };
            let text = std::fs::read_to_string(&p)
                .with_context(|| format!("cannot read {}", p.display()))?;
            println!("{}\n", p.display());
            print!("{text}");
            let link = okra::crash::issue_link(&text);
            println!(
                "\nTo send it: open this link, read the report in the form, and submit it if \
                 you agree (a GitHub account is needed; nothing is sent until you do):\n{link}"
            );
            if open {
                okra::demo::open_link(&link)?;
            }
        }
        Some(Command::Forget { files, all, state }) => {
            let state = State::open(&state_path(state.or(cli.state))?)?;
            if all {
                let n = state.forget_all()?;
                state.log(None, "forget", &format!("{n} file record(s) forgotten"))?;
                println!("{n} file record(s) forgotten");
            }
            for f in &files {
                let hash = okra::state::hash_file(f)
                    .with_context(|| format!("cannot read {}", f.display()))?;
                let mut n = state.forget(&hash)?;
                // The file may have been annotated since okra processed it, a version okra
                // never saw (PLAN 31): its identity, by path as the watcher records it
                // (absolute) and by document ID, goes too, or the annotated-document skip
                // would still apply.
                let mut paths = vec![f.display().to_string()];
                paths.extend(std::path::absolute(f).ok().map(|p| p.display().to_string()));
                paths.extend(f.canonicalize().ok().map(|p| p.display().to_string()));
                let doc_id = std::fs::read(f)
                    .ok()
                    .and_then(|b| okra::identity::document_id(&b));
                n += state.forget_identities(&paths, doc_id.as_deref())?;
                let shown = f.display().to_string();
                if n > 0 {
                    // Absolute: a running okra hands the file again by this path.
                    let at = std::path::absolute(f).unwrap_or_else(|_| f.clone());
                    state.log(
                        Some(&at.display().to_string()),
                        "forget",
                        "record forgotten",
                    )?;
                }
                println!(
                    "{shown}: {}",
                    if n > 0 {
                        "forgotten"
                    } else {
                        "not in the state database"
                    }
                );
            }
        }
        Some(Command::Watch {
            dirs,
            lang,
            tessdata,
            models,
            text,
            md_name,
            state,
            cores: n,
            mermaid,
            no_deskew,
            preset,
            reorder_pdf,
            turn_sheets,
            npl_figure_charts,
            smiles,
            latex,
            critic_markup,
            no_follow_links,
            auto_stitch,
            set_aside_stitched,
            check_updates,
            pdf_dir,
            originals_dir,
            txt_dir,
            md_dir,
            log,
            log_dir,
            no_progress,
        }) => {
            let outputs = job::Dirs {
                pdf: pdf_dir.or(cli.pdf_dir.clone()).unwrap_or_default(),
                orig: originals_dir
                    .or(cli.originals_dir.clone())
                    .unwrap_or_else(|| job::ORIGINALS.into()),
                txt: txt_dir.or(cli.txt_dir.clone()).unwrap_or_default(),
                md: md_dir.or(cli.md_dir.clone()).unwrap_or_default(),
                log: log_dir
                    .or(cli.log_dir.clone())
                    .unwrap_or_else(|| job::LOGS.into()),
            };
            let log = log.or(cli.log).unwrap_or_default();
            let (txt, md) = text_outputs(text, md_name);
            let (tessdata, models) = (tessdata.or(cli.tessdata), models.or(cli.models));
            let (state, n) = (state.or(cli.state), n.or(cli.cores));
            let (mermaid, no_deskew) = (mermaid || cli.mermaid, no_deskew || cli.no_deskew);
            let preset = preset.or(cli.preset).unwrap_or_default();
            let reorder_pdf = reorder_pdf || cli.reorder_pdf;
            let turn_sheets = turn_sheets || cli.turn_sheets;
            let npl_figure_charts = npl_figure_charts || cli.npl_figure_charts;
            let smiles = smiles || cli.smiles;
            check_addon(
                &okra::pipeline::content::smiles::ADDON,
                smiles,
                models.clone(),
            )?;
            let latex = latex || cli.latex;
            check_addon(
                &okra::pipeline::content::latex::ADDON,
                latex,
                models.clone(),
            )?;
            let critic_markup = critic_markup || cli.critic_markup;
            let opts = job::Options {
                language: lang_of(lang)?,
                txt,
                md,
                retry: Retry::default(),
                mermaid,
                deskew: !no_deskew,
                preset,
                reorder_pdf,
                turn_sheets,
                npl_figure_charts,
                smiles,
                latex,
                critic_markup,
                log,
                dirs: outputs,
            };
            let (sched, events) =
                scheduler(tessdata, models, state, opts, cores(n), Render::start()?)?;
            let follow = !(no_follow_links || cli.no_follow_links);
            let (mut resolved, mut linked) = okra::dirspec::resolve_linked(&dirs, follow);
            let mut watcher = Watcher::new(resolved.clone(), watch::SETTLE);
            // `forget` log entries from now on hand their files again (`okra forget`).
            let mut forgotten = sched.last_log_id();
            let mut bars = Bars::new(!no_progress);
            for (d, rank) in &resolved {
                bars.println(&format!("watching {} (priority {})", d.display(), rank + 1));
            }
            for l in &linked {
                bars.println(&format!(
                    "  {} through {}",
                    l.spec.display(),
                    l.via.display()
                ));
            }
            let mut names = HashMap::new();
            let mut last_resolve = Instant::now();
            let auto_stitch = auto_stitch || cli.auto_stitch;
            let set_aside = set_aside_stitched || cli.set_aside_stitched;
            let mut stitching = okra::recipes::AutoStitch::default();
            let check_updates = check_updates || cli.check_updates;
            let mut update = check_updates.then(okra::update::check);
            let mut last_check = Instant::now();
            loop {
                // Patterns pick up directories created since (ADR-0039).
                if last_resolve.elapsed() >= watch::RESCAN {
                    last_resolve = Instant::now();
                    let (now, links) = okra::dirspec::resolve_linked(&dirs, follow);
                    for l in links.iter().filter(|l| !linked.contains(l)) {
                        bars.println(&format!(
                            "  {} through {}",
                            l.spec.display(),
                            l.via.display()
                        ));
                    }
                    linked = links;
                    if now != resolved {
                        for (d, rank) in now.iter().filter(|e| !resolved.contains(e)) {
                            bars.println(&format!(
                                "watching {} (priority {})",
                                d.display(),
                                rank + 1
                            ));
                        }
                        watcher.set_dirs(now.clone());
                        resolved = now;
                    }
                }
                watcher.rehand_forgotten(&sched.try_forgotten(&mut forgotten));
                for (rank, path) in watcher.poll(Instant::now()) {
                    sched.enqueue(rank, &path);
                }
                while let Ok(e) = events.try_recv() {
                    if auto_stitch && let Event::Finished { path, outcome, .. } = &e {
                        stitching.note(path, outcome.texts());
                    }
                    print_event(&e, &mut names, &sched, &mut bars);
                }
                if let Some(rx) = &update
                    && let Ok(v) = rx.try_recv()
                {
                    bars.println(&okra::update::notice(&v));
                    update = None;
                }
                if check_updates && last_check.elapsed() >= okra::update::EVERY {
                    last_check = Instant::now();
                    update = Some(okra::update::check());
                }
                if auto_stitch {
                    let status = sched.status();
                    let busy: Vec<&Path> = status.files.iter().map(|f| f.path.as_path()).collect();
                    for dir in stitching.due(&busy) {
                        for line in stitched(&dir, set_aside) {
                            bars.println(&line);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    Ok(())
}

/// `okra stitch` (ADR-0070): the documents read, skipped if they are collections already,
/// stitched into one collection or into parts.
/// Stitches a watched folder by its recipes (`--auto-stitch`): what it did, for the log.
fn stitched(dir: &Path, set_aside: bool) -> Vec<String> {
    let prefs = okra::config::config_file(okra::recipes::FILE);
    match okra::recipes::stitch_folder(dir, prefs.as_deref(), None, set_aside) {
        Err(e) => vec![format!("stitch   {}: {e}", dir.display())],
        Ok(r) => {
            let mut out: Vec<String> = r
                .written
                .iter()
                .map(|(p, n)| format!("stitched {} ({n} document(s))", p.display()))
                .collect();
            out.extend(r.warnings.iter().map(|w| format!("  warning: {w}")));
            if r.moved > 0 {
                out.push(format!(
                    "  {} text(s) moved to {}",
                    r.moved,
                    dir.join(okra::recipes::SET_ASIDE).display()
                ));
            }
            out
        }
    }
}

/// `okra stitch --recipes`: each folder's collections by its recipes (PLAN 39).
fn stitch_by_recipes(
    folders: &[PathBuf],
    recipe_file: Option<&Path>,
    explain: bool,
    max_size: Option<&str>,
) -> Result<()> {
    use okra::recipes;
    if folders.is_empty() {
        bail!("--recipes: name the folders to stitch");
    }
    let prefs = match recipe_file {
        Some(f) => {
            if !f.is_file() {
                bail!("cannot read {}", f.display());
            }
            Some(f.to_path_buf())
        }
        None => okra::config::config_file(recipes::FILE),
    };
    for folder in folders {
        if !folder.is_dir() {
            bail!("{} is not a folder", folder.display());
        }
        let layers = recipes::layers_for(folder, prefs.as_deref()).map_err(anyhow::Error::msg)?;
        let r = recipes::Recipes::layered(layers.iter().map(|(_, f)| f));
        if r.list.is_empty() {
            bail!(
                "{}: no recipes (write {} or {} in the folder; see docs/stitch-recipes-example.toml)",
                folder.display(),
                prefs
                    .as_deref()
                    .map_or_else(|| recipes::FILE.to_string(), |p| p.display().to_string()),
                recipes::FOLDER_FILE
            );
        }
        if !explain {
            let max = match max_size {
                Some(s) => Some(
                    okra::stitch::parse_size(s).with_context(|| format!("bad --max-size {s}"))?,
                ),
                None => None,
            };
            let r = recipes::stitch_folder(folder, prefs.as_deref(), max, false)
                .map_err(anyhow::Error::msg)?;
            for (p, n) in &r.written {
                println!("{}: {n} document(s)", p.display());
            }
            for p in &r.unchanged {
                println!("{}: unchanged", p.display());
            }
            for (o, why) in &r.skipped {
                println!("{}: not written ({why})", folder.join(o).display());
            }
            for w in &r.warnings {
                eprintln!("warning: {w}");
            }
            continue;
        }
        let sources = recipes::sources(folder, &r.dates);
        println!("{}", folder.display());
        for (p, _) in &layers {
            println!("  recipes: {}", p.display());
        }
        println!("  dates: {}; days: {}", r.dates.join(", "), r.days);
        for o in &recipes::plan(&sources, &r) {
            match &o.skipped {
                Some(why) => println!("  {}: not written ({why})", o.recipe),
                None => {
                    println!("  {}", o.output);
                    for &i in &o.files {
                        let s = &sources[i];
                        let date = s
                            .date
                            .map_or_else(|| "          ".into(), |d| d.to_string());
                        println!("    {date}  {}", s.name);
                    }
                }
            }
            for n in &o.notes {
                println!("    left out: {n}");
            }
            for w in &o.warnings {
                println!("    warning: {w}");
            }
        }
    }
    Ok(())
}

fn stitch(inputs: &[PathBuf], output: &Path, max_size: Option<&str>) -> Result<()> {
    use okra::stitch;
    let max = match max_size {
        Some(s) => Some(stitch::parse_size(s).with_context(|| format!("bad --max-size {s}"))?),
        None => None,
    };
    let paths = stitch::expand(inputs);
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (parts, skipped) = stitch::build(&paths, output, max, &date)
        .with_context(|| "cannot read the files to stitch")?;
    for p in &skipped {
        eprintln!("skipped  {} (a collection already)", p.display());
    }
    if parts.is_empty() {
        bail!("no files to stitch");
    }
    for (target, _, _) in &parts {
        if paths.iter().any(|p| p == target) {
            bail!("{} is one of the files to stitch", target.display());
        }
    }
    for (target, text, n) in parts {
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&target, &text)
            .with_context(|| format!("cannot write {}", target.display()))?;
        println!(
            "{}: {n} document(s), {:.1} KB",
            target.display(),
            text.len() as f64 / 1000.0
        );
        if max.is_some_and(|x| text.len() > x) {
            eprintln!("  (larger than --max-size: one document alone is bigger)");
        }
    }
    Ok(())
}

fn scheduler(
    tessdata: Option<PathBuf>,
    models: Option<PathBuf>,
    state: Option<PathBuf>,
    opts: job::Options,
    cores: usize,
    render: Render,
) -> Result<(Scheduler, Receiver<Event>)> {
    let engines = engines(tessdata, models)?;
    let state_file = state_path(state)?;
    let state = State::open(&state_file)?;
    let config = Config {
        cap: cores,
        opts,
        tessdata: engines.tessdata,
        models: engines.models,
        pages: Some(okra::resume::dir(&state_file)),
        read_page: pipeline::page,
    };
    Ok(Scheduler::start(config, state, render))
}

/// Prints one event; returns true if a file failed for good.
fn print_event(
    e: &Event,
    names: &mut HashMap<FileId, String>,
    _sched: &Scheduler,
    bars: &mut Bars,
) -> bool {
    let name =
        |id: &FileId, names: &HashMap<FileId, String>| names.get(id).cloned().unwrap_or_default();
    match e {
        Event::Queued { id, path, rank } => {
            names.insert(*id, path.display().to_string());
            bars.queued();
            bars.println(&format!(
                "queued   {} (priority {})",
                path.display(),
                rank + 1
            ));
        }
        Event::Prepared {
            id,
            pages,
            ocr_pages,
            resumed,
        } => {
            bars.started(*pages);
            let resumed = if *resumed > 0 {
                format!("; {resumed} read before, kept")
            } else {
                String::new()
            };
            bars.println(&format!(
                "started  {} ({pages} pages, {ocr_pages} to OCR{resumed})",
                name(id, names)
            ));
        }
        Event::PageDone { id, done, total } => {
            bars.page(&name(id, names), *done, *total);
        }
        Event::Retrying { id, error } => {
            bars.println(&format!("retrying {}: {error}", name(id, names)));
        }
        Event::Removed { id, path } => {
            names.remove(id);
            bars.finished();
            bars.println(&format!("removed  {}", path.display()));
        }
        Event::Finished {
            id,
            path,
            outcome,
            times,
        } => {
            names.remove(id);
            bars.finished();
            let took = times
                .map(|t| format!("  {}", t.describe()))
                .unwrap_or_default();
            match &**outcome {
                Outcome::Replaced {
                    summary, backup, ..
                } => {
                    bars.println(&format!("done     {}{took}", path.display()));
                    report(summary, None, bars);
                    bars.println(&format!(
                        "  text layer added; original kept as {}",
                        backup.display()
                    ));
                }
                Outcome::TextOnly { summary, .. } => {
                    bars.println(&format!("done     {}{took}", path.display()));
                    report(summary, None, bars);
                    bars.println(if summary.pages == 0 {
                        "  Word file unchanged, text files written"
                    } else {
                        "  born-digital: PDF unchanged, text files written"
                    });
                }
                Outcome::SavedAside { summary, aside, .. } => {
                    bars.println(&format!("done     {}{took}", path.display()));
                    report(summary, None, bars);
                    bars.println(&format!(
                        "  the file is open in another program: left unchanged, OCR'd version saved \
                         as {}; it replaces the file once that is closed (watched folders: by \
                         itself; else process the file again)",
                        aside.display()
                    ));
                }
                Outcome::SwappedIn { backup, from } => bars.println(&format!(
                    "done     {}: OCR'd version {} put in place (no OCR needed); original kept as {}",
                    path.display(),
                    from.display(),
                    backup.display()
                )),
                Outcome::Skipped(why) => {
                    bars.println(&format!("skipped  {}: {}", path.display(), why.explain()))
                }
                Outcome::Failed { error, attempts } => {
                    bars.println(&format!(
                        "FAILED   {} after {attempts} attempts: {error}",
                        path.display()
                    ));
                    return true;
                }
            }
        }
    }
    false
}

/// Prints events until the scheduler is idle; returns the number of failed files.
fn report_until_idle(sched: &Scheduler, events: &Receiver<Event>, bars: &mut Bars) -> usize {
    let mut names = HashMap::new();
    let mut failed = 0;
    loop {
        match events.recv_timeout(Duration::from_millis(200)) {
            Ok(e) => failed += print_event(&e, &mut names, sched, bars) as usize,
            Err(_) if sched.status().files.is_empty() => {
                // Drain what's left.
                while let Ok(e) = events.try_recv() {
                    failed += print_event(&e, &mut names, sched, bars) as usize;
                }
                return failed;
            }
            Err(_) => {}
        }
    }
}

fn beside_exe(name: &str) -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("executable has no parent directory")?
        .join(name))
}

/// An option asked for on the command line (`--smiles`, `--latex`) without its model add-on
/// in place: in a terminal, okra offers to install a copy it finds or to download it (PLAN
/// 51); otherwise, or when declined or failed, an error before any file, saying where it
/// belongs (`Addon::problem`). The terminal UI instead logs it as a warning and asks there
/// (`tui`).
fn check_addon(
    addon: &'static okra::addon::Addon,
    wanted: bool,
    models: Option<PathBuf>,
) -> Result<()> {
    use std::io::IsTerminal as _;
    let models = models_dir(models)?;
    if !wanted || addon.available(&models) {
        return Ok(());
    }
    if std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
        let offer = okra::addon::offer(addon, &models);
        eprint!("{} [y/N] ", offer.question(&models));
        let mut answer = String::new();
        let _ = std::io::stdin().read_line(&mut answer);
        if answer.trim().eq_ignore_ascii_case("y") {
            if offer.source.is_none() {
                eprintln!("downloading …");
            }
            match okra::addon::install(addon, &models, offer.source.as_ref()) {
                Ok(msg) => {
                    eprintln!("{msg}.");
                    return Ok(());
                }
                Err(e) => eprintln!("could not install the add-on: {e:#}"),
            }
        }
    }
    if let Some(p) = addon.problem(&models) {
        bail!("{}\n  Or run without {}.", p.join("\n  "), addon.option);
    }
    Ok(())
}

/// `--models`, `$OKRA_MODELS`, else `models` next to the executable.
fn models_dir(models: Option<PathBuf>) -> Result<PathBuf> {
    match models.or_else(|| std::env::var_os("OKRA_MODELS").map(PathBuf::from)) {
        Some(dir) => Ok(dir),
        None => beside_exe("models"),
    }
}

fn engines(tessdata: Option<PathBuf>, models: Option<PathBuf>) -> Result<Engines> {
    let env = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let tessdata = match tessdata.or_else(|| env("TESSDATA_PREFIX")) {
        Some(dir) => dir,
        None => beside_exe("tessdata")?,
    };
    Ok(Engines::new(tessdata, models_dir(models)?))
}

/// `--state`, `$OKRA_STATE`, else the local data directory (macOS `~/Library/Application
/// Support`, Windows `%LOCALAPPDATA%`; settings arrive in Phase 7).
fn state_path(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = arg.or_else(|| std::env::var_os("OKRA_STATE").map(PathBuf::from)) {
        return Ok(p);
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    Ok(base
        .context("no local data directory; use --state")?
        .join("okra")
        .join("state.sqlite"))
}

fn report(summary: &Summary, seconds: Option<f32>, bars: &Bars) {
    let time = seconds.map(|s| format!(" in {s:.1} s")).unwrap_or_default();
    // A Word file has no pages (ADR-0153).
    let pages = if summary.pages == 0 {
        "a Word file, read directly".to_string()
    } else {
        format!(
            "{} pages ({} OCR'd, {} born-digital)",
            summary.pages, summary.ocr_pages, summary.born_digital_pages
        )
    };
    bars.println(&format!(
        "  {pages}{time}; language {} ({})",
        summary.language.lang,
        summary.language.evidence.join("; ")
    ));
    for n in &summary.numbering {
        bars.println(&format!("  check the text: {n}"));
    }
    if summary.reordered_pages > 0 {
        bars.println(&format!(
            "  line numbers no longer text on {} born-digital pages (--reorder-pdf)",
            summary.reordered_pages
        ));
    }
    if summary.turned_pages > 0 {
        bars.println(&format!(
            "  {} born-digital drawing sheets turned upright (--turn-sheets)",
            summary.turned_pages
        ));
    }
    if summary.signed_not_turned > 0 {
        bars.println(&format!(
            "  {} drawing sheets not turned: the PDF is digitally signed",
            summary.signed_not_turned
        ));
    }
    if summary.overlay_pages > 0 {
        bars.println(&format!(
            "  {} pages with text drawn over an image (an edrex file's edits, a drawing's labels): merged with the OCR",
            summary.overlay_pages
        ));
    }
    if !summary.other_languages.is_empty() {
        let pages: Vec<String> = summary
            .other_languages
            .iter()
            .map(|(p, l)| format!("p{p} {l}"))
            .collect();
        bars.println(&format!(
            "  pages in another language: {}",
            pages.join(", ")
        ));
    }
}

/// One file to a separate output, no backup or state database (tests, trials).
/// `okra process FILE -o OUT`: the pipeline's stages with the pages OCR'd on `workers`
/// threads, each with its own engines (one ONNX Runtime thread each, as the scheduler).
#[allow(clippy::too_many_arguments)]
fn process_to(
    render: &Render,
    input: &Path,
    output: &Path,
    txt: bool,
    md: Option<MdName>,
    engines: &mut Engines,
    language: Option<Lang>,
    workers: usize,
    mermaid: bool,
    deskew: bool,
    preset: pipeline::Preset,
    reorder_pdf: bool,
    turn_sheets: bool,
    npl_figure_charts: bool,
    smiles: bool,
    latex: bool,
    critic_markup: bool,
    log: (job::LogLevel, &job::Dirs),
    show_progress: bool,
) -> Result<()> {
    let started_at = chrono::Local::now();
    let mut bars = Bars::new(show_progress);
    let name = input.display().to_string();
    let txt = txt.then(|| output.with_extension("txt"));
    let md = md.map(|m| m.path(output));
    let start = Instant::now();
    // A Word file: its text files only, read directly (ADR-0153).
    if pipeline::docx::is_docx(input) {
        let summary = pipeline::docx_text(input, txt.as_deref(), md.as_deref(), critic_markup)?;
        report(&summary, Some(start.elapsed().as_secs_f32()), &bars);
        let texts: Vec<PathBuf> = [txt, md].into_iter().flatten().collect();
        let written: Vec<String> = texts.iter().map(|p| p.display().to_string()).collect();
        bars.println(&format!("  → {}", written.join(", ")));
        let outcome = job::Outcome::TextOnly { summary, texts };
        return write_file_log(input, output, &outcome, start, started_at, log, &bars);
    }
    let mut plan = pipeline::plan(render, input, engines, language)?;
    plan.mermaid = mermaid;
    plan.deskew = deskew;
    plan.preset = preset;
    plan.reorder_pdf = reorder_pdf;
    plan.turn_sheets = turn_sheets;
    plan.npl_figure_charts = npl_figure_charts;
    plan.smiles = smiles;
    plan.latex = latex;
    plan.critic_markup = critic_markup;
    let planned = start.elapsed();
    let total = plan.info.pages();
    // Time per page, summed over the workers: in the OCR engines, and in all.
    let page_times = std::sync::Mutex::new((Duration::ZERO, Duration::ZERO));
    bars.queued();
    bars.started(total);
    let bars = &bars;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<Option<Result<pipeline::Page>>>> =
        std::sync::Mutex::new((0..total).map(|_| None).collect());
    let threads = workers.min(total).max(1);
    let paddle = okra::pipeline::engines::PaddlePool::for_workers(engines.models.clone(), threads);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut engines = Engines::with_paddle(
                    engines.tessdata.clone(),
                    engines.models.clone(),
                    paddle.clone(),
                );
                let mut busy = Duration::ZERO;
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= total {
                        let mut t = page_times.lock().unwrap();
                        t.0 += engines.ocr_time;
                        t.1 += busy;
                        break;
                    }
                    let page_start = Instant::now();
                    let page = pipeline::page(render, &plan, i, &mut engines);
                    busy += page_start.elapsed();
                    results.lock().unwrap()[i] = Some(page);
                    bars.page(
                        &name,
                        done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
                        total,
                    );
                }
            });
        }
    });
    let pages = results
        .into_inner()
        .unwrap()
        .into_iter()
        .enumerate()
        .map(|(i, r)| r.unwrap_or_else(|| bail!("page {} not processed", i + 1)))
        .collect::<Result<Vec<_>>>()?;
    let paged = start.elapsed();
    let summary = pipeline::assemble(&plan, pages, output, txt.as_deref(), md.as_deref())?;
    render.close(input);
    bars.clear();
    report(&summary, Some(start.elapsed().as_secs_f32()), bars);
    let (ocr, busy) = page_times.into_inner().unwrap();
    bars.println(&format!(
        "  time: planning {:.1} s, pages {:.1} s ({threads} workers; summed over them: OCR {:.1} s, \
         the rest {:.1} s), writing {:.1} s",
        planned.as_secs_f32(),
        (paged - planned).as_secs_f32(),
        ocr.as_secs_f32(),
        busy.saturating_sub(ocr).as_secs_f32(),
        (start.elapsed() - paged).as_secs_f32()
    ));
    let written: Vec<String> = [Some(output), txt.as_deref(), md.as_deref()]
        .into_iter()
        .flatten()
        .map(|p| p.display().to_string())
        .collect();
    bars.println(&format!("  → {}", written.join(", ")));
    // The per-file log, next to the output (its log folder), as for a file done in place.
    let texts: Vec<PathBuf> = [txt, md].into_iter().flatten().collect();
    let outcome =
        if summary.ocr_pages == 0 && summary.reordered_pages == 0 && summary.turned_pages == 0 {
            job::Outcome::TextOnly { summary, texts }
        } else {
            job::Outcome::Replaced {
                summary,
                backup: input.to_path_buf(),
                texts,
                output: output.to_path_buf(),
            }
        };
    write_file_log(input, output, &outcome, start, started_at, log, bars)
}

/// The per-file log of a file done with `--output`, in the output's log folder.
fn write_file_log(
    input: &Path,
    output: &Path,
    outcome: &job::Outcome,
    start: Instant,
    started_at: chrono::DateTime<chrono::Local>,
    log: (job::LogLevel, &job::Dirs),
    bars: &Bars,
) -> Result<()> {
    if log.0 == job::LogLevel::Off {
        return Ok(());
    }
    let times = job::Times {
        work: start.elapsed(),
        total: start.elapsed(),
        detected: started_at,
        started: started_at,
    };
    let text = job::file_log(input, Some(outcome), None, Some(times), log.0);
    let json = job::file_json(input, Some(outcome), None, Some(times), log.0);
    let target = job::log_path(output, log.1);
    for (target, body) in [(job::json_path(&target), json), (target.clone(), text)] {
        job::write_log_at(&target, &body)
            .with_context(|| format!("cannot write {}", target.display()))?;
    }
    bars.println(&format!(
        "  log → {} (and {})",
        target.display(),
        job::json_path(&target).display()
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The crash hook writes beside this database, where `okra crash-report` looks.
    #[test]
    fn the_state_option_counts_after_the_command_too() {
        let state = |args: &[&str]| {
            let cli = Cli::try_parse_from([&["okra"], args].concat()).unwrap();
            cli.state_option().map(|p| p.display().to_string())
        };
        for command in [
            &["process", "x.pdf"][..],
            &["watch", "dir"],
            &["crash-report"],
            &["forget", "x.pdf"],
        ] {
            assert_eq!(state(command), None);
            let after = [command, &["--state", "a"]].concat();
            assert_eq!(state(&after).as_deref(), Some("a"), "{command:?}");
            let before = [&["--state", "b"], command].concat();
            assert_eq!(state(&before).as_deref(), Some("b"), "{command:?}");
            let both = [&["--state", "b"], &after[..]].concat();
            assert_eq!(state(&both).as_deref(), Some("a"), "{command:?}");
        }
        assert_eq!(state(&["--state", "b"]).as_deref(), Some("b"));
    }
}
