//! 第三期命令：技能检索。

use crate::{ai, db, search, AppState, CmdResult};
use serde::Serialize;
use tauri::{AppHandle, Manager};

const MAX_HITS: usize = 15;

fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> impl std::future::Future<Output = CmdResult<T>> {
    async move { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())? }
}

// ---------- 技能检索 ----------

#[derive(Serialize)]
pub struct SkillHit {
    note: db::Note,
    score: f32,
    reasons: Vec<String>,
}

#[derive(Serialize)]
pub struct SearchResult {
    /// "semantic"（Gemini 向量）或 "keyword"（本地关键词）
    mode: String,
    /// AI 检索失败、退回关键词时的原因
    warning: Option<String>,
    hits: Vec<SkillHit>,
}

fn keyword_hits(rows: &[db::SkillRow], query: &str) -> Vec<SkillHit> {
    let mut hits: Vec<SkillHit> = rows
        .iter()
        .map(|r| {
            let s = search::keyword_score(query, &r.note.content, &r.note.note, &r.note.tags);
            SkillHit { note: r.note.clone(), score: s.score, reasons: s.reasons }
        })
        .filter(|h| h.score > 0.0)
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(MAX_HITS);
    hits
}

fn semantic_hits(app: &AppHandle, key: &str, query: &str) -> CmdResult<Vec<SkillHit>> {
    let state = app.state::<AppState>();
    let rows = db::skills_for_search(&state.db.lock().unwrap())?;
    // 先把缺失或过期的向量补上（只算一次，之后存在本地）
    let stale: Vec<&db::SkillRow> = rows.iter().filter(|r| r.needs_embedding(ai::EMBED_MODEL)).collect();
    let mut fresh: std::collections::HashMap<String, Vec<f32>> = Default::default();
    if !stale.is_empty() {
        let texts: Vec<String> = stale.iter().map(|r| r.embed_text()).collect();
        let vecs = ai::embed(key, &texts, false)?;
        let conn = state.db.lock().unwrap();
        for (r, v) in stale.iter().zip(vecs) {
            db::set_embedding(&conn, &r.note.id, &search::vec_to_blob(&v), ai::EMBED_MODEL)?;
            fresh.insert(r.note.id.clone(), v);
        }
    }
    let q = ai::embed(key, &[query.to_string()], true)?.pop().unwrap_or_default();
    let mut hits: Vec<SkillHit> = rows
        .iter()
        .map(|r| {
            let v = fresh
                .remove(&r.note.id)
                .or_else(|| r.embedding.as_deref().map(search::blob_to_vec))
                .unwrap_or_default();
            let cos = search::cosine(&q, &v);
            let kw = search::keyword_score(query, &r.note.content, &r.note.note, &r.note.tags);
            let mut reasons = vec![format!("语义相似度 {:.0}%", cos.max(0.0) * 100.0)];
            reasons.extend(kw.reasons);
            SkillHit { note: r.note.clone(), score: cos + kw.score * 0.05, reasons }
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    // 保留明显相关的；相似度太低的不显示，至少给 3 条参考
    let keep = hits.iter().filter(|h| h.score >= 0.55).count().max(3.min(hits.len()));
    hits.truncate(keep.min(MAX_HITS));
    Ok(hits)
}

#[tauri::command]
pub async fn search_skills(app: AppHandle, query: String) -> CmdResult<SearchResult> {
    let query = query.trim().to_string();
    if query.is_empty() {
        return Err("先描述一下你要做的任务。".into());
    }
    blocking(move || {
        let rows = db::skills_for_search(&app.state::<AppState>().db.lock().unwrap())?;
        if rows.is_empty() {
            return Ok(SearchResult { mode: "keyword".into(), warning: None, hits: vec![] });
        }
        if let Some(key) = ai::load_key() {
            match semantic_hits(&app, &key, &query) {
                Ok(hits) => return Ok(SearchResult { mode: "semantic".into(), warning: None, hits }),
                Err(e) => {
                    return Ok(SearchResult {
                        mode: "keyword".into(),
                        warning: Some(format!("AI 检索失败，已改用关键词：{e}")),
                        hits: keyword_hits(&rows, &query),
                    })
                }
            }
        }
        Ok(SearchResult { mode: "keyword".into(), warning: None, hits: keyword_hits(&rows, &query) })
    })
    .await
}
