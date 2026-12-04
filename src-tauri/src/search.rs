//! 技能检索的打分。纯函数，便于测试。
//!
//! - 无 API：关键词打分。中文按相邻两字（bigram）切分，英文按单词，标签命中加权。
//! - 有 API：向量余弦相似度为主，关键词分作为补充。

use std::collections::HashSet;

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

/// 英文常见虚词，不参与关键词匹配，否则 the / with 这类词会抬高分数、出现在匹配原因里。
const EN_STOPWORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "all", "also", "am", "an", "and", "any", "are", "as", "at",
    "be", "been", "before", "being", "below", "between", "both", "but", "by", "can", "could", "did", "do",
    "does", "doing", "down", "during", "each", "few", "for", "from", "further", "had", "has", "have",
    "having", "he", "her", "here", "hers", "him", "his", "how", "if", "in", "into", "is", "it", "its",
    "just", "me", "more", "most", "my", "no", "nor", "not", "now", "of", "off", "on", "once", "only",
    "or", "other", "our", "ours", "out", "over", "own", "same", "she", "should", "so", "some", "such",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "those", "through",
    "to", "too", "under", "until", "up", "us", "very", "was", "we", "were", "what", "when", "where",
    "which", "while", "who", "whom", "why", "will", "with", "would", "you", "your", "yours",
    "want", "need",
];

fn is_stopword(w: &str) -> bool {
    EN_STOPWORDS.contains(&w)
}

/// 切词：英文/数字按连续片段（小写，去掉常见虚词），中文按 bigram（单字片段保留单字）。
pub fn tokens(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut word = String::new();
    let mut cjk: Vec<char> = Vec::new();
    let flush_word = |w: &mut String, out: &mut HashSet<String>| {
        if w.chars().count() >= 2 {
            let lower = w.to_lowercase();
            if !is_stopword(&lower) {
                out.insert(lower);
            }
        }
        w.clear();
    };
    let flush_cjk = |c: &mut Vec<char>, out: &mut HashSet<String>| {
        if c.len() == 1 {
            out.insert(c[0].to_string());
        }
        for pair in c.windows(2) {
            out.insert(pair.iter().collect());
        }
        c.clear();
    };
    for ch in text.chars() {
        if is_cjk(ch) {
            flush_word(&mut word, &mut out);
            cjk.push(ch);
        } else if ch.is_alphanumeric() {
            flush_cjk(&mut cjk, &mut out);
            word.push(ch);
        } else {
            flush_word(&mut word, &mut out);
            flush_cjk(&mut cjk, &mut out);
        }
    }
    flush_word(&mut word, &mut out);
    flush_cjk(&mut cjk, &mut out);
    out
}

pub struct Scored {
    pub score: f32,
    pub reasons: Vec<String>,
}

/// 关键词分，0 表示不相关。
pub fn keyword_score(query: &str, content: &str, note: &str, tags: &[String]) -> Scored {
    keyword_score_lang(query, content, note, tags, crate::i18n::Lang::Zh)
}

pub fn keyword_score_lang(query: &str, content: &str, note: &str, tags: &[String], lang: crate::i18n::Lang) -> Scored {
    let q = tokens(query);
    if q.is_empty() {
        return Scored { score: 0.0, reasons: vec![] };
    }
    let q_lower = query.to_lowercase();
    let mut score = 0.0;
    let mut reasons = Vec::new();

    for t in tags {
        let tl = t.to_lowercase();
        let tag_tokens = tokens(t);
        let overlap = tag_tokens.intersection(&q).count();
        if q_lower.contains(&tl) {
            score += 3.0;
            reasons.push(if lang.is_en() { format!("Tag \"{t}\"") } else { format!("标签“{t}”") });
        } else if !tag_tokens.is_empty() && overlap * 2 >= tag_tokens.len() {
            score += 1.5;
            reasons.push(if lang.is_en() { format!("Tag \"{t}\"") } else { format!("标签“{t}”") });
        }
    }

    let body = tokens(&format!("{content} {note}"));
    let hits: Vec<&String> = q.iter().filter(|t| body.contains(*t)).collect();
    if !hits.is_empty() {
        let ratio = hits.len() as f32 / q.len() as f32;
        score += ratio * 2.0;
        let mut words: Vec<&str> = hits.iter().map(|s| s.as_str()).collect();
        words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
        words.truncate(4);
        reasons.push(if lang.is_en() {
            format!("Matches \"{}\"", words.join(", "))
        } else {
            format!("内容含“{}”", words.join("、"))
        });
    }
    Scored { score, reasons }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na.sqrt() * nb.sqrt()) }
}

pub fn vec_to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

pub fn blob_to_vec(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_mixed_text() {
        let t = tokens("用Rust写桌面工具, SendInput!");
        assert!(t.contains("rust"));
        assert!(t.contains("sendinput"));
        assert!(t.contains("桌面"));
        assert!(t.contains("工具"));
        assert!(t.contains("用"));
    }

    #[test]
    fn tag_hit_outranks_body_hit() {
        let tags = vec!["写周报".to_string()];
        let a = keyword_score("这周要写周报", "数据透视表汇总", "", &tags);
        let b = keyword_score("这周要写周报", "周报模板怎么写", "", &[]);
        assert!(a.score > b.score, "{} vs {}", a.score, b.score);
        assert!(a.reasons[0].contains("写周报"));
        assert_eq!(keyword_score("前端开发", "SQLite WAL", "", &[]).score, 0.0);
    }

    #[test]
    fn english_keyword_reasons() {
        let tags = vec!["rust".to_string()];
        let hit = keyword_score_lang("build a rust tray app", "tauri desktop guide", "", &tags, crate::i18n::Lang::En);
        assert!(hit.score > 0.0);
        assert_eq!(hit.reasons[0], "Tag \"rust\"");
    }

    #[test]
    fn english_stopwords_do_not_match() {
        let t = tokens("Build a tool with the database and SQLite");
        assert!(!t.contains("the") && !t.contains("with") && !t.contains("and"));
        assert!(t.contains("build") && t.contains("database") && t.contains("sqlite"));
        let miss = keyword_score_lang("set up the project with a plan", "notes on the history of the web", "", &[], crate::i18n::Lang::En);
        assert_eq!(miss.score, 0.0);
    }

    #[test]
    fn vectors_roundtrip_and_cosine() {
        let v = vec![1.0, 0.5, -2.0];
        assert_eq!(blob_to_vec(&vec_to_blob(&v)), v);
        assert!((cosine(&v, &v) - 1.0).abs() < 1e-6);
        assert_eq!(cosine(&v, &[1.0]), 0.0);
    }
}
