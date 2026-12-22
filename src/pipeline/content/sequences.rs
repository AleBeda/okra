//! Sequence listings (PLAN 38): the pages of nucleotide and amino-acid sequences that
//! biotech publications carry, in WIPO ST.25's layout: numeric tags (`<210> 1`, `<212> DNA`,
//! `<400> 1`), then the residues, nucleotides in groups of ten with the position of the
//! row's last one at the right (`cgttcttccg aatagcatcg … 60`), amino acids as three-letter
//! codes (`Met Ala Thr`), a coding sequence as codons with their amino acids under them.
//! OCR reads the groups as columns of text and turns `c` into `ce` (`gtttttgtce`): a
//! listing page is read again as rows, its nucleotide rows by Tesseract restricted to their
//! alphabet, its amino-acid codes snapped to the nearest code. Pure; geometry from the OCR
//! words.

use crate::pipeline::ocr::{Line, Word};

/// ST.25's tags (WIPO ST.25, chapter 3: the numeric identifiers).
const TAGS: &[u32] = &[
    110, 120, 130, 140, 141, 150, 151, 160, 170, 210, 211, 212, 213, 220, 221, 222, 223, 300, 301,
    302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 400,
];

/// Words at most on a tag line: `<223> complement: maize AHAS terminator`; a Korean
/// description's paragraph numbered `<210>` runs on for a line or more.
const TAG_WORDS: usize = 12;

/// Rows of residues that make a page part of a listing without any tag on it.
const RESIDUE_ROWS: usize = 5;

/// The three-letter amino-acid codes of ST.25 (table 3), with `Xaa` and the ambiguous ones.
pub const AMINO: &[&str] = &[
    "Ala", "Arg", "Asn", "Asp", "Cys", "Gln", "Glu", "Gly", "His", "Ile", "Leu", "Lys", "Met",
    "Phe", "Pro", "Ser", "Thr", "Trp", "Tyr", "Val", "Xaa", "Asx", "Glx", "Sec", "Pyl",
];

/// The nucleotide letters the rows are read again in: ST.25's `acgtun` (table 1 has ten
/// more for ambiguous bases, `r` `y` `d` …, which a restricted read then takes for `a` and
/// `g`: `aaagdtgctg`, `ctyg`).
pub const NUCLEOTIDES: &str = "acgtun";

/// The one-letter amino-acid codes ST.26 prints proteins in (`MEHKEVVLLL`), `X` and the
/// ambiguous and rare ones included.
pub const PROTEIN: &str = "ACDEFGHIKLMNPQRSTVWYXBZUO";

/// A heading of a listing in the older form (before ST.25, 1998; in English, German or
/// French): `(2) INFORMATION FOR SEQ ID NO: 19:`, `(A) LÄNGE: 21 Basenpaare`,
/// `(xi) SEQUENZBESCHREIBUNG: SEQ ID NO: 18:`.
pub fn old_heading(line: &Line) -> bool {
    const HEADINGS: &[&str] = &[
        "INFORMATION FOR SEQ ID",
        "INFORMATION ZU SEQ ID",
        "ANGABEN ZU SEQ ID",
        "INFORMATIONS POUR LA SEQ",
        "SEQUENCE DESCRIPTION",
        "SEQUENZBESCHREIBUNG",
        "DESCRIPTION DE LA SEQUENCE",
        "SEQUENCE CHARACTERISTICS",
        "SEQUENZ CHARAKTERISTIKA",
        "SEQUENZKENNZEICHEN",
        "CARACTERISTIQUES DE LA SEQUENCE",
        "LENGTH:",
        "LÄNGE:",
        "LONGUEUR:",
        "STRANDEDNESS:",
        "STRANGFORM:",
        "TOPOLOGY:",
        "TOPOLOGIE:",
        "MOLECULE TYPE:",
        "ART DES MOLEKÜLS:",
    ];
    let t = line.text().to_uppercase();
    HEADINGS.iter().any(|h| t.contains(h))
}

/// The length an older heading gives (`(A) LENGTH: 21 base pairs`, `LÄNGE: 20 Basenpaare`):
/// the number after the colon.
pub fn heading_length(line: &Line) -> Option<usize> {
    let t = line.text().to_uppercase();
    let at = ["LENGTH:", "LÄNGE:", "LONGUEUR:"]
        .iter()
        .find_map(|h| t.find(h).map(|i| i + h.len()))?;
    t[at..].split_whitespace().next()?.parse().ok()
}

/// An ST.26 heading as printed (`3-1-1 Sequence Number [ID] 1`, `3-1-2 Molecule Type AA`,
/// `3-1-5 Residues`): a numbered item, then one of ST.26's element names.
fn st26_heading(line: &Line) -> bool {
    let mut w = line.words.iter().map(|w| w.text.as_str());
    let numbered = w.next().is_some_and(|n| {
        let parts: Vec<&str> = n.split('-').collect();
        parts.len() >= 2
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    });
    numbered
        && w.next().is_some_and(|n| {
            [
                "Sequence",
                "Sequences",
                "Molecule",
                "Length",
                "Features",
                "Residues",
                "File",
            ]
            .contains(&n)
        })
}

