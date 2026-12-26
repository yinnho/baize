//! Full-sentence offline Chinese Pinyin IME engine (`baize` native pure Rust).
//!
//! Powered by `../data/pinyin-dict.tsv.gz` (~485 KB gzip, 55,778 GB2312 entries derived from
//! Apache-2.0 AOSP Google Pinyin + MIT `pinyin.tsv` + modern 2020s/baize supplement):
//! - **Syllable DAG + Viterbi DP full-sentence decoding** (`jintiantianqizenmeyang` → `今天天气怎么样`)
//! - **Ambiguity handling** (`fangan` → `方案`/`反感`, `xian` → `先`/`西安`, manual `'` separator)
//! - **Initials (`简拼`)** (`bz` → `白泽`, `nh` → `你好`, `xbz` → `小白泽`, `srf` → `输入法`)
//! - **Prefix-assisted typing** (`niha` → `你好`, `baiz` → `白泽`)
//! - **Progressive partial commit** (pick `你好` from `nihaobaize`, leaving `baize` → `白泽`)
//! - **Mixed English escape hatch** (`Enter` while composing commits raw letters e.g. `claude`)
//! - **Personal frequency self-learning** persisted locally at `<home>/ui/ime-user.tsv`

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use flate2::read::GzDecoder;

use crate::input::{InputEvent, KeyEvent};

const DICT_GZ: &[u8] = include_bytes!("../data/pinyin-dict.tsv.gz");

/// Maximum composing buffer length (supports full multi-clause Chinese sentences).
const MAX_BUF: usize = 36;
const MAX_PHRASE_SYLS: usize = 6;
const MAX_USER_ENTRIES: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Display & commit text (single char, phrase, or full decoded sentence).
    pub text: String,
    /// Number of bytes consumed from `Ime::buf` when this candidate is committed.
    pub consumed_bytes: usize,
    /// Space-separated canonical pinyin key (used to record user learning boost).
    pub py_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Buffer or page changed — repaint candidate strip, write nothing.
    Consumed,
    /// Commit this string to the active target (PTY or Web `<input>`).
    Commit(String),
    /// Event is not consumed by the IME — caller handles verbatim.
    Pass,
}

struct DictEntry {
    word: String,
    weight: u16,
}

struct InitialEntry {
    word: String,
    py_key: String,
    weight: u16,
}

struct Dict {
    syllables: HashSet<String>,
    prefixes: HashSet<String>,
    phrases: HashMap<String, Vec<DictEntry>>,
    initials: HashMap<String, Vec<InitialEntry>>,
}

fn dict() -> &'static Dict {
    static DICT: OnceLock<Dict> = OnceLock::new();
    DICT.get_or_init(load_dict)
}

/// Optional background prewarm at startup so the very first Chinese keystroke has 0ms latency.
pub fn prewarm() {
    std::thread::spawn(|| {
        let _ = dict();
    });
}

fn load_dict() -> Dict {
    let mut dec = GzDecoder::new(DICT_GZ);
    let mut raw = String::with_capacity(1_200_000);
    dec.read_to_string(&mut raw)
        .expect("embedded pinyin-dict.tsv.gz must decompress cleanly");

    let mut syllables = HashSet::with_capacity(450);
    let mut prefixes = HashSet::with_capacity(900);
    let mut phrases: HashMap<String, Vec<DictEntry>> = HashMap::with_capacity(48_000);
    let mut initials: HashMap<String, Vec<InitialEntry>> = HashMap::with_capacity(18_000);

    for line in raw.lines() {
        let mut parts = line.split('\t');
        let Some(py) = parts.next() else { continue };
        let Some(word) = parts.next() else { continue };
        let weight: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(100);
        if py.is_empty() || word.is_empty() {
            continue;
        }
        if !py.contains(' ') {
            if syllables.insert(py.to_string()) {
                for end in 1..=py.len() {
                    prefixes.insert(py[..end].to_string());
                }
            }
        } else {
            let mut syl_count = 0usize;
            let mut init_key = String::with_capacity(6);
            for s in py.split(' ') {
                syl_count += 1;
                if let Some(first) = s.as_bytes().first() {
                    init_key.push(*first as char);
                }
            }
            // Index 2..=4 syllable high-frequency phrases for fast `简拼` (e.g. `bz` -> `白泽`)
            if (2..=4).contains(&syl_count) && weight >= 700 {
                let bucket = initials.entry(init_key).or_default();
                if bucket.len() < 12 {
                    bucket.push(InitialEntry {
                        word: word.to_string(),
                        py_key: py.to_string(),
                        weight,
                    });
                } else if let Some(min_pos) = bucket
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, e)| e.weight)
                    .map(|(i, _)| i)
                    && weight > bucket[min_pos].weight
                {
                    bucket[min_pos] = InitialEntry {
                        word: word.to_string(),
                        py_key: py.to_string(),
                        weight,
                    };
                }
            }
        }

        phrases
            .entry(py.to_string())
            .or_default()
            .push(DictEntry {
                word: word.to_string(),
                weight,
            });
    }

    for list in initials.values_mut() {
        list.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.word.cmp(&b.word)));
    }

    Dict {
        syllables,
        prefixes,
        phrases,
        initials,
    }
}

