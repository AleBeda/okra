use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use okra::pipeline::{self, ocr::tesseract::Tesseract};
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
    /// OCR one PDF: writes OUTPUT (default: <input>.ocr.pdf) and the text files next to it.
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
        /// Text outputs, comma-separated; `none` writes only the PDF.
        #[arg(long, value_delimiter = ',', default_value = "txt")]
        text: Vec<TextFormat>,
        /// File name of the Markdown output.
        #[arg(long, default_value = "md")]
        md_name: MdName,
    },
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum TextFormat {
    Txt,
    Md,
    None,
}

/// `X.md`, `X.md.txt` or `X_md.txt` (for tools that refuse `.md` uploads).
#[derive(Clone, Copy, ValueEnum)]
enum MdName {
    #[value(name = "md")]
    Md,
    #[value(name = "md.txt")]
    MdTxt,
    #[value(name = "_md.txt")]
    UnderscoreMdTxt,
}

impl MdName {
    /// The Markdown path for the output PDF `pdf`.
    fn path(self, pdf: &Path) -> PathBuf {
        let stem = pdf.with_extension("");
        let mut name = stem.into_os_string();
        name.push(match self {
            MdName::Md => ".md",
            MdName::MdTxt => ".md.txt",
            MdName::UnderscoreMdTxt => "_md.txt",
        });
        PathBuf::from(name)
    }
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
            text,
            md_name,
        }) => process(&input, output, &lang, tessdata, &text, md_name)?,
    }
    Ok(())
}

fn process(
    input: &Path,
    output: Option<PathBuf>,
    lang: &str,
    tessdata: Option<PathBuf>,
    text: &[TextFormat],
    md_name: MdName,
) -> Result<()> {
    let output = output.unwrap_or_else(|| input.with_extension("ocr.pdf"));
    let txt = text
        .contains(&TextFormat::Txt)
        .then(|| output.with_extension("txt"));
    let md = text
        .contains(&TextFormat::Md)
        .then(|| md_name.path(&output));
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
    let summary = pipeline::process(
        input,
        &output,
        txt.as_deref(),
        md.as_deref(),
        &mut engine,
        |done, total| {
            eprint!("\rpage {done}/{total}");
            let _ = std::io::stderr().flush();
        },
    )?;
    let written: Vec<String> = [Some(&output), txt.as_ref(), md.as_ref()]
        .into_iter()
        .flatten()
        .map(|p| p.display().to_string())
        .collect();
    eprintln!(
        "\r{} pages ({} OCR'd, {} born-digital) in {:.1} s → {}",
        summary.pages,
        summary.ocr_pages,
        summary.born_digital_pages,
        start.elapsed().as_secs_f32(),
        written.join(", ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_names() {
        let pdf = Path::new("dir/US123.ocr.pdf");
        assert_eq!(MdName::Md.path(pdf), Path::new("dir/US123.ocr.md"));
        assert_eq!(MdName::MdTxt.path(pdf), Path::new("dir/US123.ocr.md.txt"));
        assert_eq!(
            MdName::UnderscoreMdTxt.path(pdf),
            Path::new("dir/US123.ocr_md.txt")
        );
    }
}