/// A row of one-letter amino-acid codes (ST.26: `CRNPDAVAAP YCYTRDPGVR … 114`), maybe after
/// its label (`3-1-5 Residues`): groups of ten in `PROTEIN`, the last maybe shorter, and the
/// row's last position; a row of one group only (`PGYYALYFDY 10`) when the position is its
/// length. Not nucleotides in capitals (nine letters in ten `ACGTUN`), nor capitals in a
/// heading (`SEQUENCE LISTING`: no position).
pub fn protein_row(words: &[Word]) -> bool {
    let Some(number) = words.last().and_then(|w| w.text.parse::<usize>().ok()) else {
        return false;
    };
    let groups: Vec<&str> = residue_words(words)
        .iter()
        .map(|w| w.text.as_str())
        .rev()
        .take_while(|t| (1..=10).contains(&t.len()) && t.chars().all(|c| PROTEIN.contains(c)))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let Some((last, rest)) = groups.split_last() else {
        return false;
    };
    let letters: String = groups.concat();
    let bases = letters.chars().filter(|c| "ACGTUN".contains(*c)).count();
    let whole = if rest.is_empty() {
        last.len() == number && number >= 5
    } else {
        rest.iter().all(|t| t.len() == 10) && number % 10 == last.len() % 10
    };
    whole && bases * 10 < letters.len() * 9
}

/// A line of a listing's own: a tag, an older or ST.26 heading, or a row of residues.
pub fn listing_line(line: &Line) -> bool {
    // An ST.26 feature table's own words (`NonEnglishQualifier Value`, `mol_type=protein`).
    const ST26: &[&str] = &[
        "NonEnglishQualifier",
        "Qualifiers",
        "mol_type=",
        "organism=",
    ];
    let text = line.text();
    ST26.iter().any(|w| text.contains(w))
        || tag(line).is_some()
        || old_heading(line)
        || st26_heading(line)
        || nucleotide_row(&line.words)
        || amino_row(&line.words)
        || protein_row(&line.words)
        || (capitals(residue_words(&line.words)) && nucleotide_row(&lowered(&line.words)))
}

/// The words of a row's label before its residues (ST.26: `3-1-5 Residues`): leading item
/// numbers and `Residues`. A misread group (`€gc`, `€gg9999agcyg`) is a residue.
pub fn label_words(words: &[Word]) -> usize {
    let item = |t: &str| {
        t.split('-').count() >= 2
            && t.split('-')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    };
    words
        .iter()
        .take_while(|w| w.text == "Residues" || item(&w.text))
        .count()
}

/// The ST.25 tag a line starts with: `<210>`.
fn tag(line: &Line) -> Option<u32> {
    let t = line.words.first()?.text.as_str();
    let n: u32 = t.strip_prefix('<')?.strip_suffix('>')?.parse().ok()?;
    TAGS.contains(&n).then_some(n)
}

/// A row of nucleotides or codons: groups of letters, most of them `acgtun`, maybe a position
/// number at the end. OCR garbles a group now and then (`€gg9999agcyg`): three in four
/// groups of letters are enough; on a poor copy it reads many a `c` as `ce`
/// (`cgceccttacaa`): seven letters in ten `acgtun` are enough.
pub fn nucleotide_row(words: &[Word]) -> bool {
    let groups = residue_words(words);
    if groups.is_empty() || (groups.len() < 2 && groups.len() == words.len()) {
        return false;
    }
    let clean: Vec<&Word> = groups
        .iter()
        .filter(|w| {
            (1..=14).contains(&w.text.len()) && w.text.chars().all(|c| c.is_ascii_alphabetic())
        })
        .collect();
    // Some capitals (`Cctg`, `tcCC`), but no row of amino-acid codes (`Ala Gly`).
    let lower = groups
        .iter()
        .filter(|w| w.text.starts_with(|c: char| c.is_ascii_lowercase()))
        .count();
    if lower * 4 < groups.len() * 3 {
        return false;
    }
    let letters: Vec<char> = clean
        .iter()
        .flat_map(|w| w.text.chars())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let ok = letters.iter().filter(|c| "acgtun".contains(**c)).count();
    clean.len() * 4 >= groups.len() * 3 && !letters.is_empty() && ok * 100 >= letters.len() * 70
}

/// A row's words in lower case (nucleotides printed in capitals: `ATG TGC`).
pub fn lowered(words: &[Word]) -> Vec<Word> {
    words
        .iter()
        .map(|w| Word {
            text: w.text.to_ascii_lowercase(),
            ..w.clone()
        })
        .collect()
}

/// Residues printed in capitals: three words in four start with one.
pub fn capitals(words: &[Word]) -> bool {
    let upper = words
        .iter()
        .filter(|w| w.text.starts_with(|c: char| c.is_ascii_uppercase()))
        .count();
    !words.is_empty() && upper * 4 >= words.len() * 3
}

/// The residue words of a row: all but a trailing position number.
pub fn residue_words(words: &[Word]) -> &[Word] {
    match words.last() {
        Some(w) if w.text.chars().all(|c| c.is_ascii_digit()) => &words[..words.len() - 1],
        _ => words,
    }
}

/// A row's group size: codons (3) or ten.
pub fn group_size(residues: &[Word]) -> usize {
    let short = residues
        .iter()
        .filter(|w| w.text.chars().count() <= 4)
        .count();
    if short * 2 > residues.len() { 3 } else { 10 }
}

/// Whether a row's groups read fit the listing: each of `g` letters, the last maybe fewer,
/// and as many letters in all as the position numbers say when they say (`expected`).
pub fn fits(groups: &[String], g: usize, expected: Option<usize>) -> bool {
    let Some((last, rest)) = groups.split_last() else {
        return false;
    };
    rest.iter().all(|t| t.len() == g)
        && (1..=g).contains(&last.len())
        && groups
            .iter()
            .all(|t| t.chars().all(|c| NUCLEOTIDES.contains(c)))
        && expected.is_none_or(|n| groups.iter().map(String::len).sum::<usize>() == n)
}

