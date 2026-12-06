//! Chemical names OCR misread (owner: decompose names into their parts, like German
//! compounds, and repair the slips). The owner's review of EP 0 014 057 B1 (chemistry, 1985)
//! found okra's leading errors in names: `l` read as `i` (`alkyi`, `chioroform`,
//! `dimethyiformamide`), as `!` (`alkoxyalky!`), as `t` (`thiazote`), brackets of the wrong
//! kind (`2-{2-methylguanidino)-…`) and names split at a line end (`2- methoxyethyl`).
//!
//! A word is a chemical name if each of its letter runs decomposes into IUPAC parts (`meth`
//! `oxy` `eth` `yl`, `chloro` `form`, `thiaz` `ole`; a few French and German endings: `yle`,
//! `radikal`, `teil`). A word that is neither English nor a name, but becomes one when a
//! likely slip is undone (the fewest substitutions; none if two repairs tie), is repaired;
//! in English paragraphs an `i` read for `l` may also make an English word (`biocked`,
//! `formuia`, `exampie`: half of the review's `l→i`). Brackets are only fixed when they don't
//! pair (`{…)`, `(…}`): nested names use braces on purpose. Pure functions.

use super::vocabulary;

/// IUPAC parts (folded: lower case, no accents), longest tried first by the decomposition.
const PARTS: &[&str] = &[
    // Chains and rings.
    "meth",
    "eth",
    "prop",
    "but",
    "pent",
    "hex",
    "hept",
    "oct",
    "non",
    "dec",
    "undec",
    "dodec",
    "eicos",
    "cyclo",
    "bicyclo",
    "spiro",
    "phen",
    "benz",
    "naphth",
    "anthr",
    "tolu",
    "xyl",
    "styr",
    "cumen",
    "mesit",
    "vin",
    "all",
    "propargyl",
    "isoprop",
    "alk",
    "ali",
    "aliphat",
    "ar",
    "aryl",
    "heteroaryl",
    "hetero",
    "acyl",
    "cycl",
    "methan",
    "ethan",
    // Heterocycles.
    "pyrid",
    "pyrimid",
    "pyrazin",
    "pyridazin",
    "pyrazol",
    "pyrrol",
    "pyrrolid",
    "imidazol",
    "thiazol",
    "oxazol",
    "isoxazol",
    "isothiazol",
    "triazol",
    "tetrazol",
    "thiadiazol",
    "oxadiazol",
    "piperid",
    "piperazin",
    "morpholin",
    "indol",
    "indazol",
    "quinol",
    "quinolin",
    "isoquinolin",
    "quinazolin",
    "quinoxalin",
    "purin",
    "pteridin",
    "furan",
    "fur",
    "thiophen",
    "thien",
    "pyran",
    "azepin",
    "azetidin",
    "aziridin",
    "oxiran",
    "oxetan",
    "thiaz",
    "oxaz",
    "imidaz",
    "pyraz",
    "triaz",
    "tetraz",
    "azol",
    "benzimidazol",
    "benzothiazol",
    "benzoxazol",
    "benzofuran",
    "carbazol",
    "acridin",
    // Groups.
    "chlor",
    "brom",
    "fluor",
    "iod",
    "halo",
    "halogen",
    "hydr",
    "hydroxy",
    "oxy",
    "ox",
    "thio",
    "thi",
    "sulf",
    "sulph",
    "sulfon",
    "sulphon",
    "sulfin",
    "sulphin",
    "sulfan",
    "sulphan",
    "selen",
    "amin",
    "amino",
    "amid",
    "amido",
    "imin",
    "imino",
    "imid",
    "imido",
    "nitr",
    "nitro",
    "nitroso",
    "cyan",
    "cyano",
    "azido",
    "azo",
    "az",
    "diazo",
    "hydraz",
    "hydrazin",
    "guanid",
    "guanidin",
    "ure",
    "urea",
    "ureid",
    "carb",
    "carbon",
    "carbox",
    "carboxy",
    "carbam",
    "carbamoyl",
    "form",
    "formyl",
    "acet",
    "acetyl",
    "propion",
    "butyr",
    "valer",
    "benzo",
    "benzoyl",
    "tosyl",
    "mesyl",
    "trifl",
    "silyl",
    "sil",
    "phosph",
    "phosphon",
    "bor",
    "ester",
    "ether",
    "keto",
    "aldehyd",
    "lact",
    "phthal",
    "succin",
    "malon",
    "oxal",
    "glut",
    "fumar",
    "male",
    "tartr",
    "citr",
    "lact",
    "anil",
    "anis",
    "phenol",
    "cresol",
    "catechol",
    "glyc",
    "glycer",
    "gluc",
    "fruct",
    "sacchar",
    "pept",
    "isothio",
    "cyanat",
    "isocyanat",
    "nitril",
    "nitrile",
    // Endings, links and counts.
    "yl",
    "ylene",
    "ylidene",
    "ylidyne",
    "ene",
    "yne",
    "ane",
    "an",
    "en",
    "yn",
    "ol",
    "al",
    "one",
    "on",
    "oic",
    "oate",
    "ate",
    "ite",
    "ide",
    "ine",
    "in",
    "ium",
    "ole",
    "o",
    "a",
    "e",
    "ic",
    "ous",
    "oyl",
    "id",
    "ido",
    "ino",
    "iso",
    "neo",
    "sec",
    "tert",
    "cis",
    "trans",
    "di",
    "tri",
    "tetra",
    "penta",
    "hexa",
    "hepta",
    "octa",
    "bis",
    "tris",
    "tetrakis",
    "mono",
    "per",
    "hydro",
    "dehydro",
    "nor",
    "homo",
    "ethylene",
    "methylene",
    "acid",
    "salt",
    "oxide",
    "hydroxide",
    "sulfate",
    "sulphate",
    "nitrate",
    "chloride",
    "bromide",
    "iodide",
    "fluoride",
    "hydrochloride",
    "chloroform",
    "acetone",
    "ethanol",
    "methanol",
    "toluene",
    "benzene",
    "pyridine",
    "water",
    "dimethylformamide",
    "dimethylsulphoxide",
    "dimethylsulfoxide",
    "sulphoxide",
    "sulfoxide",
    "silane",
    "ammonia",
    "ammonium",
    // French and German.
    "yle",
    "ique",
    "eux",
    "radikal",
    "rest",
    "teil",
    "gruppe",
    "saure",
    "saeure",
];