/// Local personal word frequency cache persisted under `<home>/ui/ime-user.tsv`.
#[derive(Default)]
struct UserLexicon {
    path: Option<PathBuf>,
    /// Key: `(py_key, word)` → commit count.
    counts: HashMap<(String, String), u32>,
    /// Secondary index: `py_key` → words learned for that pinyin.
    by_py: HashMap<String, Vec<String>>,
}

impl UserLexicon {
    fn load(path: PathBuf) -> Self {
        let mut lex = Self {
            path: Some(path.clone()),
            counts: HashMap::new(),
            by_py: HashMap::new(),
        };
        if let Ok(raw) = std::fs::read_to_string(&path) {
            for line in raw.lines() {
                let mut it = line.split('\t');
                let Some(py) = it.next().map(str::trim) else {
                    continue;
                };
                let Some(word) = it.next().map(str::trim) else {
                    continue;
                };
                let cnt: u32 = it.next().and_then(|s| s.trim().parse().ok()).unwrap_or(1);
                if py.is_empty() || word.is_empty() || cnt == 0 {
                    continue;
                }
                lex.insert_mem(py.to_string(), word.to_string(), cnt);
            }
        }
        lex
    }

    fn insert_mem(&mut self, py: String, word: String, cnt: u32) {
        let key = (py.clone(), word.clone());
        let entry = self.counts.entry(key).or_insert(0);
        *entry = entry.saturating_add(cnt);
        let words = self.by_py.entry(py).or_default();
        if !words.iter().any(|w| w == &word) {
            words.push(word);
        }
    }

    fn boost(&self, py: &str, word: &str) -> i32 {
        let cnt = self
            .counts
            .get(&(py.to_string(), word.to_string()))
            .copied()
            .unwrap_or(0);
        if cnt == 0 {
            0
        } else {
            ((cnt as i32) * 420).min(3200)
        }
    }

    fn record(&mut self, py: &str, word: &str) {
        if py.is_empty() || word.is_empty() {
            return;
        }
        self.insert_mem(py.to_string(), word.to_string(), 1);
        self.save();
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut items: Vec<(&str, &str, u32)> = self
            .counts
            .iter()
            .map(|((py, w), &c)| (py.as_str(), w.as_str(), c))
            .collect();
        items.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(b.0)));
        items.truncate(MAX_USER_ENTRIES);
        let mut out = String::with_capacity(items.len() * 24);
        for (py, w, c) in items {
            out.push_str(py);
            out.push('\t');
            out.push_str(w);
            out.push('\t');
            out.push_str(&c.to_string());
            out.push('\n');
        }
        let tmp = path.with_extension("tsv.tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Look up single-syllable or exact space-separated phrase words, most frequent first.
#[cfg(test)]
pub fn lookup_words(py: &str) -> Vec<&'static str> {
    dict()
        .phrases
        .get(py)
        .map(|v| v.iter().map(|e| e.word.as_str()).collect())
        .unwrap_or_default()
}

/// An edge in the syllable segmentation DAG over `buf` byte indices.
#[derive(Clone)]
struct SylEdge {
    end: usize,
    syl: String,
    full: bool,
}