/// The amino acid a codon codes for (the standard genetic code); `None` for a stop codon
/// or anything else.
pub fn translate(codon: &str) -> Option<&'static str> {
    const BASES: &str = "tcag";
    const TABLE: &[u8] = b"FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG";
    let c: Vec<usize> = codon
        .chars()
        .map(|b| BASES.find(if b == 'u' { 't' } else { b }))
        .collect::<Option<_>>()?;
    let [a, b, c] = c[..] else {
        return None;
    };
    // The one-letter codes in the order of `AMINO`.
    const ONE: &str = "ARNDCQEGHILKMFPSTWYV";
    ONE.find(TABLE[16 * a + 4 * b + c] as char)
        .map(|i| AMINO[i])
}

/// The listing's own checks on the text written (PLAN 38): nucleotide rows against the
/// position number that ends them, amino-acid rows against the numbers printed under them,
/// codons against the amino acid under each. `None` when all agree (or there is nothing to
/// check), else what does not: `sequence listing: 28 of 72 rows don't add up to their
/// position numbers`, reported with the numbering check.
pub fn check(text: &str) -> Option<String> {
    let (mut rows, mut bad_rows) = (0, 0);
    let (mut codons, mut bad_codons) = (0, 0);
    let mut unknown = 0;
    // Nucleotides so far in the current sequence (`None` until a row gives the count: a
    // page may begin inside a sequence); the amino acids so far, every count the numbers
    // allow (none known yet: empty); the last nucleotide row's codons; the last amino-acid
    // row (the counts before it, its length) waiting for its numbers.
    let mut nt: Option<usize> = None;
    let mut aa: Vec<usize> = Vec::new();
    let mut last_codons: Option<Vec<String>> = None;
    let mut pending: Option<(Vec<usize>, usize)> = None;
    let mut inside = false;
    for line in text.lines() {
        if line.contains("[[end sequence listing]]") {
            inside = false;
            continue;
        }
        inside |= line.contains("[[sequence listing]]");
        if !inside {
            continue;
        }
        let line = line.rsplit("]] ").next().unwrap_or(line);
        // A new sequence: ST.25's `<400> 1`, the older `SEQUENCE DESCRIPTION: SEQ ID NO:1:`.
        if line.starts_with("<400>")
            || [
                "SEQUENCE DESCRIPTION",
                "SEQUENZBESCHREIBUNG",
                "DESCRIPTION DE LA S",
            ]
            .iter()
            .any(|h| line.contains(h))
        {
            (nt, aa, last_codons, pending) = (Some(0), vec![0], None, None);
            continue;
        }
        // A stop's `*` and specks (`.`, `~`) are no residues.
        let w: Vec<&str> = line
            .split_whitespace()
            .filter(|x| x.chars().any(char::is_alphanumeric))
            .collect();
        let all_numbers: Option<Vec<usize>> = w.iter().map(|x| x.parse().ok()).collect();
        if let (Some((before, len)), Some(all)) = (pending.take(), &all_numbers) {
            // Every fifth amino acid is numbered, and the first; other digits are specks.
            let numbers: Vec<usize> = all
                .iter()
                .enumerate()
                .filter(|&(k, &n)| {
                    n % 5 == 0 || (n == 1 && k == 0 && matches!(all.get(1), None | Some(&5)))
                })
                .map(|(_, &n)| n)
                .collect();
            // The numbers' digits in order, however OCR spaced them (`1 5` read `15`).
            let digits: String = w.concat();
            let fits = |b: usize| {
                let expected = (b + 1..=b + len).filter(|&i| i == 1 || i % 5 == 0);
                expected.clone().eq(numbers.iter().copied())
                    || expected.map(|i| i.to_string()).collect::<String>() == digits
            };
            let all_fits: Vec<usize> = numbers
                .last()
                .map(|&n| (n.saturating_sub(len)..n).filter(|&b| fits(b)).collect())
                .unwrap_or_default();
            let known: Vec<usize> = before.iter().copied().filter(|&b| fits(b)).collect();
            if !before.is_empty() {
                rows += 1;
                if known.is_empty() {
                    bad_rows += 1;
                }
            }
            let now = if known.is_empty() { all_fits } else { known };
            aa = now.iter().map(|b| b + len).collect();
            continue;
        }
        let Some((last, groups)) = w.split_last() else {
            continue;
        };
        let nucleotides = |g: &&str| g.chars().all(|c| "acgtunACGTUN".contains(c));
        if let Ok(n) = last.parse::<usize>()
            && groups.len() >= 2
            && groups.iter().all(nucleotides)
        {
            let len: usize = groups.iter().map(|g| g.len()).sum();
            if let Some(before) = nt {
                rows += 1;
                if n != before + len {
                    bad_rows += 1;
                }
            }
            nt = Some(n);
            last_codons = groups
                .iter()
                .all(|g| g.len() == 3)
                .then(|| groups.iter().map(|g| g.to_lowercase()).collect());
            continue;
        }
        if w.len() >= 2 && w.iter().all(|x| AMINO.contains(x)) {
            if let Some(c) = last_codons.take() {
                // A codon without an amino acid under it (before the start codon, a stop
                // codon): the rows line up from the left or from the right, whichever agrees.
                let wrong = |shift: usize| {
                    let (c, w) = if c.len() > w.len() {
                        (&c[shift..], &w[..])
                    } else {
                        (&c[..], &w[shift..])
                    };
                    c.iter()
                        .zip(w)
                        .filter(|(codon, a)| translate(codon) != Some(**a))
                        .count()
                };
                let n = c.len().min(w.len());
                codons += n;
                bad_codons += wrong(0).min(wrong(c.len().abs_diff(w.len())));
            }
            pending = Some((std::mem::take(&mut aa), w.len()));
            continue;
        }
        // A row of amino acids with codes OCR misread (`Ggg`, `sSg`): counted, not checked.
        if w.len() >= 4 && w.iter().filter(|x| AMINO.contains(x)).count() * 2 >= w.len() {
            unknown += 1;
            (nt, aa, last_codons) = (None, Vec::new(), None);
            continue;
        }
        // A line of the sequence not read as a row: the counts are taken again from the
        // next numbers, so a row misread is counted once (headings `<2nn>`, `(i)` aside).
        if !line.starts_with(['<', '(']) {
            (nt, aa, last_codons) = (None, Vec::new(), None);
        }
    }
    let mut parts = Vec::new();
    if bad_rows > 0 {
        parts.push(format!(
            "{bad_rows} of {rows} rows don't add up to their position numbers"
        ));
    }
    if bad_codons > 0 {
        parts.push(format!(
            "{bad_codons} of {codons} codons don't code for the amino acid under them"
        ));
    }
    if unknown > 0 {
        parts.push(format!("{unknown} rows with amino-acid codes misread"));
    }
    (!parts.is_empty()).then(|| format!("sequence listing: {}", parts.join("; ")))
}

