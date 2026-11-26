use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use okra::fsops::Retry;
use okra::job::{self, Outcome};
use okra::pipeline::{self, Summary, engines::Engines, lang::Lang, md::MdName, render::Render};
use okra::state::State;
use okra::version::LONG_VERSION;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(name = "okra", version = LONG_VERSION, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// OCR PDFs in place: X.pdf gets a text layer, the original is kept as X.ORIG.pdf, and
    /// X.txt (and/or the Markdown file) is written next to it. Files processed before
    /// (state database or okra's marker in the PDF) are skipped. With --output, one file
    /// is written to OUTPUT instead, without backup or state database.
    Process {
        #[arg(required = true)]
        input: Vec<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Language: `auto` (detected per document, checked per page), or one of eng, deu,
        /// fra, jpn, kor, chi_sim, chi_tra for every page.
        #[arg(short, long, default_value = "auto")]
        lang: String,
        /// Directory with <lang>.traineddata and osd.traineddata
        /// [default: $TESSDATA_PREFIX, else `tessdata` next to the executable].
        #[arg(long)]
        tessdata: Option<PathBuf>,
        /// Directory with the PaddleOCR models (Chinese, Japanese, Korean)
        /// [default: $OKRA_MODELS, else `models` next to the executable].
        #[arg(long)]
        models: Option<PathBuf>,
        /// Text outputs, comma-separated; `none` writes only the PDF.
        #[arg(long, value_delimiter = ',', default_value = "txt")]
        text: Vec<TextFormat>,
        /// File name of the Markdown output.
        #[arg(long, default_value = "md")]
        md_name: MdName,
        /// State database [default: $OKRA_STATE, else okra/state.sqlite in the user's
        /// local data directory].
        #[arg(long)]
        state: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum TextFormat {
    Txt,
    Md,
    None,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => println!("okra {LONG_VERSION}"),
        Some(Command::Process {
            input,
            output,
            lang,
            tessdata,
            models,
            text,
            md_name,
            state,
        }) => {
            let language = match lang.as_str() {
                "auto" => None,
                code => Some(Lang::from_code(code).with_context(|| {
                    format!(
                        "unknown language {code} (auto, eng, deu, fra, jpn, kor, chi_sim, chi_tra)"
                    )
                })?),
            };
            let mut engines = engines(tessdata, models)?;
            let render = Render::start()?;
            let txt = text.contains(&TextFormat::Txt);
            let md = text.contains(&TextFormat::Md).then_some(md_name);
            match output {
                Some(output) => {
                    let [input] = &input[..] else {
                        bail!("--output takes exactly one input file");
                    };
                    process_to(&render, input, &output, txt, md, &mut engines, language)?
                }
                None => {
                    let state = State::open(&state_path(state)?)?;
                    let opts = job::Options {
                        language,
                        txt,
                        md,
                        retry: Retry::default(),
                    };
                    let failed = process_in_place(&render, &input, &opts, &state, &mut engines)?;
                    if failed > 0 {
                        bail!("{failed} file(s) failed (details in the state database log)");
                    }
                }
            }
        }
    }
    Ok(())
}

fn beside_exe(name: &str) -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("executable has no parent directory")?
        .join(name))
}

fn engines(tessdata: Option<PathBuf>, models: Option<PathBuf>) -> Result<Engines> {
    let env = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let tessdata = match tessdata.or_else(|| env("TESSDATA_PREFIX")) {
        Some(dir) => dir,
        None => beside_exe("tessdata")?,
    };
    let models = match models.or_else(|| env("OKRA_MODELS")) {
        Some(dir) => dir,
        None => beside_exe("models")?,
    };
    Ok(Engines::new(tessdata, models))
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

fn progress(done: usize, total: usize) {
    eprint!("\rpage {done}/{total}");
    let _ = std::io::stderr().flush();
}

fn report(summary: &Summary, seconds: f32) {
    eprintln!(
        "\r{} pages ({} OCR'd, {} born-digital) in {seconds:.1} s; language {} ({})",
        summary.pages,
        summary.ocr_pages,
        summary.born_digital_pages,
        summary.language.lang,
        summary.language.evidence.join("; ")
    );
    if !summary.other_languages.is_empty() {
        let pages: Vec<String> = summary
            .other_languages
            .iter()
            .map(|(p, l)| format!("p{p} {l}"))
            .collect();
        eprintln!("  pages in another language: {}", pages.join(", "));
    }
}

/// Processes each file in place; returns the number that failed.
fn process_in_place(
    render: &Render,
    inputs: &[PathBuf],
    opts: &job::Options,
    state: &State,
    engines: &mut Engines,
) -> Result<usize> {
    let mut failed = 0;
    for input in inputs {
        eprintln!("{}", input.display());
        let start = Instant::now();
        match job::run(render, input, opts, state, engines, progress)? {
            Outcome::Replaced { summary, backup } => {
                report(&summary, start.elapsed().as_secs_f32());
                eprintln!("  text layer added; original kept as {}", backup.display());
            }
            Outcome::TextOnly { summary } => {
                report(&summary, start.elapsed().as_secs_f32());
                eprintln!("  born-digital: PDF unchanged, text files written");
            }
            Outcome::Skipped(why) => eprintln!("  skipped: {why:?}"),
            Outcome::Failed { error, attempts } => {
                failed += 1;
                eprintln!("\r  failed after {attempts} attempts: {error}");
            }
        }
    }
    Ok(failed)
}

/// One file to a separate output, no backup or state database (tests, trials).
fn process_to(
    render: &Render,
    input: &Path,
    output: &Path,
    txt: bool,
    md: Option<MdName>,
    engines: &mut Engines,
    language: Option<Lang>,
) -> Result<()> {
    let txt = txt.then(|| output.with_extension("txt"));
    let md = md.map(|m| m.path(output));
    let start = Instant::now();
    let summary = pipeline::process(
        render,
        input,
        output,
        txt.as_deref(),
        md.as_deref(),
        engines,
        language,
        progress,
    )?;
    report(&summary, start.elapsed().as_secs_f32());
    let written: Vec<String> = [Some(output), txt.as_deref(), md.as_deref()]
        .into_iter()
        .flatten()
        .map(|p| p.display().to_string())
        .collect();
    eprintln!("  → {}", written.join(", "));
    Ok(())
}