fn build_syl_edges(buf: &str, d: &Dict) -> Vec<Vec<SylEdge>> {
    let bytes = buf.as_bytes();
    let n = bytes.len();
    let mut adj = vec![Vec::new(); n];
    for i in 0..n {
        if bytes[i] == b'\'' {
            continue;
        }
        let max_len = 6.min(n - i);
        let mut any_full = false;
        for len in (1..=max_len).rev() {
            let slice = &buf[i..i + len];
            if slice.contains('\'') {
                continue;
            }
            if d.syllables.contains(slice) {
                // Rare standalone nasal interjections (`n`, `m`, `ng`) only match as a whole
                // buffer so they never steal trailing nasals off syllables (`jin`, `tian`, `an`).
                if matches!(slice, "n" | "m" | "ng") && buf.len() > len {
                    continue;
                }
                any_full = true;
                let mut end = i + len;
                if end < n && bytes[end] == b'\'' {
                    end += 1;
                }
                adj[i].push(SylEdge {
                    end,
                    syl: slice.to_string(),
                    full: true,
                });
            }
        }
        // Allow trailing incomplete syllable prefix at the very end of the buffer (e.g. `niha` -> `ni'ha`)
        if !any_full {
            for len in (1..=max_len).rev() {
                let end = i + len;
                if end == n {
                    let slice = &buf[i..end];
                    if !slice.contains('\'') && d.prefixes.contains(slice) {
                        adj[i].push(SylEdge {
                            end,
                            syl: slice.to_string(),
                            full: false,
                        });
                        break;
                    }
                }
            }
        }
    }
    adj
}

#[derive(Clone)]
struct BestPath {
    score: i32,
    text: String,
    py_key: String,
    preedit: String,
}

fn top_word_for_key(
    py_key: &str,
    d: &Dict,
    user: &UserLexicon,
) -> Option<(String, i32)> {
    let mut best_word: Option<String> = None;
    let mut best_score = i32::MIN;
    if let Some(list) = d.phrases.get(py_key) {
        for e in list.iter().take(12) {
            let s = e.weight as i32 + user.boost(py_key, &e.word);
            if s > best_score {
                best_score = s;
                best_word = Some(e.word.clone());
            }
        }
    }
    if let Some(uwords) = user.by_py.get(py_key) {
        for w in uwords {
            let s = 1100 + user.boost(py_key, w);
            if s > best_score {
                best_score = s;
                best_word = Some(w.clone());
            }
        }
    }
    best_word.map(|w| (w, best_score))
}

/// Enumerate syllable chains of length `1..=MAX_PHRASE_SYLS` starting at byte `start`.
fn collect_chains(
    start: usize,
    adj: &[Vec<SylEdge>],
    cur_syls: &mut Vec<String>,
    cur_pos: usize,
    all_full: bool,
    out: &mut Vec<(usize, Vec<String>, bool)>,
) {
    if !cur_syls.is_empty() {
        out.push((cur_pos, cur_syls.clone(), all_full));
    }
    if cur_syls.len() >= MAX_PHRASE_SYLS || cur_pos >= adj.len() {
        return;
    }
    for edge in &adj[cur_pos] {
        // Only follow full syllables internally; a partial prefix can only end the chain
        if !all_full {
            continue;
        }
        cur_syls.push(edge.syl.clone());
        collect_chains(start, adj, cur_syls, edge.end, edge.full, out);
        cur_syls.pop();
    }
}

/// Find the best partial-prefix word match for a trailing incomplete syllable (e.g. `ni ha` -> `ni hao` -> `你好`).
fn prefix_match_words(
    syls: &[String],
    d: &Dict,
    user: &UserLexicon,
    limit: usize,
) -> Vec<(String, String, i32)> {
    let Some(last_prefix) = syls.last() else {
        return Vec::new();
    };
    let head = if syls.len() > 1 {
        format!("{} ", syls[..syls.len() - 1].join(" "))
    } else {
        String::new()
    };
    let mut hits: Vec<(String, String, i32)> = Vec::new();
    for cand_syl in &d.syllables {
        if !cand_syl.starts_with(last_prefix.as_str()) {
            continue;
        }
        let full_key = format!("{head}{cand_syl}");
        if let Some(entries) = d.phrases.get(&full_key) {
            for e in entries.iter().take(4) {
                let s = e.weight as i32 + user.boost(&full_key, &e.word);
                hits.push((e.word.clone(), full_key.clone(), s));
            }
        }
    }
    hits.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    hits.truncate(limit);
    hits
}

