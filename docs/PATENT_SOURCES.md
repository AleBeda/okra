# Patent documents used in this repository: sources and notices

okra is tested on published patent documents. This repository contains some of them (the public
regression set, `tests/public/`), crops of their pages (`docs/showcase/`), okra's text output
for them (`tests/public/expected/`), and hand-made transcriptions of some of their flowcharts
(`tests/data/flowref/`). They are used to test and demonstrate an OCR tool, unchanged except for
page selection (`pdfseparate` / `pdfunite`) and cropping. This page names their sources and
what each patent office says about reusing its publications.

These notes are a good-faith summary of the offices' published terms, not legal advice. The
inventions remain protected by the patents while in force: reproducing a patent document gives no
licence to use the invention.

## United States: USPTO

Documents: US 5,913,228; US 5,937,170; US 6,049,854; US 8,676,707 B2; US 8,867,847 B2;
US 2010/0282467 A1 (page excerpt); flowchart transcriptions from US 6,061,660, US 11,836,240 B2
and US 12,008,727 B2.

Source: United States Patent and Trademark Office (USPTO); copies from Google Patents.
The USPTO states that, subject to limited exceptions (37 CFR 1.71(d)–(e), 1.84(s)), the text and
drawings of a patent are typically not subject to copyright restrictions; the exceptions are
copyright notices an applicant may include for particular material. None of the documents here
carries such a notice. The USPTO asks to be credited as the source of public-domain information it
publishes.

## Europe: EPO

Documents: EP 3 614 251 A1 (flowchart transcriptions); EP 0 000 017 A1, EP 0 014 057 B1,
EP 0 112 169 A2 and EP 0 197 157 B1 (page excerpts).

Source: European Patent Office (EPO). Published European patent applications and
patents are official publications of the EPO; the EPO's website terms exempt official
publications from the copyright it claims in the rest of its website.

## International (PCT): WIPO

Documents: WO 2024/238178 A1 (page excerpt).

Source: World Intellectual Property Organization (WIPO); copy from Google Patents. The international
application is published by WIPO's International Bureau; WIPO asks that content it publishes be
acknowledged when reused.

## Germany: DPMA

Documents: DE 103 13 645 B4; DE 1 952 862 A1 (page excerpt).

Source: Deutsches Patent- und Markenamt (DPMA). German patent documents are official
publications of the DPMA. Under § 5(2) of the German Copyright Act (UrhG), official works
published in the official interest may be reproduced provided they are not altered and their
source is given; whether patent documents count as such works is not settled here, so the
document is reproduced unchanged and with its source, as that provision requires.

## France: INPI

Documents: FR 3 147 484 A1; FR 2 276 260 A2 and FR 2 418 222 A2 (page excerpts).

Source: Institut national de la propriété industrielle (INPI). The INPI makes French patent
publications available for reuse under its reuse licence, with attribution of the source.

## Taiwan: TIPO

Documents: TW I611548 B (page excerpt).

Source: Intellectual Property Office, Ministry of Economic Affairs, Taiwan (TIPO), patent
publication of 2018. TIPO releases its patent gazettes and specifications as open data (data.gov.tw,
datasets 15983 and 15998) under the Open Government Data License, version 1.0
(<https://data.gov.tw/en/license>), which allows copying and redistribution provided the source is
named. The licence covers what TIPO owns or may sublicense and grants no patent rights.

## China, Japan and Korea

No publication of the Chinese (CNIPA), Japanese (JPO) or Korean (KIPO) patent office is included: we
found no terms that clearly allow redistributing one. The files `CN299000001A_made-up.pdf`,
`JP2099000001A_made-up.pdf` and `KR109999999B1_made-up.pdf` in `tests/public/` follow the layout of
these offices' publications, but their content is invented and every page is marked as a sample. So
is `SAMPLE-1703-European_search_opinion_made-up.pdf`, which follows the layout of a European search
opinion. None of the four comes from, or is endorsed by, a patent office.

## Corrections

If you hold rights in any of these documents and object to its use here, please open an issue on
the repository; it will be removed.
