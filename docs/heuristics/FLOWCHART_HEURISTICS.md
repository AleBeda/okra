# Flowchart and block-diagram heuristics: what was tried

A record of every heuristic tried for reading flowcharts and block diagrams from drawings, in
the order tried, with its measured effect and whether it was kept (owner, 2026-12-03). Compiled
from the decision records (ADR-0042 … ADR-0094) and the measurements made at the time; no new
tests. Keep it up to date: add a row for every heuristic tried, kept or not.

## How effects were measured

The yardsticks changed over time, so numbers from different eras are not comparable:

- **Until 2026-12-01:** the first 4 hand-made references (`examples/flowchart_eval.rs`) and chart
  counts in the corpus against the owner's approximate counts.
- **From 2026-12-02:** 15 hand-made references (`tests/data/flowref/`) scored by
  `scripts/flowchart_score.py`: boxes found, numbers, texts exact, arrow precision and recall,
  labels, charts entirely right. From 2026-12-03 also per element (box, line, direction, label
  precision and recall) and a failure table (points lost per cause).
- **From 2026-12-02 (evening):** the owner's chart set (7 documents, `scripts/charts.sh`):
  pages with a chart found, against the owner's index.
- **From 2026-12-03:** the chart bench (`scripts/chart_bench.sh`, all 147 documents in about 3
  minutes) and the outgoing-arrow rule over every flowchart (`scripts/chart_rules.py`: boxes short
  of an outgoing arrow; charts complete by the rule), no reference needed.
- The 140-file regression shows what changed in every output; it judges change, not correctness.

"Refs" below means the 15 references unless said otherwise; R = recall, P = precision.

**Reference set changed on 2026-12-03 (owner):** US8867847 Fig. 31 (formula boxes, not typical)
was replaced by US8676707 Fig. 4. All figures in the table and charts below are on the old set;
on the new set the same code scores boxes 93.2 / 93.8 %, lines 96.3 / 85.6 %, direction 100 %,
labels 100 / 73.8 % (P / R). Later rows use the new set.