/// The letters' pitch in a row set in fixed-width letters: its groups of `g` start `g + 1`
/// letters apart (a space between), evenly. `None` when the starts do not say so (fewer than
/// three groups, or uneven).
pub fn pitch(starts: &[f32], g: usize) -> Option<f32> {
    let steps: Vec<f32> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    if steps.len() < 2 || g == 0 {
        return None;
    }
    let mut sorted = steps.clone();
    sorted.sort_by(f32::total_cmp);
    let step = sorted[sorted.len() / 2];
    // Most steps within a twentieth of the median: the groups are evenly set.
    let even = steps
        .iter()
        .filter(|s| (*s - step).abs() <= step / 20.0)
        .count();
    (step > 0.0 && even * 3 >= steps.len() * 2).then(|| step / (g + 1) as f32)
}

/// A group of `size` letters from `x0` in a fixed-width row, cut into its letters' cells and
/// set a cell apart on white, so OCR cannot run two alike into one.
pub fn spaced_cells(row: &image::GrayImage, x0: f32, pitch: f32, size: usize) -> image::GrayImage {
    let h = row.height();
    let cell = pitch.round().max(1.0) as u32;
    let mut out = image::GrayImage::from_pixel(cell * (2 * size as u32 + 1), h, image::Luma([255]));
    // The letters' ink begins a little after the cell's left edge: start a tenth of a pitch
    // before the group's first ink.
    let left = (x0 - pitch / 10.0).max(0.0);
    for k in 0..size {
        let from = (left + k as f32 * pitch).round() as u32;
        for dx in 0..cell {
            let x = from + dx;
            if x >= row.width() {
                break;
            }
            for y in 0..h {
                out.put_pixel(cell * (2 * k as u32 + 1) + dx, y, *row.get_pixel(x, y));
            }
        }
    }
    out
}

/// A row of position numbers (under amino acids): mostly numbers, a few specks OCR made of
/// the descenders above (`305 310 315 ) 320`).
pub fn number_row(words: &[Word]) -> bool {
    let numbers = words
        .iter()
        .filter(|w| w.text.chars().all(|c| c.is_ascii_digit()))
        .count();
    numbers >= 1 && numbers * 2 > words.len()
}

/// The numbers under a row of amino acids run in fives (`1 5 10 15`, `50 55 60`): a row of
/// them that doesn't, set right from the numbers that agree most (`0 58 60` → `50 55 60`;
/// a tie goes to the later one). `None` when the row is right or nothing can be trusted.
pub fn protein_numbers(numbers: &[usize]) -> Option<Vec<usize>> {
    let series = |base: usize| -> Vec<usize> {
        (0..numbers.len())
            .map(|i| if i == 0 && base == 0 { 1 } else { base + 5 * i })
            .collect()
    };
    // Each number names the series it would belong to.
    let bases: Vec<usize> = numbers
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| match v {
            1 if i == 0 => Some(0),
            v if v > 0 && v % 5 == 0 => v.checked_sub(5 * i),
            _ => None,
        })
        .collect();
    let votes = |b: usize| bases.iter().filter(|&&x| x == b).count();
    // `max_by_key` keeps the last of equals: the later number.
    let base = bases.iter().copied().max_by_key(|&b| votes(b))?;
    let fixed = series(base);
    (fixed != numbers).then_some(fixed)
}

/// The printed lines of a page from its ink profile (dark pixels per pixel row): runs of
/// rows with ink, a run twice a line's height or more parted where it has least ink near
/// each expected boundary (a codon's descenders touching the amino acids under it). As
/// (top, bottom) rows.
pub fn bands(profile: &[u32]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut y = 0;
    while y < profile.len() {
        if profile[y] > 2 {
            let top = y;
            while y < profile.len() && profile[y] > 2 {
                y += 1;
            }
            runs.push((top, y));
        }
        y += 1;
    }
    let mut heights: Vec<usize> = runs.iter().map(|(a, b)| b - a).collect();
    heights.sort();
    let Some(&h) = heights.get(heights.len() / 2) else {
        return runs;
    };
    let mut out = Vec::new();
    for (a, b) in runs {
        let k = ((b - a) as f32 / h as f32).round() as usize;
        if k < 2 || (b - a) * 10 < h * 16 {
            out.push((a, b));
            continue;
        }
        let mut top = a;
        for i in 1..k {
            let at = a + (b - a) * i / k;
            let reach = (b - a) * 15 / 100 / k.max(1) + 1;
            let lo = at.saturating_sub(reach).max(top + 1);
            let hi = (at + reach).min(b - 1);
            let cut = (lo..=hi)
                .min_by_key(|&y| (profile[y], y.abs_diff(at)))
                .unwrap_or(at);
            out.push((top, cut));
            top = cut;
        }
        out.push((top, b));
    }
    out
}