/// Full-sentence Viterbi decode + multi-granularity candidate generation.
fn decode_candidates(buf: &str, d: &Dict, user: &UserLexicon) -> (String, Vec<Candidate>) {
    if buf.is_empty() {
        return (String::new(), Vec::new());
    }
    let clean_len = buf.len();
    let adj = build_syl_edges(buf, d);

    // 1. Unified Viterbi DP over byte offsets 0..=clean_len
    let mut dp: Vec<Option<BestPath>> = vec![None; clean_len + 1];
    dp[0] = Some(BestPath {
        score: 0,
        text: String::new(),
        py_key: String::new(),
        preedit: String::new(),
    });

    // Also capture exact phrase matches starting at byte 0 for rich candidate diversity
    let mut start_chains: Vec<(usize, Vec<String>, bool)> = Vec::new();
    let mut tmp = Vec::new();
    collect_chains(0, &adj, &mut tmp, 0, true, &mut start_chains);

    for i in 0..clean_len {
        let Some(prev) = dp[i].clone() else {
            continue;
        };
        let chains = if i == 0 {
            start_chains.clone()
        } else {
            let mut c = Vec::new();
            let mut t = Vec::new();
            collect_chains(i, &adj, &mut t, i, true, &mut c);
            c
        };
        for (end, syls, all_full) in chains {
            let key = syls.join(" ");
            let candidate = if all_full {
                top_word_for_key(&key, d, user).map(|(w, sc)| (w, key.clone(), sc))
            } else {
                prefix_match_words(&syls, d, user, 1)
                    .into_iter()
                    .next()
                    .map(|(w, fk, sc)| (w, fk, sc - 180))
            };
            let Some((word, matched_key, base_score)) = candidate else {
                continue;
            };
            // True log-probability cost model: every word/character edge is strictly negative
            // (`base_score - 2400 < 0`), so fewer longer multi-syllable words ALWAYS beat
            // fragmented single chars (`你好` > `你+好`, `今天+天气` > `进+天+天+气`, `白泽` > `白+则`)!
            let clamped = base_score.min(2200);
            let edge_score = clamped - 2400;
            let total_score = prev.score + edge_score;
            let better = dp[end].as_ref().is_none_or(|cur| total_score > cur.score);
            if better {
                let mut text = prev.text.clone();
                text.push_str(&word);
                let mut py_key = prev.py_key.clone();
                if !py_key.is_empty() {
                    py_key.push(' ');
                }
                py_key.push_str(&matched_key);
                let mut preedit = prev.preedit.clone();
                if !preedit.is_empty() {
                    preedit.push('\'');
                }
                preedit.push_str(&syls.join("'"));
                dp[end] = Some(BestPath {
                    score: total_score,
                    text,
                    py_key,
                    preedit,
                });
            }
        }
    }

    let mut out: Vec<Candidate> = Vec::with_capacity(48);
    let mut seen: HashSet<String> = HashSet::with_capacity(48);
    fn push_cand(
        out: &mut Vec<Candidate>,
        seen: &mut HashSet<String>,
        text: String,
        consumed_bytes: usize,
        py_key: String,
    ) {
        if !text.is_empty() && seen.insert(text.clone()) {
            out.push(Candidate {
                text,
                consumed_bytes,
                py_key,
            });
        }
    }

    // Determine best preedit display string
    let mut preedit = buf.to_string();

    // A. Full-sentence Viterbi winner (consumes entire buffer)
    if let Some(best) = &dp[clean_len] {
        preedit = best.preedit.clone();
        push_cand(&mut out, &mut seen, best.text.clone(), clean_len, best.py_key.clone());
    }

    // B. All exact full-buffer matches (sorted by score; covers e.g. `fang'an` AND `fan'gan`)
    let mut full_exact: Vec<(i32, String, String)> = Vec::new();
    for (end, syls, all_full) in &start_chains {
        if *end != clean_len {
            continue;
        }
        let key = syls.join(" ");
        if *all_full {
            if let Some(entries) = d.phrases.get(&key) {
                for e in entries.iter().take(16) {
                    let bonus = (syls.len() as i32 - 1) * 450;
                    let s = e.weight as i32 + user.boost(&key, &e.word) + bonus;
                    full_exact.push((s, e.word.clone(), key.clone()));
                }
            }
            if let Some(uwords) = user.by_py.get(&key) {
                for w in uwords {
                    let bonus = (syls.len() as i32 - 1) * 450;
                    let s = 1100 + user.boost(&key, w) + bonus;
                    full_exact.push((s, w.clone(), key.clone()));
                }
            }
            // Even when the trailing syllable is itself a valid short syllable (e.g. `niha` -> `ni ha`),
            // also surface high-frequency phrases whose last syllable extends it (`ni hao` -> `你好`)!
            if syls.len() >= 2 {
                for (w, fk, sc) in prefix_match_words(syls, d, user, 4) {
                    if fk != key && sc >= 1100 {
                        full_exact.push((sc - 80, w, fk));
                    }
                }
            }
        } else {
            for (w, fk, sc) in prefix_match_words(syls, d, user, 10) {
                full_exact.push((sc - 150, w, fk));
            }
        }
    }
    full_exact.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, word, py_key) in full_exact.into_iter().take(18) {
        push_cand(&mut out, &mut seen, word, clean_len, py_key);
    }

    // C. Initials (`简拼`, e.g. `bz` -> `白泽`, `nh` -> `你好`, `xbz` -> `小白泽`, `srf` -> `输入法`)
    if !buf.contains('\'') && (2..=4).contains(&clean_len) {
        if let Some(init_list) = d.initials.get(buf) {
            let mut scored: Vec<(i32, &InitialEntry)> = init_list
                .iter()
                .map(|e| (e.weight as i32 + user.boost(&e.py_key, &e.word), e))
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0));
            // When full-buffer isn't a valid single Chinese syllable (e.g. `bz`, `nh`, `xbz`, `srf`),
            // initials ARE the primary intent — insert right at the front!
            let promote_front = dp[clean_len].is_none()
                || (!d.syllables.contains(buf) && out.is_empty());
            if promote_front && preedit == buf {
                preedit = buf
                    .chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join("'");
            }
            for (_, e) in scored.into_iter().take(10) {
                push_cand(&mut out, &mut seen, e.word.clone(), clean_len, e.py_key.clone());
            }
        }
    }

    // D. Progressive partial-prefix phrases (e.g. for `nihaobaize`, offer `你好` consuming 5 bytes)
    let mut partial: Vec<(usize, i32, String, String)> = Vec::new();
    for (end, syls, all_full) in &start_chains {
        if *end >= clean_len || !*all_full || syls.len() < 2 {
            continue;
        }
        let key = syls.join(" ");
        if let Some(entries) = d.phrases.get(&key) {
            for e in entries.iter().take(6) {
                let s = e.weight as i32 + user.boost(&key, &e.word);
                partial.push((*end, s, e.word.clone(), key.clone()));
            }
        }
    }
    // Prefer longer consumed prefix first, then higher weight
    partial.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (end, _, word, py_key) in partial.into_iter().take(14) {
        push_cand(&mut out, &mut seen, word, end, py_key);
    }

    // E. First-syllable single characters (so user can ALWAYS pick any individual hanzi cleanly!)
    let mut first_singles: Vec<(usize, i32, String, String)> = Vec::new();
    for edge in &adj[0] {
        if edge.full {
            if let Some(entries) = d.phrases.get(&edge.syl) {
                for e in entries.iter().take(24) {
                    let s = e.weight as i32 + user.boost(&edge.syl, &e.word);
                    first_singles.push((edge.end, s, e.word.clone(), edge.syl.clone()));
                }
            }
        } else if clean_len <= 6 {
            for (w, fk, sc) in prefix_match_words(std::slice::from_ref(&edge.syl), d, user, 12) {
                first_singles.push((edge.end, sc, w, fk));
            }
        }
    }
    first_singles.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (end, _, word, py_key) in first_singles {
        if out.len() >= 48 {
            break;
        }
        push_cand(&mut out, &mut seen, word, end, py_key);
    }

    out.truncate(48);
    (preedit, out)
}