**Not pursued:** a rule for folded charts (a column jump read as forward, not as a loop): the
owner found no good example; folded charts are rarer than first thought (2026-12-03).

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **Boxes** = enclosed white regions of the slightly dilated ink (≥ 2500 px, not touching the border, not holding other boxes; of two overlapping, the smaller); shape from corners and fill | Boxes and texts mostly right on the first 4 references | Kept (basis) |
| 2 | Word belongs to the box owning most of the white around its letters; numeral or `S310` beside a box = its id | Box texts mostly right | Kept |
| 3 | **Top rule:** the box a connector meets at its top is the target | Does most of the direction work to this day | Kept |
| 4 | Only unambiguous connectors (fan-out or join, source above target) become arrows | High precision, low recall | Replaced by #7 |
| 5 | Filled-arrowhead detection (first try) | Too noisy near boxes and leader lines | Dropped |
| 6 | Acceptance: ≥ 3 boxes, ≥ 2 arrows, ≥ 60 % of boxes connected, half with text | Keeps false charts out | Kept |
| 7 | **Connector tracing:** thinning, segments between ends and junctions, spurs pruned, 4-way junction = crossing; only a line *end* near a box connects; spur-shaped arrowheads mark targets; every source feeds every target | Arrow R 0.19 → 0.53, P 0.47 → 0.62 (4 refs) | Kept |
| 8 | OCR "words" that are line pieces (`|`, `l`, `1`) no longer cleared from connector ink | The main loss of #7 before the fix | Kept |
| 9 | Off-page connector circles (round, ≤ 1 character) dropped with their arrows | Fewer junk boxes | Kept |
| 10 | **Vector charts** for born-digital PDFs: boxes, arrowheads and connectors from the PDF's drawing; outer boxes as subgraphs; bus as links | EP25914918's diagrams read correctly where the pixel reader failed | Kept |
| 11 | **Floating arrows:** a short arrow in the gap between two boxes, touching neither, joins them (arrowhead required) | US8676707 13 → 16 charts; 12 documents gain charts, none lose; without the head requirement, false charts from screenshots | Kept |
| 12 | Drop image charts whose box text is in no language (`whatlang`) | Real charts lost (US8676707 16 → 10, US8867847 13 → 6) | Dropped |
| 13 | Empty boxes read again on their own (diamonds masked to their shape) | Empty boxes in the corpus 283 → 111 | Kept |
| 14 | **Table and grid cells** set aside (boxes with neighbours on two sides; rules between cells are no arrows) | US8867847 13 → 20 charts (owner ~21); a table's false chart removed | Kept |
| 15 | Turn trial for sideways drawing sheets OSD is sure about | Several turned sheets read (US20090037333A1 sheets 21, 23; US8676707 sheet 27) | Kept |
| 16 | Word whose centre lies inside a box belongs to it (acceptance still by the white vote) | Short dense words (`TO`, `OF`) kept in boxes | Kept |
| 17 | Box number repaired from the chart's step sequence (`390` → `320`, median step) | US8867847 Fig. 3 entirely right | Kept; step rule changed by #42 |
| 18 | Box word repaired from the sheet's other words (one letter away); later: never a singular/plural swap | `POQINTS` → `POINTS`; 24 plural swaps undone | Kept |
| 19 | **Box words from the description** (OCR slips to description words, coined words included; SCOWL protects English words; glued words split) | Texts 54.6 → 67.2 % (refs) | Kept |
| 20 | **Box numbers from the description's citations** (context by citation form, rare words weigh more, room in the chain) | Numbers 49.1 → 72.3 % (refs) | Kept |
| 21 | **Arrow labels by a sparse re-reading** of the sheet (only Yes/No/True/False words) | Labels 8.7 → 26.1 % (refs) | Kept |
| 22 | **Straight-line mask** (Hough-style, 24 directions every 7.5°, gaps closed); diamonds from it; connector gaps closed | Boxes 78.4 → 80.4 %, arrow P 85.5 → 93.0 %, R 57.5 → 61.5 % | Kept |
| 23 | Owner's "goes around = feedback" geometry; directions from OCR's raw numbers at tracing time | Rarely applies (loops join above their target, where the top rule is right); raw numbers often a neighbour's | Dropped |
| 24 | Filled-head test "widening behind the line's end"; head by cross-section profile; fixed 2-px erosion | Heads found where there are none; diamonds' corners and labels confused it | Dropped |
| 25 | Filled-head test toward the box, used only when every end enters a top | Safe where used; used everywhere it reversed good arrows | Kept (narrow use); superseded by #27 |
| 26 | **Weak arrows** (top rule only) oriented by the repaired numbers, lower → higher | Fixes upward columns; a wrong number turns a good arrow; refs unchanged | Kept |
| 27 | **Arrowheads by template matching** (4 styles × sizes, oriented at the box; head ink, shaft, white each ≥ 88 %) | Arrow R 61.5 → 62.1 %, labels 29.0 → 30.4 %, P 93.0 → 92.3 % | Kept |
| 28 | **Legibility gate:** charts with < 55 % English or description box words dropped | Sheets of mirrored or garbled text no longer written as charts | Kept |
| 29 | Heads at every line end → fall back to the top rule | EP24819479 sheet 11 kept its chart | Kept |
| 30 | **Arrowheads learned per sheet** from good template matches | Labels 30.4 → 31.9 %; rest unchanged; chart set: one arrow turned | Kept |
| 31 | The white between two parallel arrows (request/response) is no box | Chart set block diagrams 7 → 9/44 | Kept |
| 32 | **Line ends short of another line join it** (T-junctions, merges, crossings drawn with a gap) | Arrow R 62.1 → 65.5 %, P 92.3 → 92.7 %, labels 31.9 → 34.8 %; missing lines 14 → 8 | Kept |
| 33 | **Boxes drawn around boxes** kept as containers (outlined all round), written as subgraphs, labelled by their title | Chart set block diagrams 11 → 16/44; refs boxes 80.4 → 81.0 % (function box 1200) | Kept |
| 34 | **Bus lines** (heads at every end, top rule undecided) as a node; two-way arrows undirected | US11836240 Fig. 5: bus with 8 boxes | Kept |
| 35 | A container's number kept out of the box-number repair | No effect (wrong diagnosis) | Dropped |
| 36 | **Sideways charts on upright sheets** read turned (English pages; chart words mostly not English) | Refs boxes 81.0 → 86.3 %, arrow R 66.1 → 69.5 %; chart set block diagrams 16 → 25/44; 11 legible charts gained in EP1725046B1 | Kept |
| 37 | The same turn trial on non-English pages | Two good German charts turned into garbage | Dropped |
| 38 | Arrowhead matching gives up hopeless placements early | Same results, chart stage about twice as fast | Kept |
| 39 | **Dashed lines**, 1: a second line mask with dash settings | Arrow R about −8 points, P −3 (text and stretched solid lines) | Dropped |
| 40 | Dashed lines, 2: its pieces the solid mask lacks, outside boxes and words | No harm, but no dashed line found | Dropped |
| 41 | Dashed lines, 3: a dash chainer (strict and loose settings) | No score change; a false fan-in of 10 arrows, 7 arrows lost elsewhere | Dropped |
| 42 | Box-number step = the most frequent rise, not the median | US8867847 Fig. 12A numbers back to right | Kept |
| 43 | A line end outside a container never attaches to a box inside it | US11836240 Fig. 5: a bus arrow no longer goes to a part inside PROCESSOR | Kept |
| 44 | Bus nodes hold no boxes, are not re-read as boxes, are not counted as boxes | Junk bus labels gone (`bus1(("23 Fi"))`); a bus no longer a subgraph | Kept |
| 45 | **Rescue:** a box short of an outgoing arrow takes a sourceless network whose loose end lies near it | Refs unchanged; corpus shortfall 581 → 579 (rarely applies) | Kept (harmless) |
| 46 | Line ends attach to the **nearest** box (containers measured to their outline from inside), not the smallest | Refs boxes 88.2 → 88.9 %, line R 74.9 → 75.4 %; chart set flow 41 → 42/50 | Kept |
| 47 | A diamond kept against the white its loop encloses beside it, and that white dropped (bounding-box test) | Fig. 3 +2 decisions, EP Fig. 5 +1 arrow, but every variant broke the sideways Fig. 8 | Dropped |
| 48 | Turn trial also on garbled sheets without an upright chart | Only needed by #47; 10 trials per document instead of 3 | Dropped |
| 49 | **Decisions found geometrically** (owner): sides in 26 directions, 2.5° apart, 20°–50° either way; corners where opposite slopes meet; four in order; ≥ 200 × 100 px; each side's piece covering ≥ 60 % of it; wordless white beside a found diamond dropped | Refs boxes 88.9 → 90.2 %, line R 75.4 → 76.0 %; chart set flow 42 → 43/50 | Kept |
| 50 | **A junction right at a box's outline touches it** (a loop coming back into the line just under the box) | Line R 75.4 → 76.0 %, direction 96.9 → 98.5 %, labels 37.7 → 40.6 %; flowcharts complete by the rule 105 → 116; but a false chart on US5913228 Fig. 1 (a memory diagram) | Kept, restricted by #51 |
| 51 | Junction contacts only on charts with a decision (loops start at decisions) | False Fig. 1 chart gone; refs unchanged; chart set block 26 → 25/44, charts on unlisted pages 14 → 12; complete by the rule 113 → 108 | Kept |
| 52 | **A decision looping back to itself** (`No` → ask again): its network leaves it on one side and comes back on another | Arrow R 75.3 → 76.4 % (refs; the per-element line score ignores loops to the same box) | Kept |
| 53 | **A decision's second answer** (owner's rule: one outgoing arrow per answer): two outgoing arrows, one labelled → the other gets the opposite (`Yes`/`No`, `Y`/`N`, `True`/`False`, written alike) | Labels R 40.6 → 53.6 %, P 93.3 → 94.9 % | Kept |
| 54 | **The answer word at the arrow's corner:** an unlabelled decision arrow takes the one answer word within 130 px of the corner it leaves from (below for a target below, else the side towards it) | Labels R 53.6 → 58.0 %, P 94.9 → 93.0 % | Kept |
| 55 | **The same answer twice** on a decision's two arrows (`Yes` and `y`): the single letter becomes the other answer; corner labels not given to loops back to the decision | Labels R 58.0 → 59.4 %, P 93.0 → 95.3 % | Kept |
| 56 | **Pages of several scanned figures OCR'd:** the drawing-sheet test (≥ 20 % image, < 200 characters) on all the page's images, not the largest | JP7674683B2: 7 drawing pages OCR'd (0 before); KR, CN, TW drawing pages too | Kept |
| 57 | **Drawing sheet from the PDF's own text** on scan-and-text pages, when it has figure labels | JP sheets recognised; without the figure-label condition 194 edrex text pages became "drawing sheets" (caught by the regression) | Kept (with the condition) |
| 58 | **CJK figure labels** (`図`, `도면`, `图`, `圖`, full-width digits) | Figure tags on JP, KR, CN, TW, HK drawing sheets | Kept |
| 59 | A CJK document's scan-and-text page keeps the document's language | Two JP sheets no longer OCR'd as English | Kept |
| 60 | **One chart per figure** on sheets with several labelled figures (regions by column and from label to label; CJK labels head their figure, others sit under it) | JP7674683B2: 13 charts (0 before); chart set flow 43 → 48/50; corpus 31 charts gained, 2 lost; US12008727 Fig. 3 no longer mixed with Fig. 4 | Kept |
| 61 | Figure written as a tag before its chart, not as its title (owner: the figure belongs to the outer level) | Output format only | Kept |
| 62 | **A number inside the box under its text** (read as the text's last word) is the box's number | References (22): numbers 62.1 → 75.9 % with #63, texts 72.2 → 75.6 % | Kept |
| 63 | **Box numbers from the sparse reading** where the page has no word (small isolated numbers beside boxes) | (with #62) | Kept |
| 64 | **JP figures read at twice the resolution** (page rendered at 600 dpi, each figure OCR'd there) | JP7674683B2: boxes 86 → 214, arrows 83 → 152, charts 13 → 16; 2.5× slower on such pages | Kept |
| 65 | **Short arrows OCR read as words kept** (a straight run of ink across 70 % of the "word" makes it a line) | References: line R 71.5 → 83.5 %, P 95.9 → 96.4 % | Kept |
| 66 | **Headless buses** on charts without decisions (≥ 4 boxes, at most half the ends with a head) | No score change; US6061660 Fig. 1 reads as a bus | Kept |
| 67 | **No flowchart on a halftone drawing sheet** (a page mostly mid-grey, a photograph: KIND #21) | WO 2016/001908 sheet 3/7: once its four numerals were read (KIND #24), its labels and dots made a chart of 6 boxes and 8 arrows; none since. No reference chart lies on such a sheet | Kept |
| 68 | **Sheets read without their line art** (KIND #26, #27): the words of boxes and the numbers beside them, from a sparse reading of the letters alone | References (22): boxes found 91.5 → 94.6 %, their numbers 75.4 → 79.0 %, texts 75.6 → 79.2 %, lines R 83.5 → 89.3 %, labels R 62.0 → 64.6 % | Kept |
| 69 | **Lone characters are no box text** when a chart is accepted (`0 1`, a multiplexer's inputs) | US 6 049 854 sheet 11, an adder: once its numerals were read, 16 boxes and 18 arrows; no chart again. No reference chart lost | Kept |
| 70 | **A diamond that holds only its own number is read again** like an empty one, the number kept as its number (ADR-0222) | US 12 008 727 Fig. 14 with `accurate`, whose readings find the number in the corner: `1425: Stored Locally?` instead of `1425`, arrows found 38 → 69 % | Kept |

#49–#51 together: refs boxes 90.2 %, lines P 94.2 % / R 77.2 %, direction 98.5 %, labels 40.6 %;
chart set flow 43/50, block 25/44; 108 of 315 flowcharts complete by the rule. The diamond search
adds about 20 % to the regression's time (chart sheets only). Since 2026-12-25 it works out only once
which sides meet at which corner: the same diamonds on 921 sheets, and one sheet of dense hatching
takes 18 s in all instead of 35 s.

**Reference set extended on 2026-12-03 (owner):** seven charts from the chart set (three block
diagrams), 22 in all, spot-checked by the owner (two-way arrows `<-->`, dashed lines, outcomes
written without a box as text nodes, the chart's own number in the title). On it: boxes 93.2 /
91.5 %, lines 95.4 / 71.1 %, direction 98.9 %, labels 100 / 59.5 % (P / R). Not comparable with
the figures above.

#52–#55 together: arrow R 75.3 → 76.4 %; labels R 40.6 → 59.4 %, P 93.3 → 95.3 %.

## Where it stands

On the 22 references (flowcharts and block diagrams; 2026-12-31, after 0.20.6, `scripts/flowchart_score.py`), in brackets 0.20.6:

| Element | Precision | Recall |
|---|---|---|
| Boxes | 95.9 % (93.2) | 94.6 % (91.5) |
| Lines | 96.7 % (96.4) | 89.3 % (83.5) |
| Direction | 99.0 % (98.9) | 99.0 % (98.9) |
| Labels | 96.2 % (96.1) | 64.6 % (62.0) |

The figures given here for 0.14.0 to 0.20.0 (boxes 93.2 and 92.5 %, lines 97.1 and 86.5 %) were
those of 15 of the 22 charts: the other seven, of the owner's chart set, are not in the
regression's output, from which they were scored.

The corpus regression writes 800 Mermaid charts in 207 files (374 files; at 0.15.0, 732 in 183 of 260; at 0.14.0, 623 in 127 of 195).

## Contributions in pictures

What each heuristic added to the two measures with the longest comparable record (the 15
references, scored the same way since 2026-12-02). Heuristics that changed neither are left out;
the grey bar is a fix to the scorer, not to okra. The label series' first step (#19–21) ends at
24.6 %, the value measured just before #22.

![Arrow recall, heuristic by heuristic](charts/arrow-recall-waterfall.svg)

![Arrow-label recall, heuristic by heuristic](charts/label-recall-waterfall.svg)

## Tools that were not heuristics but changed what we could see

- 11-27: benchmark `examples/flowchart_eval.rs`; `OKRA_DEBUG_FLOWCHART`, `OKRA_DEBUG_FLOWCHART_IMG`.
- 12-02: 15 references and `scripts/flowchart_score.py`; arrowhead contact sheet `OKRA_DEBUG_ARROWS`.
- 12-02: the owner's chart set and `scripts/charts.sh` / `charts_score.py`.
- 12-03: failure split by cause (it showed directions were no longer the bottleneck); network
  image `OKRA_DEBUG_NETS`; failure table (`--causes`); OCR cache and chart bench (regression 36 →
  9 min, chart stage alone in 3 min); per-element precision and recall; outgoing-arrow rule
  (`scripts/chart_rules.py`); `OKRA_CHART_OFF` to switch heuristics off for comparisons.

## Lessons

- **Measure the failure causes before building.** The arrowhead work (#24–#30) was sound but
  addressed 3 of 59 lost arrows; splitting the failures by cause would have shown that first.
- **What okra writes is mostly right; what it misses is the problem** (line P 94 %, R 77 %;
  labels P 95 %, R 59 %).
- **Rules that follow from what a chart is** pay well: a decision has two answers, so one found
  answer gives the other (#53: labels +13 points in one step).
- **Box rules interact with the turn trial** (#47, #48): a change to boxes changes the upright
  reading of a sideways sheet, and so whether it is turned.
- **A heuristic needs a reference that exercises it** before it can be judged (dashed lines,
  #39–#41).

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`)
and where it is implemented now (line numbers as of the commit that last updated this
appendix; later changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | e7f5dc3 | `src/pipeline/content/flowchart.rs:2245` |
| 2 | e7f5dc3 | `src/pipeline/content/flowchart.rs:218` |
| 3 | c60ff1b | `src/pipeline/content/flowchart.rs:834` |
| 6 | e7f5dc3 | `src/pipeline/content/flowchart.rs:93` |
| 7 | c60ff1b | `src/pipeline/content/flowchart.rs:1707` |
| 8 | c60ff1b | `src/pipeline/content/flowchart.rs:450` |
| 9 | c60ff1b | `src/pipeline/content/flowchart.rs:522` |
| 10 | 513b183 | `src/pipeline/content/vflow.rs:208` |
| 11 | 968cc08 | `src/pipeline/content/flowchart.rs:707` |
| 13 | bae7e64 | `src/pipeline/page/charts.rs:358` |
| 14 | 9162044 | `src/pipeline/content/flowchart.rs:626` |
| 15 | 513b183 | `src/pipeline/page/turning.rs:89` |
| 16 | bd3c11e | `src/pipeline/content/flowchart.rs:236` |
| 17 | bd3c11e | `src/pipeline/content/flowchart.rs:652` |
| 18 | 8c634a4 | `src/pipeline/repair/vocabulary.rs:375` |
| 19 | 8c634a4 | `src/pipeline/repair/vocabulary.rs:197` |
| 20 | 8c634a4 | `src/pipeline/repair/step_numbers.rs:43` |
| 21 | 8c634a4 | `src/pipeline/content/flowchart.rs:136` |
| 22 | e31362a | `src/pipeline/content/lines.rs:45` |
| 25 | a0662a6 | `src/pipeline/content/flowchart.rs:825` |
| 26 | a0662a6 | `src/pipeline/content/flowchart.rs:1451` |
| 27 | b024770 | `src/pipeline/content/arrowheads.rs:312` |
| 28 | 4f64f13 | `src/pipeline/repair/vocabulary.rs:158` |
| 29 | 691cd00 | `src/pipeline/content/flowchart.rs:1375` |
| 30 | b024770 | `src/pipeline/content/arrowheads.rs:394` |
| 31 | b024770 | `src/pipeline/content/flowchart.rs:2275` |
| 32 | 691cd00 | `src/pipeline/content/flowchart.rs:1107` |
| 33 | 691cd00 | `src/pipeline/content/flowchart.rs:558` |
| 34 | 691cd00 | `src/pipeline/content/flowchart.rs:35` |
| 36 | 610d00a | `src/pipeline/page/charts.rs:306` |
| 38 | 610d00a | `src/pipeline/content/arrowheads.rs:573` |
| 42 | 691cd00 | `src/pipeline/content/flowchart.rs:667` |
| 43 | 691cd00 | `src/pipeline/content/flowchart.rs:954` |
| 44 | 60b4f9b | `src/pipeline/content/flowchart.rs:561` |
| 45 | 680eb81 | `src/pipeline/content/flowchart.rs:1643` |
| 46 | 680eb81 | `src/pipeline/content/flowchart.rs:989` |
| 49 | f871349 | `src/pipeline/content/diamonds.rs:72` |
| 50 | f871349 | `src/pipeline/content/flowchart.rs:1203` |
| 51 | f871349 | `src/pipeline/content/flowchart.rs:1206` |
| 52 | f871349 | `src/pipeline/content/flowchart.rs:176` |
| 53 | 9e6b112 | `src/pipeline/content/flowchart.rs:1560` |
| 54 | 9e6b112 | `src/pipeline/content/flowchart.rs:1501` |
| 55 | 9e6b112 | `src/pipeline/content/flowchart.rs:1611` |
| 56 | 3de15fc | `src/pipeline/imaging/raster.rs:381` |
| 57 | 3de15fc | `src/pipeline/page/mod.rs:253` |
| 58 | 3de15fc | `src/pipeline/patent/drawings.rs:537` |
| 59 | 3de15fc | `src/pipeline/page/reading.rs:34` |
| 60 | 3de15fc | `src/pipeline/page/charts.rs:121` |
| 61 | fb819de | `src/pipeline/txt/drawings.rs:11` |
| 62 | fb819de | `src/pipeline/content/flowchart.rs:380` |
| 63 | fb819de | `src/pipeline/content/flowchart.rs:1889` |
| 64 | fb819de | `src/pipeline/page/charts.rs:146` |
| 65 | fb819de | `src/pipeline/content/flowchart.rs:611` |
| 66 | fb819de | `src/pipeline/content/flowchart.rs:1387` |
| 67 | 10620ec | `src/pipeline/page/mod.rs:144` |
| 68 | 1b8bc07 | `src/pipeline/page/sheet.rs:41` (`recognize`) |
| 69 | b1c59e3 | `src/pipeline/content/flowchart.rs:600` (`lone_characters`) |