/// The amino-acid code a word stands for: itself, the one code one letter away (`G?y` →
/// `Gly`, `Thx` → `Thr` only if no other code is as near), or the one code two letters
/// start or end (`al` → `Val`).
pub fn amino(word: &str) -> Option<&'static str> {
    let word_lower = |t: &str| t.chars().all(|c| c.is_ascii_lowercase());
    // As read, before the first letter is set upright.
    let original = word;
    // OCR sets some in lower case (`ser`, `val`).
    let mut w: Vec<char> = word.chars().collect();
    if let Some(c) = w.first_mut() {
        *c = c.to_ascii_uppercase();
    }
    let word: String = w.iter().collect();
    if let Some(c) = AMINO.iter().find(|c| **c == word) {
        return Some(c);
    }
    // The capital lost (`al`: OCR drops the `V` of `Val`): the end of one code only.
    if w.len() == 2 && word_lower(original) {
        let tail = original;
        let near: Vec<&&str> = AMINO.iter().filter(|c| c.ends_with(tail)).collect();
        return match near[..] {
            [c] => Some(c),
            _ => None,
        };
    }
    // A letter too many (`Sser`): the one code that one letter fewer makes.
    if w.len() == 4 {
        let near: Vec<&&str> = AMINO
            .iter()
            .filter(|c| {
                (0..4).any(|k| {
                    let mut v = w.clone();
                    v.remove(k);
                    v.iter().collect::<String>() == ***c
                })
            })
            .collect();
        return match near[..] {
            [c] => Some(c),
            _ => None,
        };
    }
    if w.len() != 3 || !w[0].is_ascii_uppercase() {
        return None;
    }
    let near: Vec<&&str> = AMINO
        .iter()
        .filter(|c| c.chars().zip(&w).filter(|(a, b)| a != *b).count() == 1)
        .collect();
    match near[..] {
        [c] => Some(c),
        _ => None,
    }
}

/// A row of amino-acid codes: four or more, nearly all of them codes.
pub fn amino_row(words: &[Word]) -> bool {
    let codes = words.iter().filter(|w| amino(&w.text).is_some()).count();
    codes >= 4 && codes * 100 >= words.len() * 75
}

/// The page's words in rows, top to bottom, each left to right: OCR reads a listing's
/// groups of ten as columns.
pub fn rows(lines: &[Line]) -> Vec<Line> {
    let view: Vec<Vec<&Word>> = lines.iter().map(|l| l.words.iter().collect()).collect();
    row_groups(&view)
        .into_iter()
        .map(|row| Line {
            words: row.into_iter().map(|(l, w)| view[l][w].clone()).collect(),
        })
        .collect()
}

/// OCR's lines joined into rows, as (line, word) indices, top to bottom, each row left to
/// right. Within a column OCR's lines are the rows; across columns a line joins the row
/// whose first line it overlaps by more than half the smaller height. Lines, not words: a
/// word with a descender (`Arg`) sits lower than one without (`Met`), and a coding
/// sequence's codons and the amino acids under them are close.
pub fn row_groups(lines: &[Vec<&Word>]) -> Vec<Vec<(usize, usize)>> {
    let span = |l: &[&Word]| {
        let y0 = l.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let y1 = l.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        (y0, y1)
    };
    let mut order: Vec<usize> = (0..lines.len()).filter(|&l| !lines[l].is_empty()).collect();
    let centre = |l: usize| {
        let (y0, y1) = span(&lines[l]);
        y0 + y1
    };
    order.sort_by(|&a, &b| centre(a).total_cmp(&centre(b)));
    let mut rows: Vec<((f32, f32), Vec<usize>)> = Vec::new();
    for l in order {
        let (y0, y1) = span(&lines[l]);
        let row = rows
            .iter_mut()
            .rev()
            .take(3)
            .find(|((r0, r1), _)| y1.min(*r1) - y0.max(*r0) > 0.5 * (y1 - y0).min(*r1 - *r0));
        match row {
            Some((_, members)) => members.push(l),
            None => rows.push(((y0, y1), vec![l])),
        }
    }
    rows.sort_by(|a, b| (a.0.0 + a.0.1).total_cmp(&(b.0.0 + b.0.1)));
    rows.into_iter()
        .map(|(_, members)| {
            let mut words: Vec<(usize, usize)> = members
                .iter()
                .flat_map(|&l| (0..lines[l].len()).map(move |w| (l, w)))
                .collect();
            words.sort_by(|&(a, i), &(b, j)| lines[a][i].x0.total_cmp(&lines[b][j].x0));
            words
        })
        .collect()
}

