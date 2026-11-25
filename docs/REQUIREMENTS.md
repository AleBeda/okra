# Project description

## Goal of the project
An app that automatically performs OCR in batch mode on PDF files that appear in a monitored directory.

## Platforms
The app must run on:
- MacOS 26
- Windows 11 (user mode only, without privileged access)

## UI
The user interface (UI) is a simple TUI that allows adding and deleting directories to be monitored and displays a log of converted files.
The UI also shows a progress bar for each of the files being converted and a global progress bar (estimated from the current speed and the number and length of the files still to be OCRed) for all the batch work known to be done. If new PDF files are added, they should be accounted for in the global progress bar.
The settings in the UI allow capping the number of CPUs/cores to be used for the work.
The settings and the log persist across runs.
A UI feature allows clearing the log.
A UI feature allows clearing the queue.
A UI feature allows clearing the directories being monitored.
The settings (preferences and list of directories to be monitored) can also be initialized in the command line. In this case, the CLI-specified args override the settings being persisted.

## Processing to be performed
Each PDF document being processed should be OCR'ed in its language.
After OCR is complete, the text layer should also be saved in a `*.txt` file with the same basename as the original document. If necessary, this can be performed with a separate library from OCR, unless it's more efficient to do it as a by-product of the OCR process.
Before processing a PDF document, a backup copy should be made in the same directtory, making sure that creation, modification dates and times are identical and permissions are also identical (i.e. should be a clone, other than for the name, which will have a `.ORIG` extension).

## Types of documents
Most PDF documents will be in US English, which can be used as a default if no language can be detected. Other languages that have to be dealt with are German, French, Korean, Japanese, and Chinese (traditional and simplified).
The vast majority of PDF files are patent publications. This can be assumed and optimized for. Howver, there are several types of patent pubblications, paginated in different ways.
Some types of patent publications are formatted in a single column, others in two columns.
Some have paragraph numbers at the beginning of each paragraph; the paragraph numbers are typically enclosed in square brackets and have anything between 2 and 5 digits, with leading zeros. It is very important to report these paragraph nubmers in their correct position in the text layer when OCR is performed.
Some have line numbers, which typically are printed in the left margin for single-column pagination and in the gutter between the columns in two-column pagination.
They layout tends to be fixed for each type of patent publication, which means that there is a small number (probably less than 20) of types.
It is essential that the columns be OCRed in the proper order. The line numbers should not appear in the text layer. However, the page numbers should be in the text layer.

## Task scheduling
Processing should occur in parallel as much as possible, up to the max number of CPUs/cores that are specified.
Parallelism should be used to speed up processing in the first directory being monitored, then the second, etc. A new directory should not be tackled unless there is residual unused parallelism that cannot be otherwise used in any of the higher-ranking directories.
The number of directories being monitored should not be limited, but the code can be optimized assuming that no more than 5 directories will typically be specified. It's OK if performance degrades if many more than 5 directories are being monitored.
Mechanisms should be put in place to avoid re-processing PDF files that have already been processed.

## Technical means

### Language
The OCR engine should be written in Rust.
The TUI should be written preferably in Rust, but it could be in Python (e.g. with Textual) if this greatly simplifies things.

### Libraries
Probably `oxidize-pdf` for OCR, but I am open to suggestions. OCR has to be fast and of highest quality. Quality is more important than fast.
Consider also `oar-ocr`, `kreuzberg`, `ocrs`, and `pdf-inspector`.
Two-column layouts (with line numbers in the central gutter) and single-column layout (with line number in the left margin) must be dealt with correctly.
Probably `anydoc` to extract the text layer after OCR is complete.

### Image processing
Some image processing may be necessary to deal with the two-column pagination.
For instance, the image could be straightened, then the gutters could be identified, and each column could be cropped separately before OCR. This is just an idea.

### Revision control
Everything tracked in Git and pushed to a private GitHub repo.

### Versioning
Three-level semantic versioning, starting with 0.1.0.
Every build has a UI-visible version number and build date+time.

### Project setup
The project directory should be set up as a standard Rust environment.
At the top level, in addition to `src`, `target`, and `tests`, there could be a `docs` and an `examples` directory.

## Project plan
Make a project plan, to be executed in phases, possibly by Sonnet-class or Opus-class LLMs. Recommend the higher-level LLM where needed and the lower-level LLM where sufficient, to save credits. Track progress, so that the project can be continued across LLM instances and over time. Document everything along the way so that no knowledge of the project is lost.

## License
Although initially the GitHub repo is private, eventually it may become public. I would like to provide a permissive license (ideally MIT), but that depends on the libraries that we decide to use.

## Concluding remarks
I expect you to:
- interview me about missing details in this doc, unexpected effects of corner cases, etc.
- challenge me on my assumptions if that can produce a better way to achieve my goal
I can provide examples of PDF documents that are representative of the patent documents that the application is going to face.