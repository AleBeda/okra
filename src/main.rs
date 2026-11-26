use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use ocrauto::pipeline::{self, ocr::tesseract::Tesseract};
use ocrauto::version::LONG_VERSION;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(name = "ocrauto", version = LONG_VERSION, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// OCR one PDF: writes OUTPUT (default: <input>.ocr.pdf) and a .txt next to it.
    Process {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Tesseract language(s), e.g. eng, deu, eng+fra.
        #[arg(short, long, default_value = "eng")]
        lang: String,
        /// Directory with <lang>.traineddata
        /// [default: $TESSDATA_PREFIX, else `tessdata` next to the executable].
        #[arg(long)]
        tessdata: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => println!("ocrauto {LONG_VERSION}"),
        Some(Command::Process {
            input,
            output,
            lang,
            tessdata,
        }) => process(&input, output, &lang, tessdata)?,
    }
    Ok(())
}

fn process(
    input: &Path,
    output: Option<PathBuf>,
    lang: &str,
    tessdata: Option<PathBuf>,
) -> Result<()> {
    let output = output.unwrap_or_else(|| input.with_extension("ocr.pdf"));
    let txt = output.with_extension("txt");
    let tessdata = match tessdata.or_else(|| std::env::var_os("TESSDATA_PREFIX").map(PathBuf::from))
    {
        Some(dir) => dir,
        None => std::env::current_exe()?
            .parent()
            .context("executable has no parent directory")?
            .join("tessdata"),
    };
    let mut engine = Tesseract::new(&tessdata, lang)?;
    let start = Instant::now();
    let summary = pipeline::process(input, &output, &txt, &mut engine, |done, total| {
        eprint!("\rpage {done}/{total}");
        let _ = std::io::stderr().flush();
    })?;
    eprintln!(
        "\r{} pages ({} OCR'd, {} born-digital) in {:.1} s → {}, {}",
        summary.pages,
        summary.ocr_pages,
        summary.born_digital_pages,
        start.elapsed().as_secs_f32(),
        output.display(),
        txt.display()
    );
    Ok(())
}