pub struct Ime {
    /// Raw typed letters (a-z and optional `'` syllable separator); empty = idle.
    pub buf: String,
    /// Segmented preview shown above candidates (e.g. `jin'tian'tian'qi`).
    preedit: String,
    /// Cached candidates for the current `buf`.
    cands: Vec<Candidate>,
    /// Start index of the current visible candidate page.
    page_start: usize,
    /// Accumulated partial commit prefix when user selects words mid-sentence (for learning).
    pending_py: String,
    pending_text: String,
    user: UserLexicon,
}

impl Default for Ime {
    fn default() -> Self {
        Self::new()
    }
}

impl Ime {
    /// Ephemeral IME without disk persistence (ideal for host unit tests).
    pub fn new() -> Self {
        Self {
            buf: String::new(),
            preedit: String::new(),
            cands: Vec::new(),
            page_start: 0,
            pending_py: String::new(),
            pending_text: String::new(),
            user: UserLexicon::default(),
        }
    }

    /// Persistent IME backed by `<home_dir>/ui/ime-user.tsv` for personal word-frequency learning.
    pub fn with_home(home_dir: &Path) -> Self {
        Self {
            user: UserLexicon::load(home_dir.join("ui/ime-user.tsv")),
            ..Self::new()
        }
    }

    pub fn is_composing(&self) -> bool {
        !self.buf.is_empty()
    }

