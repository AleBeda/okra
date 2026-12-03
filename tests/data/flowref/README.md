Hand-made mermaid references for the flowchart benchmark (`examples/flowchart_eval.rs`,
ADR-0042), drawn from published patents: US 5,913,228 (FIG. 8A/8B; the document is in
`tests/corpus/us/`) and EP 3 614 251 A1 (FIG. 5/23; `tests/corpus/gt/`). Off-page connector
circles are left out; loop-back arrows are included.

From 2026-12-02 (owner's goal: > 95 % correct charts) the references also carry what the scorer
`scripts/flowchart_score.py` checks: the printed box number as the id and at the start of the label
(`n302["302: …"]`; boxes without a number get a word id: `start`, `done`), the box text as
printed (sub- and superscripts flattened: `gbest`), the shape (`{…}` decision, `([…])` terminal,
`[/…/]` data or loop, `[\…/]` off-page connector) and edge labels (`-->|Yes|`). Where the scan
misprints a number, the description's number is used (US8676707 FIG. 5: the decision is step
506, printed like 508). Outcomes written as plain text without a box (US8676707 Fig. 4: `Transaction Denied`, `Transaction Authorized`) are nodes styled without border (`classDef text fill:none,stroke:none`), with their arrows (owner's spot check, 2026-12-03). US8867847 Fig. 31 was dropped on 2026-12-03 (owner): its boxes hold formulas (`SET gbest TO 1`, `Qn ≥ Qn-1?`), not typical of flowcharts; replaced by US8676707 Fig. 4. Block diagrams (from 2026-12-03, owner): a box drawn around boxes is a subgraph holding them; a bus is a node `((…))` joined by plain lines (`---`) to each box on it (the scorer compares what a bus joins, as plain lines between every two of its boxes, since a bus has no text to match); a line without arrowhead is `---` and matches okra's line either way, also where the drawing probably omitted the head (US12008727 Fig. 14: 1440 to 1445); a two-way arrow is `<-->` (scored like a plain line); dashed lines `-.->`, `-.-`, `<-.->` (scored like solid ones), a dashed box `style X stroke-dasharray: 5 5`; repeated lines are repeated (US6061660 Fig. 1: three lines from COMPUTER to HTTP SERVER); the chart's own reference number is its title (`title: 1600`); the figure number belongs to the outer level, not the chart (owner). Spot-checked by the owner on 2026-12-03. The chart-set documents US12008727, US6061660 and US11836240 were cleared for publication by the owner on 2026-12-03.

| reference | document | physical page |
|---|---|---|
| US5913228-fig8a.mmd | tests/corpus/us/US5913228.pdf | 9 (sheet 8) |
| US5913228-fig8b.mmd | tests/corpus/us/US5913228.pdf | 10 (sheet 9) |
| EP3614251A1-fig5.mmd | tests/corpus/gt/EP3614251A1.pdf | 33 |
| EP3614251A1-fig23.mmd | tests/corpus/gt/EP3614251A1.pdf | 55 |
| US8676707-fig2.mmd | tests/corpus/us/US8676707.pdf | 5 (sheet 2) |
| US8676707-fig3.mmd | tests/corpus/us/US8676707.pdf | 6 (sheet 3) |
| US8676707-fig4.mmd | tests/corpus/us/US8676707.pdf | 7 (sheet 4) |
| US8676707-fig5.mmd | tests/corpus/us/US8676707.pdf | 8 (sheet 5) |
| US8676707-fig6.mmd | tests/corpus/us/US8676707.pdf | 9 (sheet 6) |
| US8676707-fig8.mmd | tests/corpus/us/US8676707.pdf | 11 (sheet 8, sideways) |
| US8676707-fig16.mmd | tests/corpus/us/US8676707.pdf | 19 (sheet 16, handwritten numbers) |
| US8867847-fig3.mmd | tests/corpus/us/US8867847.pdf | 11 (sheet 3) |
| US8867847-fig12a.mmd | tests/corpus/us/US8867847.pdf | 20 (sheet 12) |
| US8867847-fig20.mmd | tests/corpus/us/US8867847.pdf | 29 (sheet 21) |
| US8867847-fig22b.mmd | tests/corpus/us/US8867847.pdf | 34 (sheet 26) |
| US12008727-fig3.mmd | tests/corpus/charts/US12008727.pdf | 6 (sheet 3; block diagram, request/response arrow pairs) |
| US12008727-fig4.mmd | tests/corpus/charts/US12008727.pdf | 6 (sheet 3, second figure) |
| US12008727-fig14.mmd | tests/corpus/charts/US12008727.pdf | 15 (sheet 12; two columns) |
| US6061660-fig1.mmd | tests/corpus/charts/US6061660.pdf | 3 (sheet 1; block diagram, two buses) |
| US6061660-fig8.mmd | tests/corpus/charts/US6061660.pdf | 7 (sheet 5; 311 printed twice) |
| US11836240-fig5.mmd | tests/corpus/charts/US11836240.pdf | 8 (sheet 5; nested boxes, bus 556) |
| US11836240-fig16.mmd | tests/corpus/charts/US11836240.pdf | 20 (sheet 17) |

The transcribed charts come from published patent documents; their sources and what each patent
office says about reusing them: [docs/PATENT_SOURCES.md](../../../docs/PATENT_SOURCES.md).
