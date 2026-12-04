//! 第三期命令：技能检索；0.6 共用向量补算与“主攻方向”相关度排序。

use crate::i18n::{self, Lang};
use crate::{ai, db, review, search, AppState, CmdResult};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

const MAX_HITS: usize = 15;
const EMBED_CHUNK_SIZE: usize = 10;

fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> impl std::future::Future<Output = CmdResult<T>> {
    async move { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())? }
}

/// 把缺失或过期的向量按小批次（10 条）补齐：每完成一批立即写库并释放锁。
/// 中途任何一批失败，前面已成功的批次已持久化到本地，下次不会重复消耗额度。
pub(crate) fn ensure_embeddings(
    app: &AppHandle,
    cfg: &ai::Config,
    rows: &[db::SkillRow],
    lang: Lang,
) -> CmdResult<HashMap<String, Vec<f32>>> {
    let embed_id = cfg.embed_id();
    let mut vecs_by_id: HashMap<String, Vec<f32>> = HashMap::with_capacity(rows.len());
    let mut stale: Vec<&db::SkillRow> = Vec::new();
    for r in rows {
        if r.needs_embedding(&embed_id) {
            stale.push(r);
        } else if let Some(b) = r.embedding.as_deref() {
            vecs_by_id.insert(r.note.id.clone(), search::blob_to_vec(b));
        }
    }
    for chunk in stale.chunks(EMBED_CHUNK_SIZE) {
        let texts: Vec<String> = chunk.iter().map(|r| r.embed_text()).collect();
        let vecs = ai::embed(cfg, &texts, false, lang)?;
        let state = app.state::<AppState>();
        let conn = state.db.lock().unwrap();
        for (r, v) in chunk.iter().zip(vecs) {
            db::set_embedding(&conn, &r.note.id, &search::vec_to_blob(&v), &embed_id)?;
            vecs_by_id.insert(r.note.id.clone(), v);
        }
    }
    Ok(vecs_by_id)
}

fn emit_embeddings_progress(app: &AppHandle, running: bool, done: usize, total: usize, error: Option<String>) {
    let _ = app.emit_to(
        "main",
        "embeddings-progress",
        serde_json::json!({
            "running": running,
            "done": done,
            "total": total,
            "error": error,
        }),
    );
}