/// Whether the page is part of a sequence listing: ST.25 tag lines with a sequence type
/// (`<212> DNA`), residues or the listing's header, or rows of residues alone.
/// Where the claims begin on a listing's last page (`claims_cut`): the top of the line that
/// opens them, when the lines above it make a listing page. A claims heading (`Claims`,
/// `I claim:`), or a first claim right after the listing's rows without one (`1. An
/// artificial nucleic acid …`, US 2026/0335418 A1).
pub fn claims_cut(lines: &[Line]) -> Option<f32> {
    let top = |l: &Line| l.words.iter().map(|w| w.y0).fold(f32::INFINITY, f32::min);
    let mid = |l: &Line| {
        l.words.iter().map(|w| (w.y0 + w.y1) / 2.0).sum::<f32>() / l.words.len().max(1) as f32
    };
    let first_claim = |l: &Line| {
        let mut w = l.words.iter().map(|w| w.text.as_str());
        l.words.len() >= 5
            && w.next() == Some("1.")
            && w.next()
                .is_some_and(|t| t.starts_with(|c: char| c.is_uppercase()))
    };
    lines
        .iter()
        .filter(|l| crate::pipeline::patent::claims::opens_claims(&l.text()) || first_claim(l))
        .map(top)
        .filter(|&cut| {
            let above: Vec<Line> = lines.iter().filter(|l| mid(l) < cut).cloned().collect();
            listing_page(&above)
        })
        .min_by(f32::total_cmp)
}