/// Lower case without accents (`méthyle` → `methyle`, `Säure` → `saure`).
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// How many parts `run` decomposes into (the fewest), if it does.
fn decompose(run: &str) -> Option<usize> {
    let b = run.as_bytes();
    let mut best: Vec<Option<usize>> = vec![None; b.len() + 1];
    best[0] = Some(0);
    for i in 0..b.len() {
        let Some(k) = best[i] else { continue };
        for p in PARTS {
            if b[i..].starts_with(p.as_bytes()) {
                let j = i + p.len();
                if best[j].is_none_or(|x| x > k + 1) {
                    best[j] = Some(k + 1);
                }
            }
        }
    }
    best[b.len()]
}

/// True if `word` is a chemical name: each letter run (between digits, hyphens, brackets,
/// commas, primes) decomposes into IUPAC parts, two parts at least in all, with a run of five
/// letters or more (`N-methyl`, `2-(4-chlorophenyl)ethyl`; not `an`, `one`, `Ion`). Runs of
/// one letter are locants (`N`, `S`, `O`).
pub fn chemical(word: &str) -> bool {
    // `!` among letters is a misread `l` (`alkoxyalky!`), never part of a name.
    if word.contains('!') {
        return false;
    }
    let folded = fold(word);
    let runs: Vec<&str> = folded
        .split(|c: char| !c.is_alphabetic())
        .filter(|r| !r.is_empty())
        .collect();
    if !runs.iter().any(|r| r.chars().count() >= 5) {
        return false;
    }
    let mut parts = 0;
    let mut whole = false;
    for r in runs {
        if r.chars().count() == 1 {
            continue;
        }
        match decompose(r) {
            Some(k) => {
                parts += k;
                // A whole listed name (`chloroform`, `hydrochloride`).
                whole |= k == 1 && r.chars().count() >= 5;
            }
            None => return false,
        }
    }
    parts >= 2 || whole
}