    pub fn preedit(&self) -> &str {
        if self.preedit.is_empty() {
            &self.buf
        } else {
            &self.preedit
        }
    }

    pub fn candidates(&self) -> &[Candidate] {
        &self.cands
    }

    pub fn page_start(&self) -> usize {
        self.page_start
    }

    /// Advance the candidate page given how many candidates fit on the current strip width.
    pub fn next_page_by(&mut self, visible_count: usize) {
        if self.cands.is_empty() {
            self.page_start = 0;
            return;
        }
        let step = visible_count.max(1);
        if self.page_start + step < self.cands.len() {
            self.page_start += step;
        } else {
            self.page_start = 0;
        }
    }

    /// Commit candidate at absolute index `abs_idx` in `self.candidates()`.
    /// Supports progressive selection: consumes `cand.consumed_bytes` from `self.buf` and
    /// immediately re-decodes any remaining syllables!
    pub fn take_candidate_at(&mut self, abs_idx: usize) -> Option<String> {
        let cand = self.cands.get(abs_idx)?.clone();
        self.user.record(&cand.py_key, &cand.text);

        if !self.pending_py.is_empty() {
            self.pending_py.push(' ');
        }
        self.pending_py.push_str(&cand.py_key);
        self.pending_text.push_str(&cand.text);

        let consume = cand.consumed_bytes.min(self.buf.len());
        self.buf.drain(..consume);
        while self.buf.starts_with('\'') {
            self.buf.remove(0);
        }
        self.page_start = 0;
        if self.buf.is_empty() {
            // If user built a multi-word phrase progressively, also learn the combined phrase!
            if self.pending_text.chars().count() >= 2
                && self.pending_text.chars().count() <= 6
                && self.pending_text != cand.text
            {
                let full_py = std::mem::take(&mut self.pending_py);
                let full_txt = std::mem::take(&mut self.pending_text);
                self.user.record(&full_py, &full_txt);
            } else {
                self.pending_py.clear();
                self.pending_text.clear();
            }
            self.preedit.clear();
            self.cands.clear();
        } else {
            self.recompute();
        }
        Some(cand.text)
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.preedit.clear();
        self.cands.clear();
        self.page_start = 0;
        self.pending_py.clear();
        self.pending_text.clear();
    }

    fn recompute(&mut self) {
        if self.buf.is_empty() {
            self.preedit.clear();
            self.cands.clear();
            self.page_start = 0;
            return;
        }
        let (pre, cands) = decode_candidates(&self.buf, dict(), &self.user);
        self.preedit = pre;
        self.cands = cands;
        self.page_start = 0;
    }

