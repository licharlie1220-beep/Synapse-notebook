//! 第三期命令：技能检索。

use crate::{ai, db, review, search, AppState, CmdResult};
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
    /// "semantic"（AI 向量）或 "keyword"（本地关键词）
    mode: String,
    /// 当前 AI 服务名；没配置时为空
    provider: Option<String>,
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

fn semantic_hits(app: &AppHandle, cfg: &ai::Config, query: &str) -> CmdResult<Vec<SkillHit>> {
    let state = app.state::<AppState>();
    let rows = db::skills_for_search(&state.db.lock().unwrap())?;
    // 先把缺失或过期的向量补上（只算一次，之后存在本地）
    let embed_id = cfg.embed_id();
    let stale: Vec<&db::SkillRow> = rows.iter().filter(|r| r.needs_embedding(&embed_id)).collect();
    let mut fresh: std::collections::HashMap<String, Vec<f32>> = Default::default();
    if !stale.is_empty() {
        let texts: Vec<String> = stale.iter().map(|r| r.embed_text()).collect();
        let vecs = ai::embed(cfg, &texts, false)?;
        let conn = state.db.lock().unwrap();
        for (r, v) in stale.iter().zip(vecs) {
            db::set_embedding(&conn, &r.note.id, &search::vec_to_blob(&v), &embed_id)?;
            fresh.insert(r.note.id.clone(), v);
        }
    }
    let q = ai::embed(cfg, &[query.to_string()], true)?.pop().unwrap_or_default();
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
        let (rows, cfg) = {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            (db::skills_for_search(&conn)?, review::ai_config(&conn))
        };
        let provider = cfg.as_ref().map(|c| c.provider.name().to_string());
        let keyword = |warning| SearchResult { mode: "keyword".into(), provider: provider.clone(), warning, hits: keyword_hits(&rows, &query) };
        if rows.is_empty() {
            return Ok(keyword(None));
        }
        match cfg.filter(|c| c.can_embed()) {
            Some(cfg) => match semantic_hits(&app, &cfg, &query) {
                Ok(hits) => Ok(SearchResult { mode: "semantic".into(), provider: provider.clone(), warning: None, hits }),
                Err(e) => Ok(keyword(Some(format!("AI 检索失败，已改用关键词：{e}")))),
            },
            None => Ok(keyword(None)),
        }
    })
    .await
}