pub fn listing_page(lines: &[Line]) -> bool {
    // A page where the claims begin is no listing's page, only the part above them is
    // (`claims_cut`): claims read as a listing would lose their numbers (EP 95929591 B1,
    // p. 119).
    if lines
        .iter()
        .any(|l| crate::pipeline::patent::claims::opens_claims(&l.text()))
    {
        return false;
    }
    let tagged: Vec<(u32, &Line)> = lines
        .iter()
        .filter(|l| l.words.len() <= TAG_WORDS)
        .filter_map(|l| Some((tag(l)?, l)))
        .collect();
    let rows = rows(lines);
    // Headings of the older form or of ST.26, which are not tags.
    // In rows: OCR reads an ST.26 printout's columns apart (`3-1-1` | `Sequence Number`).
    let headings = rows
        .iter()
        .filter(|l| old_heading(l) || st26_heading(l))
        .count();
    // Nucleotides in capitals only beside a heading or a tag: a description lists primers
    // so too (`21. AATACAACGT TCAGCAGGAC CAYACYAARG …`, EP 10075154 B1).
    let beside = headings > 0 || !tagged.is_empty();
    let residues = rows
        .iter()
        .filter(|r| {
            nucleotide_row(&r.words)
                || amino_row(&r.words)
                || protein_row(&r.words)
                || (beside
                    && capitals(residue_words(&r.words))
                    && nucleotide_row(&lowered(&r.words)))
        })
        .count();
    if headings >= 3 && (residues > 0 || headings >= 6) {
        return true;
    }
    let typed = tagged.iter().any(|(t, l)| {
        *t == 212
            && l.words
                .get(1)
                .is_some_and(|w| ["DNA", "RNA", "PRT"].contains(&w.text.as_str()))
    });
    let header = tagged.iter().any(|(t, _)| [160, 170].contains(t));
    residues >= RESIDUE_ROWS || (tagged.len() >= 3 && (typed || header || residues > 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Style;

    fn word(text: &str, x0: f32, y0: f32) -> Word {
        Word {
            text: text.into(),
            x0,
            y0,
            x1: x0 + 10.0 * text.len() as f32,
            y1: y0 + 30.0,
            style: Style::default(),
        }
    }

    /// A listing page as OCR reads it: column by column, each group a line of its own.
    fn columns(rows: &[&str]) -> Vec<Line> {
        let cells: Vec<Vec<&str>> = rows.iter().map(|r| r.split(' ').collect()).collect();
        (0..cells[0].len())
            .flat_map(|c| {
                cells.iter().enumerate().filter_map(move |(r, row)| {
                    Some(Line {
                        words: vec![word(
                            row.get(c)?,
                            120.0 * c as f32,
                            50.0 * r as f32 + c as f32,
                        )],
                    })
                })
            })
            .collect()
    }

    #[test]
    fn nucleotide_columns_are_put_back_into_rows() {
        let page = columns(&[
            "cgttcttccg aatagcatcg gtaacatgag caaagtctgc cgccttacaa cggctctccc 60",
            "gctgacgccg tcccggactg atgggctgcc tgtatcgagt ggtgattttg tgccgagctg 120",
            "ccggtcgggg agctgttggc tggctggtgg caggatatat tgtggtgtaa acaaattgac 180",
            "gcttagacaa cttaataaca cattgcggac gtttttaatg tactgaattg actagtggcg 240",
            "cgccaagctt gcatgcctgce aggtcgactc tagaggatcc ccatcgaatt cctgcagtgc 300",
        ]);
        assert!(listing_page(&page));
        let rows = rows(&page);
        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows[4].text(),
            "cgccaagctt gcatgcctgce aggtcgactc tagaggatcc ccatcgaatt cctgcagtgc 300"
        );
        assert!(rows.iter().all(|r| nucleotide_row(&r.words)));
    }

    #[test]
    fn tags_with_a_sequence_type_make_a_listing_page_and_long_numbered_paragraphs_do_not() {
        let line = |t: &str, y: f32| Line {
            words: t
                .split(' ')
                .enumerate()
                .map(|(i, w)| word(w, 100.0 * i as f32, y))
                .collect(),
        };
        let page = vec![
            line("<210> 3", 0.0),
            line("<211> 638", 50.0),
            line("<212> PRT", 100.0),
            line("<213> Zea mays", 150.0),
        ];
        assert!(listing_page(&page));
        // A Korean description numbers its paragraphs <210>, <211> …: long lines of prose.
        let prose = "또한, 본 발명에 따른 이동 단말기에서는, 도 7b의 (a)에 도시된 것과 같이, 임의의 기능이 실행되고 있던 중";
        let page: Vec<Line> = (210..214)
            .map(|n| line(&format!("<{n}> {prose}"), (n - 210) as f32 * 50.0))
            .collect();
        assert!(!listing_page(&page));
    }

    #[test]
    fn rows_of_groups_fit_the_listing_when_their_letters_add_up() {
        let groups: Vec<String> = ["acgtacgtac", "ggggcccctt", "acgt"]
            .map(String::from)
            .into();
        assert!(fits(&groups, 10, Some(24)));
        assert!(!fits(&groups, 10, Some(30)));
        let short: Vec<String> = ["acgtacgta", "ggggcccctt"].map(String::from).into();
        assert!(!fits(&short, 10, None));
        let codons: Vec<String> = ["atg", "gcc", "acc"].map(String::from).into();
        assert!(fits(&codons, 3, Some(9)));
        assert_eq!(translate("atg"), Some("Met"));
        assert_eq!(translate("tga"), None);
        assert_eq!(translate("gtg"), Some("Val"));
    }

    #[test]
    fn printed_lines_are_found_and_touching_ones_parted() {
        // Lines of ink 30 high, the last two touching (60 high together).
        let mut profile = vec![0u32; 300];
        for y in (20..50).chain(80..110).chain(140..170).chain(200..260) {
            profile[y] = 100;
        }
        profile[230] = 10;
        assert_eq!(
            bands(&profile),
            vec![(20, 50), (80, 110), (140, 170), (200, 230), (230, 260)]
        );
    }

    fn row(text: &str) -> Vec<Word> {
        text.split(' ')
            .enumerate()
            .map(|(i, t)| word(t, 120.0 * i as f32, 0.0))
            .collect()
    }

    fn line(text: &str, y: f32) -> Line {
        Line {
            words: text
                .split(' ')
                .enumerate()
                .map(|(i, t)| word(t, 120.0 * i as f32, y))
                .collect(),
        }
    }

    #[test]
    fn one_letter_protein_rows_are_told_from_capitals_and_headings() {
        assert!(protein_row(&row(
            "CRNPDAVAAP YCYTRDPGVR WEYCNLTQCS DAEGTAVAPP PSEQ 114"
        )));
        assert!(protein_row(&row(
            "3-1-5 Residues MEHKEVVLLL LLFLKSAAPE QSHVVQDCYH 30"
        )));
        assert!(protein_row(&row("PGYYALYFDY 10")));
        assert!(!protein_row(&row("GGATCCCTGC TCCAGCAGCT GCAAGGTGCA 30")));
        assert!(!protein_row(&row("SEQUENCE LISTING")));
        assert!(!protein_row(&row("PCT 2")));
    }

    #[test]
    fn a_page_where_the_claims_begin_is_no_listing() {
        let mut page: Vec<Line> = [
            "(2) INFORMATION FOR SEQ ID NO:99:",
            "(i) SEQUENCE CHARACTERISTICS:",
            "(A) LENGTH: 20 amino acids",
            "(D) TOPOLOGY: linear",
            "(ii) MOLECULE TYPE: peptide",
            "(xi) SEQUENCE DESCRIPTION: SEQ ID NO:99:",
        ]
        .iter()
        .enumerate()
        .map(|(i, t)| line(t, 60.0 * i as f32))
        .collect();
        assert!(listing_page(&page));
        page.push(line("Claims", 360.0));
        assert!(!listing_page(&page));
        page.pop();
        page.push(line("Patentansprüche 1. Verfahren", 360.0));
        assert!(!listing_page(&page));
        page.pop();
        page.push(line("1 claim: ing a CDRL1 region", 360.0));
        assert!(!listing_page(&page));
    }

    #[test]
    fn a_listing_ends_where_the_claims_begin() {
        let listing: Vec<Line> = [
            "(2) INFORMATION FOR SEQ ID NO:99:",
            "(i) SEQUENCE CHARACTERISTICS:",
            "(A) LENGTH: 20 amino acids",
            "(D) TOPOLOGY: linear",
            "(ii) MOLECULE TYPE: peptide",
            "(xi) SEQUENCE DESCRIPTION: SEQ ID NO:99:",
        ]
        .iter()
        .enumerate()
        .map(|(i, t)| line(t, 60.0 * i as f32))
        .collect();
        assert_eq!(claims_cut(&listing), None);
        for opening in [
            "Claims",
            "1 claim: ing a CDRL1 region",
            "1. An artificial nucleic acid comprising",
        ] {
            let mut page = listing.clone();
            page.push(line(opening, 360.0));
            page.push(line("2. The acid of claim 1, wherein", 420.0));
            assert_eq!(claims_cut(&page), Some(360.0), "{opening}");
        }
        // Claims on a page with no listing above them: no cut.
        let prose = vec![
            line("Claims", 0.0),
            line("1. An artificial nucleic acid comprising", 60.0),
        ];
        assert_eq!(claims_cut(&prose), None);
    }

    #[test]
    fn the_listing_checks_its_rows_numbers_and_codons() {
        let listing = |rows: &str| {
            format!("[[page 9]] [[sequence listing]]\n{rows}\n[[end sequence listing]]\n")
        };
        // Two good nucleotide rows; codons under their amino acids (one before the start
        // codon); a protein numbered every fifth residue; a stop's `*`.
        let good = listing(
            "<400> 1\nacgtacgtac gtacgtacgt 20\nacgtacgtac gt 32\n<400> 2\n\
             CAT ATG TGC TGG 12\nMet Cys Trp\n1\n<400> 3\n\
             Met Cys Trp Arg Pro Leu Cys Arg Phe Leu Trp Leu Trp Ser Tyr Leu\n1 5 10 15\n\
             Ser Tyr Val Gln Ala *\n20",
        );
        assert_eq!(check(&good), None);
        // A row that lost letters, a codon misread, a residue lost, a code misread.
        let bad = listing(
            "<400> 1\nacgtacgtac gtacgtacgt 20\nacgtacgtac g 32\n<400> 2\n\
             ATG TGC TGA 9\nMet Cys Trp\n1\n<400> 3\n\
             Met Cys Trp Arg Pro Leu Cys Arg Phe Leu Trp Leu Trp Ser\n1 5 10 15\n\
             Ser Tyr Vsl Gln Ala Leu",
        );
        assert_eq!(
            check(&bad).as_deref(),
            Some(
                "sequence listing: 2 of 5 rows don't add up to their position numbers; \
                 1 of 3 codons don't code for the amino acid under them; \
                 1 rows with amino-acid codes misread"
            )
        );
        // A page that begins inside a sequence takes its count from the first numbers.
        assert_eq!(
            check(&listing("ggggaaaaat tttcccc 317\nacgtacgtac 327")),
            None
        );
    }

    #[test]
    fn a_fixed_width_row_gives_its_pitch() {
        // Groups of ten, 22 pixels a letter: starts 242 apart.
        assert_eq!(pitch(&[0.0, 242.0, 484.0, 727.0, 968.0], 10), Some(22.0));
        assert_eq!(pitch(&[0.0, 242.0], 10), None);
        assert_eq!(pitch(&[0.0, 200.0, 484.0, 600.0], 10), None);
    }

    #[test]
    fn a_label_is_only_at_the_start_of_a_row() {
        assert_eq!(label_words(&row("3-1-5 Residues MEHKEVVLLL LLFLKSAAPE")), 2);
        assert_eq!(label_words(&row("cgttcttccg €gg9999agcyg aatagcatcg")), 0);
        assert_eq!(label_words(&row("€gc gac gtc 288")), 0);
    }

    #[test]
    fn older_and_st26_headings_make_a_listing_page() {
        let german = [
            "(2) INFORMATION ZU SEQ ID NO: 19: (i) SEQUENZ CHARAKTERISTIKA:",
            "(A) LÄNGE: 21 Basenpaare (B) ART: Nukleinsäure",
            "(C) STRANGFORM: Einzel (D) TOPOLOGIE: linear",
            "(xi) SEQUENZBESCHREIBUNG: SEQ ID NO: 19:",
            "GGCAGTCATC CAGCTTCGGA G",
        ];
        let lines: Vec<Line> = german
            .iter()
            .enumerate()
            .map(|(i, t)| line(t, 60.0 * i as f32))
            .collect();
        assert!(listing_page(&lines));
        assert_eq!(heading_length(&lines[1]), Some(21));
        let st26 = [
            "3-1 Sequences",
            "3-1-1 Sequence Number [ID] 1",
            "3-1-2 Molecule Type AA",
            "3-1-3 Length 24",
            "3-1-5 Residues MEHKEVVLLL LLFLKSAAPE QSHV 24",
        ];
        let lines: Vec<Line> = st26
            .iter()
            .enumerate()
            .map(|(i, t)| line(t, 60.0 * i as f32))
            .collect();
        assert!(listing_page(&lines));
        // A description that names a sequence's length is no listing.
        let prose = [
            "The probe has a length: 21 bases, as in SEQ ID NO: 19.",
            "The primers were designed by the method of Example 2.",
            "Each was used at 10 µM in the reaction described above.",
        ];
        let lines: Vec<Line> = prose
            .iter()
            .enumerate()
            .map(|(i, t)| line(t, 60.0 * i as f32))
            .collect();
        assert!(!listing_page(&lines));
    }

    #[test]
    fn numbers_under_amino_acids_are_set_right_from_those_that_agree() {
        assert_eq!(protein_numbers(&[0, 58, 60]), Some(vec![50, 55, 60]));
        assert_eq!(protein_numbers(&[1, 5, 10, 18]), Some(vec![1, 5, 10, 15]));
        assert_eq!(protein_numbers(&[20, 25, 30]), None);
        assert_eq!(protein_numbers(&[1, 5, 10, 15]), None);
        assert_eq!(protein_numbers(&[3, 7]), None);
        assert_eq!(protein_numbers(&[5, 12, 20]), Some(vec![10, 15, 20]));
    }

    #[test]
    fn amino_acid_codes_are_snapped_only_when_one_is_nearest() {
        assert_eq!(amino("Gly"), Some("Gly"));
        assert_eq!(amino("G?y"), Some("Gly"));
        assert_eq!(amino("Mct"), Some("Met"));
        assert_eq!(amino("ser"), Some("Ser"));
        assert_eq!(amino("GIn"), Some("Gln"));
        assert_eq!(amino("al"), Some("Val"));
        assert_eq!(amino("Sser"), Some("Ser"));
        assert_eq!(amino("Gl"), None);
        // `Gln` and `Glu` are both one letter from `Glx`… and `Glx` is a code itself.
        assert_eq!(amino("Glx"), Some("Glx"));
        assert_eq!(amino("Gl?"), None);
        assert_eq!(amino("the"), None);
    }
}