    /// Feed one typed `InputEvent` while Chinese mode is active.
    pub fn feed(&mut self, ev: &InputEvent) -> Outcome {
        match ev {
            InputEvent::Text(s) => {
                if s.len() == 1 {
                    let ch = s.chars().next().unwrap();
                    if (ch.is_ascii_lowercase() || (ch == '\'' && !self.buf.is_empty() && !self.buf.ends_with('\'')))
                        && self.buf.len() < MAX_BUF
                    {
                        self.buf.push(ch);
                        self.recompute();
                        return Outcome::Consumed;
                    }
                }
                if !self.buf.is_empty() {
                    match s.as_str() {
                        // Space commits candidate #1 (or raw letters when unmatched)
                        " " => return Outcome::Commit(self.commit_top_or_raw()),
                        // Punctuation commits candidate #1 + punctuation seamlessly (mobile feel!)
                        "，" | "。" | "？" | "！" | "," | "." | "?" | "!" => {
                            let mut out = self.commit_top_or_raw();
                            out.push_str(s);
                            return Outcome::Commit(out);
                        }
                        _ => {}
                    }
                }
                Outcome::Pass
            }
            InputEvent::Key(KeyEvent::Backspace) => {
                if self.buf.pop().is_some() {
                    self.recompute();
                    Outcome::Consumed
                } else {
                    Outcome::Pass
                }
            }
            InputEvent::Key(KeyEvent::Esc) if !self.buf.is_empty() => {
                self.clear();
                Outcome::Consumed
            }
            // Mixed English escape hatch: pressing Enter while composing commits raw letters
            // directly (e.g. typing `claude` + Enter sends "claude" without switching modes!).
            InputEvent::Key(KeyEvent::Enter) if !self.buf.is_empty() => {
                let raw = self.buf.replace('\'', "");
                self.clear();
                Outcome::Commit(raw)
            }
            _ => Outcome::Pass,
        }
    }