/// Characters OCR reads for `l` here: `i` and `!` anywhere, `1` between letters, `t` only
/// in an azole read as `-ote` (`thiazote`, `oxazote`: a `t` before a final `e`, `az` before
/// it, eight letters or more; `t` elsewhere made `Informationen`, `opération`, `Ethylacetat`
/// decompose into parts once read as `l`, and French `azote` is nitrogen).
fn slips(chars: &[char]) -> Vec<usize> {
    let letters = chars.iter().filter(|c| c.is_alphabetic()).count();
    let word: String = chars.iter().collect::<String>().to_lowercase();
    let azole = letters >= 8 && word.ends_with("ote") && word[..word.len() - 3].contains("az");
    (0..chars.len())
        .filter(|&i| match chars[i] {
            'i' | '!' => true,
            '1' => {
                i > 0
                    && i + 1 < chars.len()
                    && chars[i - 1].is_alphabetic()
                    && chars[i + 1].is_alphabetic()
            }
            't' => azole && i + 2 == chars.len(),
            _ => false,
        })
        .collect()
}

/// How often the document writes each word (lower-cased, `fixups::word_counts`).
pub type Counts = std::collections::HashMap<String, usize>;

/// The repair of `core` (a word without the punctuation around it), if it has one: the
/// fewest `l` substitutions (one or two) that make it a chemical name, or with `english`
/// (the document's word counts) an English word the document writes elsewhere (`i` for `l`
/// only), unique at that count.
fn repaired(core: &str, english: Option<&Counts>) -> Option<String> {
    let lower = core.to_lowercase();
    if core.chars().count() < 4 || vocabulary::english(&lower) || chemical(core) {
        return None;
    }
    let chars: Vec<char> = core.chars().collect();
    let at = slips(&chars);
    let with = |positions: &[usize]| -> String {
        chars
            .iter()
            .enumerate()
            .map(|(i, &c)| if positions.contains(&i) { 'l' } else { c })
            .collect()
    };
    // An English word only where the document writes it elsewhere (`example`, `results`;
    // not `polka` for a name `Poika`, `fling` for `fiing`).
    let good = |v: &str, positions: &[usize]| {
        chemical(v)
            || english.is_some_and(|counts| {
                let lower = v.to_lowercase();
                positions.iter().all(|&i| chars[i] == 'i')
                    && vocabulary::english(&lower)
                    && counts.get(&lower).copied().unwrap_or(0) >= 1
            })
    };
    for n in 1..=2 {
        let mut found: Vec<String> = Vec::new();
        let combos: Vec<Vec<usize>> = if n == 1 {
            at.iter().map(|&i| vec![i]).collect()
        } else {
            at.iter()
                .enumerate()
                .flat_map(|(k, &i)| at[k + 1..].iter().map(move |&j| vec![i, j]))
                .collect()
        };
        for c in combos {
            let v = with(&c);
            if good(&v, &c) && !found.contains(&v) {
                found.push(v);
            }
        }
        match found.len() {
            1 => return found.pop(),
            0 => continue,
            _ => return None,
        }
    }
    None
}