/// 历史笔记缺失向量较多时，在后台逐批补算并每批立即落库；单实例防重入，出错即停不重复烧额度。
fn spawn_embed_backfill(app: AppHandle, cfg: ai::Config, stale: Vec<db::SkillRow>, lang: Lang) {
    if stale.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    if state.embedding_running.swap(true, Ordering::SeqCst) {
        return;
    }
    let total = stale.len();
    emit_embeddings_progress(&app, true, 0, total, None);
    std::thread::spawn(move || {
        let embed_id = cfg.embed_id();
        let mut done = 0usize;
        for chunk in stale.chunks(EMBED_CHUNK_SIZE) {
            let texts: Vec<String> = chunk.iter().map(|r| r.embed_text()).collect();
            match ai::embed(&cfg, &texts, false, lang) {
                Ok(vecs) => {
                    let st = app.state::<AppState>();
                    let conn = st.db.lock().unwrap();
                    for (r, v) in chunk.iter().zip(vecs) {
                        let _ = db::set_embedding(&conn, &r.note.id, &search::vec_to_blob(&v), &embed_id);
                    }
                    done += chunk.len();
                    emit_embeddings_progress(&app, done < total, done, total, None);
                }
                Err(e) => {
                    log::warn!("后台补算笔记向量中断（已完成 {done}/{total}，进度已保存）：{e}");
                    app.state::<AppState>().embedding_running.store(false, Ordering::SeqCst);
                    emit_embeddings_progress(&app, false, done, total, Some(e));
                    return;
                }
            }
            if done < total {
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        }
        app.state::<AppState>().embedding_running.store(false, Ordering::SeqCst);
    });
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

fn keyword_hits(rows: &[db::SkillRow], query: &str, lang: Lang) -> Vec<SkillHit> {
    let mut hits: Vec<SkillHit> = rows
        .iter()
        .map(|r| {
            let s = search::keyword_score_lang(query, &r.note.content, &r.note.note, &r.note.tags, lang);
            SkillHit { note: r.note.clone(), score: s.score, reasons: s.reasons }
        })
        .filter(|h| h.score > 0.0)
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(MAX_HITS);
    hits
}

fn semantic_hits(app: &AppHandle, cfg: &ai::Config, query: &str, lang: Lang) -> CmdResult<Vec<SkillHit>> {
    let rows = db::skills_for_search(&app.state::<AppState>().db.lock().unwrap())?;
    let mut vecs_by_id = ensure_embeddings(app, cfg, &rows, lang)?;
    let q = ai::embed(cfg, &[query.to_string()], true, lang)?.pop().unwrap_or_default();
    let mut hits: Vec<SkillHit> = rows
        .iter()
        .map(|r| {
            let v = vecs_by_id.remove(&r.note.id).unwrap_or_default();
            let cos = search::cosine(&q, &v);
            let kw = search::keyword_score_lang(query, &r.note.content, &r.note.note, &r.note.tags, lang);
            let pct = cos.max(0.0) * 100.0;
            let mut reasons = vec![if lang.is_en() {
                format!("Semantic similarity {pct:.0}%")
            } else {
                format!("语义相似度 {pct:.0}%")
            }];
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
    blocking(move || {
        let (rows, cfg, lang) = {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            let lang = i18n::current(&conn);
            if query.is_empty() {
                return Err(lang.pick("先描述一下你要做的任务。", "Describe the task you're about to work on first.").into());
            }
            (db::skills_for_search(&conn)?, review::ai_config(&conn), lang)
        };
        let provider = cfg.as_ref().map(|c| c.provider.name_for(lang).to_string());
        let keyword = |warning| SearchResult { mode: "keyword".into(), provider: provider.clone(), warning, hits: keyword_hits(&rows, &query, lang) };
        if rows.is_empty() {
            return Ok(keyword(None));
        }
        match cfg.filter(|c| c.can_embed()) {
            Some(cfg) => match semantic_hits(&app, &cfg, &query, lang) {
                Ok(hits) => Ok(SearchResult { mode: "semantic".into(), provider: provider.clone(), warning: None, hits }),
                Err(e) => {
                    let msg = if lang.is_en() {
                        format!("AI search failed; fell back to keyword matching: {e}")
                    } else {
                        format!("AI 检索失败，已改用关键词：{e}")
                    };
                    Ok(keyword(Some(msg)))
                }
            },
            None => Ok(keyword(None)),
        }
    })
    .await
}

// ---------- 0.6：主攻方向相关度排序 ----------

/// 纯函数排序：星标优先 → 相关度降序 → 创建时间降序。
/// `semantic` 为 `Some((focus_vec, note_vecs))` 时使用向量余弦相似度；为 `None` 时退回关键词打分。
pub(crate) fn rank_by_focus(
    rows: Vec<db::SkillRow>,
    focus: &str,
    semantic: Option<(&[f32], &HashMap<String, Vec<f32>>)>,
) -> Vec<db::Note> {
    let mut scored: Vec<(db::Note, f32)> = rows
        .into_iter()
        .map(|r| {
            let mut n = r.note;
            let (raw, visual) = match semantic {
                Some((fv, nvs)) => match nvs.get(&n.id) {
                    Some(nv) if !nv.is_empty() => {
                        let cos = search::cosine(fv, nv);
                        let vis = ((cos - 0.35) / 0.45).clamp(0.0, 1.0);
                        (cos, (vis >= 0.05).then_some(vis))
                    }
                    _ => {
                        // 尚未算好向量的笔记先用关键词打分临时排序，不阻塞列表首屏
                        let s = search::keyword_score(focus, &n.content, &n.note, &n.tags).score;
                        let vis = if s > 0.0 { Some((s / 4.0).clamp(0.06, 0.45)) } else { None };
                        ((s / 4.0).clamp(0.0, 0.45), vis)
                    }
                },
                None => {
                    let s = search::keyword_score(focus, &n.content, &n.note, &n.tags).score;
                    let vis = if s > 0.0 { Some((s / 3.0).clamp(0.08, 1.0)) } else { None };
                    (s, vis)
                }
            };
            n.relevance = visual;
            (n, raw)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.starred
            .cmp(&a.0.starred)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| b.0.created_at.cmp(&a.0.created_at))
    });
    scored.into_iter().map(|(n, _)| n).collect()
}

/// 按当前主攻方向实时计算相关度并排序。
/// - 缺失向量 <= 10 条时同步算完并落库；
/// - 缺失向量 > 10 条时（如首次开启），立刻用已有向量 + 关键词兜底返回，同时在后台分批补算落库，算完后自动刷新；
/// - 断网或向量接口报错时静默退回关键词打分，且已算出的批次全部保留。
pub(crate) fn list_by_focus(
    app: &AppHandle,
    category: Option<&str>,
    query: Option<&str>,
) -> CmdResult<Vec<db::Note>> {
    let (focus, rows, cfg, cached_focus, lang) = {
        let state = app.state::<AppState>();
        let conn = state.db.lock().unwrap();
        let lang = i18n::current(&conn);
        let focus = db::get_focus(&conn);
        if focus.trim().is_empty() {
            return db::list_notes(&conn, category, query, false);
        }
        let rows = db::notes_for_relevance(&conn, category, query)?;
        let cfg = review::ai_config(&conn);
        let cached = cfg
            .as_ref()
            .filter(|c| c.can_embed())
            .and_then(|c| db::get_cached_focus_embedding(&conn, &focus, &c.embed_id()));
        (focus, rows, cfg, cached, lang)
    };
    if rows.is_empty() {
        return Ok(vec![]);
    }
    if let Some(cfg) = cfg.filter(|c| c.can_embed()) {
        let embed_id = cfg.embed_id();
        let stale: Vec<db::SkillRow> = rows.iter().filter(|r| r.needs_embedding(&embed_id)).cloned().collect();
        if stale.len() <= EMBED_CHUNK_SIZE {
            let embed_res: CmdResult<(Vec<f32>, HashMap<String, Vec<f32>>)> = (|| {
                let note_vecs = ensure_embeddings(app, &cfg, &rows, lang)?;
                let focus_vec = match cached_focus {
                    Some(v) => v,
                    None => {
                        let v = ai::embed(&cfg, &[focus.clone()], true, lang)?
                            .pop()
                            .filter(|v| !v.is_empty())
                            .ok_or_else(|| lang.pick("主攻方向向量为空", "Empty focus embedding").to_string())?;
                        let st = app.state::<AppState>();
                        let conn = st.db.lock().unwrap();
                        let _ = db::set_cached_focus_embedding(&conn, &focus, &embed_id, &v);
                        v
                    }
                };
                Ok((focus_vec, note_vecs))
            })();
            match embed_res {
                Ok((fv, nvs)) => return Ok(rank_by_focus(rows, &focus, Some((&fv, &nvs)))),
                Err(e) => log::warn!("主攻方向向量计算失败，静默退回关键词打分：{e}"),
            }
        } else {
            // 缺失向量较多：先用已有向量 + 关键词立即返回，同时后台分批补算并每批落库
            let existing_vecs: HashMap<String, Vec<f32>> = rows
                .iter()
                .filter(|r| !r.needs_embedding(&embed_id))
                .filter_map(|r| r.embedding.as_deref().map(|b| (r.note.id.clone(), search::blob_to_vec(b))))
                .collect();
            let focus_vec = match cached_focus {
                Some(v) => Some(v),
                None => match ai::embed(&cfg, &[focus.clone()], true, lang) {
                    Ok(mut vs) => vs.pop().filter(|v| !v.is_empty()).map(|v| {
                        let st = app.state::<AppState>();
                        let conn = st.db.lock().unwrap();
                        let _ = db::set_cached_focus_embedding(&conn, &focus, &embed_id, &v);
                        v
                    }),
                    Err(e) => {
                        log::warn!("主攻方向向量计算失败，静默退回关键词打分：{e}");
                        None
                    }
                },
            };
            if let Some(fv) = focus_vec {
                spawn_embed_backfill(app.clone(), cfg, stale, lang);
                return Ok(rank_by_focus(rows, &focus, Some((&fv, &existing_vecs))));
            }
        }
    }
    Ok(rank_by_focus(rows, &focus, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, content: &str, starred: bool, created_at: i64, tags: &[&str]) -> db::SkillRow {
        db::SkillRow {
            note: db::Note {
                id: id.into(),
                category: "knowledge".into(),
                content: content.into(),
                note: String::new(),
                source_title: String::new(),
                source_app: String::new(),
                source_url: None,
                created_at,
                updated_at: created_at,
                status: "inbox".into(),
                review_week: None,
                plan_text: None,
                knowledge_category: None,
                tags: tags.iter().map(|s| (*s).to_string()).collect(),
                done_at: None,
                reviewed_at: None,
                starred,
                ai_summary: None,
                relevance: None,
            },
            embedding: None,
            embedding_model: None,
            embedded_at: None,
        }
    }

    #[test]
    fn keyword_ranking_respects_star_then_relevance_then_time() {
        let rows = vec![
            row("old-rel", "Rust 与 Tauri 桌面客户端打包", false, 10, &[]),
            row("new-unrel", "今天买菜做红烧排骨", false, 30, &[]),
            row("new-unrel-older", "周末去公园散步", false, 20, &[]),
            row("star-unrel", "虽然不相关但标了星", true, 5, &[]),
        ];
        let out = rank_by_focus(rows, "Rust 桌面客户端", None);
        let ids: Vec<&str> = out.iter().map(|n| n.id.as_str()).collect();
        // 星标最前；其次相关度命中；无相关度的两条按时间倒序
        assert_eq!(ids, vec!["star-unrel", "old-rel", "new-unrel", "new-unrel-older"]);
        assert!(out[1].relevance.is_some());
        assert!(out[2].relevance.is_none());
    }

    #[test]
    fn semantic_ranking_changes_immediately_when_focus_changes() {
        let mut nvs = HashMap::new();
        nvs.insert("rust".to_string(), vec![1.0, 0.0]);
        nvs.insert("cooking".to_string(), vec![0.0, 1.0]);
        let make_rows = || vec![row("rust", "Rust 笔记", false, 10, &[]), row("cooking", "做饭笔记", false, 20, &[])];

        let out1 = rank_by_focus(make_rows(), "写代码", Some((&[0.95, 0.05], &nvs)));
        assert_eq!(out1[0].id, "rust");
        assert!(out1[0].relevance.unwrap() > 0.8);

        // 改了主攻方向向量后，排序立即切换，无需重算笔记本身的向量
        let out2 = rank_by_focus(make_rows(), "学做菜", Some((&[0.05, 0.95], &nvs)));
        assert_eq!(out2[0].id, "cooking");
        assert!(out2[0].relevance.unwrap() > 0.8);
    }

    #[test]
    fn partial_embeddings_fallback_uses_keywords_for_unembedded_notes() {
        let mut nvs = HashMap::new();
        nvs.insert("embedded-rel".to_string(), vec![1.0, 0.0]);
        let rows = vec![
            row("embedded-rel", "语义相关记录", false, 10, &[]),
            row("unembedded-kw", "Rust 桌面工具开发", false, 15, &[]),
            row("unembedded-none", "今天吃什么", false, 20, &[]),
        ];
        let out = rank_by_focus(rows, "Rust 桌面工具", Some((&[1.0, 0.0], &nvs)));
        let ids: Vec<&str> = out.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["embedded-rel", "unembedded-kw", "unembedded-none"]);
        assert!(out[1].relevance.is_some());
        assert!(out[2].relevance.is_none());
    }
}