    fn commit_top_or_raw(&mut self) -> String {
        if let Some(text) = self.take_candidate_at(0) {
            if !self.buf.is_empty() {
                // If #1 was partial (rare), flush remainder cleanly so Space never leaves orphan letters
                let rem = std::mem::take(&mut self.buf).replace('\'', "");
                self.clear();
                return format!("{text}{rem}");
            }
            text
        } else {
            let raw = self.buf.replace('\'', "");
            self.clear();
            raw
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(ime: &mut Ime, s: &str) {
        for ch in s.chars() {
            assert_eq!(
                ime.feed(&InputEvent::Text(ch.to_string())),
                Outcome::Consumed
            );
        }
    }

    #[test]
    fn dictionary_loads_50k_gb2312_entries_and_common_words() {
        let d = dict();
        let total_entries: usize = d.phrases.values().map(Vec::len).sum();
        assert!(d.syllables.len() > 400);
        assert!(total_entries > 50_000, "got {total_entries} entries");
        assert_eq!(lookup_words("ni").first().copied(), Some("你"));
        assert_eq!(lookup_words("bai ze").first().copied(), Some("白泽"));
        assert_eq!(lookup_words("shu ru fa").first().copied(), Some("输入法"));
        assert_eq!(lookup_words("wei xin").first().copied(), Some("微信"));
        assert_eq!(lookup_words("shu du").first().copied(), Some("数独"));
    }

    #[test]
    fn full_sentence_viterbi_decodes_natural_chinese_sentences() {
        let mut ime = Ime::new();

        type_str(&mut ime, "jintiantianqizenmeyang");
        assert_eq!(ime.preedit(), "jin'tian'tian'qi'zen'me'yang");
        assert_eq!(
            ime.candidates().first().map(|c| c.text.as_str()),
            Some("今天天气怎么样")
        );
        assert_eq!(
            ime.feed(&InputEvent::Text(" ".into())),
            Outcome::Commit("今天天气怎么样".into())
        );
        assert!(!ime.is_composing());

        type_str(&mut ime, "nihaobaize");
        assert_eq!(
            ime.candidates().first().map(|c| c.text.as_str()),
            Some("你好白泽")
        );
        // Punctuation commits candidate + punctuation cleanly!
        assert_eq!(
            ime.feed(&InputEvent::Text("。".into())),
            Outcome::Commit("你好白泽。".into())
        );
    }

    #[test]
    fn handles_syllable_ambiguity_and_manual_separator() {
        let mut ime = Ime::new();
        type_str(&mut ime, "fangan");
        let words: Vec<&str> = ime.candidates().iter().map(|c| c.text.as_str()).collect();
        assert!(words.contains(&"方案"), "expected 方案 in {words:?}");
        assert!(words.contains(&"反感"), "expected 反感 in {words:?}");

        ime.clear();
        type_str(&mut ime, "xi'an");
        assert_eq!(ime.candidates().first().map(|c| c.text.as_str()), Some("西安"));
    }

    #[test]
    fn supports_initials_jianpin_and_prefix_typing() {
        let mut ime = Ime::new();

        // Initials (简拼)
        type_str(&mut ime, "bz");
        let bz: Vec<&str> = ime.candidates().iter().map(|c| c.text.as_str()).collect();
        assert!(bz.contains(&"白泽"), "expected 白泽 in {bz:?}");

        ime.clear();
        type_str(&mut ime, "xbz");
        assert_eq!(
            ime.candidates().first().map(|c| c.text.as_str()),
            Some("小白泽")
        );

        ime.clear();
        type_str(&mut ime, "nh");
        let nh: Vec<&str> = ime.candidates().iter().map(|c| c.text.as_str()).collect();
        assert!(nh.contains(&"你好"), "expected 你好 in {nh:?}");

        // Trailing partial prefix (`niha` -> `你好`)
        ime.clear();
        type_str(&mut ime, "niha");
        let niha: Vec<&str> = ime.candidates().iter().map(|c| c.text.as_str()).collect();
        assert!(niha.contains(&"你好"), "expected 你好 for partial niha in {niha:?}");
    }

    #[test]
    fn progressive_partial_commit_leaves_remaining_syllables_active() {
        let mut ime = Ime::new();
        type_str(&mut ime, "nihaobaize");
        let idx = ime
            .candidates()
            .iter()
            .position(|c| c.text == "你好")
            .expect("你好 must appear as progressive prefix candidate");
        assert_eq!(ime.take_candidate_at(idx).as_deref(), Some("你好"));
        assert_eq!(ime.buf, "baize");
        assert_eq!(ime.candidates().first().map(|c| c.text.as_str()), Some("白泽"));
        assert_eq!(ime.take_candidate_at(0).as_deref(), Some("白泽"));
        assert!(!ime.is_composing());
    }

    #[test]
    fn mixed_english_escape_and_negative_inputs_never_trap_user() {
        let mut ime = Ime::new();
        // Enter commits raw English letters verbatim while composing
        type_str(&mut ime, "claude");
        assert_eq!(
            ime.feed(&InputEvent::Key(KeyEvent::Enter)),
            Outcome::Commit("claude".into())
        );
        assert!(!ime.is_composing());

        // Empty buffer passes Enter and Backspace through unchanged
        assert_eq!(ime.feed(&InputEvent::Key(KeyEvent::Enter)), Outcome::Pass);
        assert_eq!(
            ime.feed(&InputEvent::Key(KeyEvent::Backspace)),
            Outcome::Pass
        );

        // Non-pinyin garbage + Space commits raw letters cleanly
        type_str(&mut ime, "qqq");
        assert_eq!(
            ime.feed(&InputEvent::Text(" ".into())),
            Outcome::Commit("qqq".into())
        );

        // Esc cancels half-typed input without leaking to app
        type_str(&mut ime, "zhong");
        assert_eq!(ime.feed(&InputEvent::Key(KeyEvent::Esc)), Outcome::Consumed);
        assert!(!ime.is_composing());
    }

    #[test]
    fn user_lexicon_learns_and_persists_across_restarts() {
        let dir = std::env::temp_dir().join(format!("baize-ime-user-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ui")).unwrap();

        {
            let mut ime = Ime::with_home(&dir);
            type_str(&mut ime, "shudu");
            // Pick a non-first candidate ("数度") multiple times to promote it
            let alt_idx = ime
                .candidates()
                .iter()
                .position(|c| c.text == "数度")
                .expect("数度 should be in shudu candidates");
            for _ in 0..3 {
                ime.clear();
                type_str(&mut ime, "shudu");
                let idx = ime
                    .candidates()
                    .iter()
                    .position(|c| c.text == "数度")
                    .unwrap_or(alt_idx);
                assert_eq!(ime.take_candidate_at(idx).as_deref(), Some("数度"));
            }
        }

        // Reload fresh IME instance from disk — learned word MUST rank #1!
        let mut ime2 = Ime::with_home(&dir);
        type_str(&mut ime2, "shudu");
        assert_eq!(ime2.candidates().first().map(|c| c.text.as_str()), Some("数度"));
        assert!(dir.join("ui/ime-user.tsv").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