/// `word` with brackets that don't pair made to pair: a brace opened and a parenthesis
/// closed, or the other way round (`{2-methylguanidino)` → `(2-methylguanidino)`, `(3-
/// aminocyclohexyl}` → `(3-aminocyclohexyl)`); OCR confuses the two. Braces that pair stay.
fn pair_brackets(word: &str) -> String {
    let fixed = pair_brackets_raw(word);
    // Only a repair that balances the word and encloses something (`Error(s})`, `(}he`
    // stay as read: other slips there).
    let balanced = |s: &str| {
        let mut stack = Vec::new();
        for c in s.chars() {
            match c {
                '(' | '[' | '{' => stack.push(c),
                ')' | ']' | '}' => {
                    let want = match c {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    if stack.pop() != Some(want) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        stack.is_empty()
    };
    let empty = ["()", "[]", "{}"].iter().any(|e| fixed.contains(e));
    if fixed != word && balanced(&fixed) && !empty {
        fixed
    } else {
        word.to_string()
    }
}

fn pair_brackets_raw(word: &str) -> String {
    let mut chars: Vec<char> = word.chars().collect();
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..chars.len() {
        match chars[i] {
            '(' | '[' | '{' => stack.push(i),
            c @ (')' | ']' | '}') => {
                let Some(open) = stack.pop() else { continue };
                match (chars[open], c) {
                    ('{', ')') => chars[open] = '(',
                    ('(', '}') => chars[i] = ')',
                    _ => {}
                }
            }
            _ => {}
        }
    }
    chars.into_iter().collect()
}

/// A paragraph with its chemical names repaired. `english`: the paragraph is English, with
/// the document's word counts (an `i` read for `l` may then make an English word the document
/// writes elsewhere); `chemistry`: the document reads as chemistry (`mi.`/`mt.` after a
/// number is `ml.` there).
pub fn repair(text: &str, english: Option<&Counts>, chemistry: bool) -> String {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let mut t = tokens[i].to_string();
        // A name split after a locant's hyphen at a line end (`2- methoxyethyl`, `pyrid-3-
        // ylmethyl`, `3,4- dione`): joined when the two make a chemical name.
        while t.ends_with('-')
            && t.chars().filter(|c| c.is_alphanumeric()).count() >= 1
            && t.chars()
                .rev()
                .nth(1)
                .is_some_and(|c| c.is_ascii_digit() || c.is_uppercase())
            && let Some(next) = tokens.get(i + 1)
            && chemical(&format!("{t}{next}"))
        {
            t.push_str(next);
            i += 1;
        }
        // `ml.` after a number in chemistry.
        if chemistry
            && let Some(prev) = out.last()
            && prev.chars().last().is_some_and(|c| c.is_ascii_digit())
        {
            let core = t.trim_end_matches([')', ',', ';']);
            let rest = &t[core.len()..];
            if matches!(core, "mi." | "mt." | "mi" | "mt") {
                let dot = if core.ends_with('.') { "." } else { "" };
                t = format!("ml{dot}{rest}");
            }
        }
        // Each hyphen- or bracket-separated piece too: `pyrid-3-yiméthyle`, `(3-aminocyciohexyl)`.
        if t.chars().any(char::is_alphabetic) {
            t = pair_brackets(&t);
            t = repair_word(&t, english);
        }
        out.push(t);
        i += 1;
    }
    out.join(" ")
}

/// A token with its misread letters repaired: the whole word, else each letter piece of a
/// longer name, keeping the punctuation as it was.
fn repair_word(t: &str, english: Option<&Counts>) -> String {
    let start = t.find(|c: char| c.is_alphanumeric()).unwrap_or(t.len());
    let end = t
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric() || *c == '!')
        .map_or(start, |(i, c)| i + c.len_utf8());
    if start >= end {
        return t.to_string();
    }
    let core = &t[start..end];
    if let Some(fixed) = repaired(core, english) {
        return format!("{}{fixed}{}", &t[..start], &t[end..]);
    }
    // A long name: its pieces between hyphens and brackets, each repaired as a name (the
    // whole must be a name afterwards).
    if core.contains(['-', '(', ')', '[', ']']) {
        let pieces: Vec<String> = core
            .split_inclusive(['-', '(', ')', '[', ']', ','])
            .map(|p| {
                let (body, sep) = match p.char_indices().last() {
                    Some((i, c)) if "-()[],".contains(c) => (&p[..i], &p[i..]),
                    _ => (p, ""),
                };
                let fixed = repaired(body, None).unwrap_or_else(|| body.to_string());
                format!("{fixed}{sep}")
            })
            .collect();
        let joined = pieces.concat();
        if joined != core && chemical(&joined) {
            return format!("{}{joined}{}", &t[..start], &t[end..]);
        }
    }
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_decompose() {
        for w in [
            "methoxyethyl",
            "chloroform",
            "dimethylformamide",
            "alkylthio",
            "2-guanidino-4-(3-aminocyclohexyl)thiazole",
            "pyrid-3-ylmethyl",
            "1-[3-(2-guanidinothiazol-4-yl)cyclohexylamino]-2-methoxycyclobutene-3,4-dione",
            "méthylthio",
            "Phenylradikal",
            "Alkylteil",
            "tetramethylsilane",
            "hydrochloride",
        ] {
            assert!(chemical(w), "{w}");
        }
        for w in ["alkyi", "chioroform", "the", "Ion", "receptor", "biocked"] {
            assert!(!chemical(w), "{w}");
        }
    }

    #[test]
    fn the_reviews_slips_are_repaired() {
        let cases = [
            ("alkyi", "alkyl"),
            ("chioroform", "chloroform"),
            ("dimethyiformamide.", "dimethylformamide."),
            ("alkoxyalky!", "alkoxyalkyl"),
            ("pyrid-3-ylmethy!", "pyrid-3-ylmethyl"),
            (
                "2-guanidino-4-(3-aminocyclohexyl)thiazote",
                "2-guanidino-4-(3-aminocyclohexyl)thiazole",
            ),
            (
                "2-guanidino-4-(3-aminocyciohexyl)thiazole",
                "2-guanidino-4-(3-aminocyclohexyl)thiazole",
            ),
            ("méthyithio", "méthylthio"),
            ("Phenyiradikal", "Phenylradikal"),
            (
                "2-{2-methylguanidino)-4-(3-phthalimidocyclohexyl)thiazole",
                "2-(2-methylguanidino)-4-(3-phthalimidocyclohexyl)thiazole",
            ),
            (
                "2-guanidino-4-(3-aminocyclohexyl}thiazole",
                "2-guanidino-4-(3-aminocyclohexyl)thiazole",
            ),
        ];
        for (from, to) in cases {
            assert_eq!(repair(from, None, true), to, "{from}");
        }
        // English words with `i` for `l`, in English paragraphs, when the document writes
        // them elsewhere.
        let counts: Counts = [("blocked", 3), ("formula", 9)]
            .iter()
            .map(|(w, n)| (w.to_string(), *n))
            .collect();
        assert_eq!(
            repair("were biocked by the formuia", Some(&counts), false),
            "were blocked by the formula"
        );
        assert_eq!(repair("were biocked", None, false), "were biocked");
        assert_eq!(
            repair("by Poika and fiing", Some(&counts), false),
            "by Poika and fiing"
        );
        // Line-end splits, units.
        assert_eq!(
            repair("of 2- methoxyethyl, and", Some(&counts), true),
            "of 2-methoxyethyl, and"
        );
        assert_eq!(
            repair("in 50 mi.) of water", Some(&counts), true),
            "in 50 ml.) of water"
        );
        assert_eq!(repair("in 50 mi of", Some(&counts), false), "in 50 mi of");
    }

    #[test]
    fn right_words_stay() {
        for t in [
            "the receptor is blocked",
            "2-{[4-(methyl)phenyl]amino}ethyl",
            "Smith and Kline",
            "Ion exchange",
            "inhibition",
            "tritium",
            "alicyclic",
            "d'azote",
            "Informationen",
            "informatique",
            "opération",
            "Ethylacetat",
            "glutamate",
            "Error(s})",
            "(}he",
        ] {
            assert_eq!(repair(t, Some(&Counts::new()), true), t, "{t}");
        }
    }
}
