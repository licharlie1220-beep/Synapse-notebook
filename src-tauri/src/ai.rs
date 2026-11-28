//! 可选的 Gemini 接入（Google AI Studio 密钥）。
//!
//! 没有密钥时，这里的函数都不会被调用，所有流程手动完成。
//! 密钥保存在 Windows 凭据管理器，不写入数据库或文件。

use serde_json::{json, Value};
use std::time::Duration;

const KEYRING_SERVICE: &str = "synapse-notebook";
const KEYRING_USER: &str = "gemini-api-key";
pub const DEFAULT_MODEL: &str = "gemini-flash-latest";
pub const EMBED_MODEL: &str = "gemini-embedding-001";
const EMBED_DIM: u32 = 768;
const MAX_ITEM_CHARS: usize = 1500;

// ---------- 密钥 ----------

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| format!("无法访问凭据管理器：{e}"))
}

pub fn load_key() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

pub fn save_key(key: &str) -> Result<(), String> {
    entry()?.set_password(key.trim()).map_err(|e| format!("保存密钥失败：{e}"))
}

pub fn delete_key() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("删除密钥失败：{e}")),
    }
}

// ---------- 调用 ----------

pub(crate) fn agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(Duration::from_secs(60))
        .build())
}

fn post(key: &str, model: &str, method: &str, body: Value) -> Result<Value, String> {
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:{method}");
    match agent()?.post(&url).set("x-goog-api-key", key).send_json(body) {
        Ok(r) => r.into_json().map_err(|e| format!("Gemini 返回无法解析：{e}")),
        Err(ureq::Error::Status(code, r)) => {
            let detail: Value = r.into_json().unwrap_or(Value::Null);
            let msg = detail["error"]["message"].as_str().unwrap_or("").to_string();
            Err(match code {
                400 if msg.contains("API key") => "API 密钥无效，请在设置里检查。".into(),
                401 | 403 => format!("密钥没有权限（{code}）：{msg}"),
                404 => format!("找不到模型 {model}，请在设置里换一个模型名。"),
                429 => "请求太频繁或额度用完，请稍后再试。".into(),
                _ => format!("Gemini 返回错误 {code}：{msg}"),
            })
        }
        Err(e) => Err(format!("连不上 Gemini：{e}")),
    }
}

fn call(key: &str, model: &str, prompt: &str, schema: Option<Value>) -> Result<String, String> {
    let mut gen = json!({ "temperature": 0.3 });
    if let Some(s) = schema {
        gen["responseMimeType"] = json!("application/json");
        gen["responseSchema"] = s;
    }
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
        "generationConfig": gen,
    });
    let value = post(key, model, "generateContent", body)?;
    let parts = value["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
    let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    if text.trim().is_empty() {
        let reason = value["candidates"][0]["finishReason"].as_str().unwrap_or("未知");
        return Err(format!("Gemini 没有返回内容（{reason}）。"));
    }
    Ok(text)
}

fn truncate(s: &str) -> String {
    s.chars().take(MAX_ITEM_CHARS).collect()
}

pub struct Item<'a> {
    pub content: &'a str,
    pub note: &'a str,
}

fn items_block(items: &[Item]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let note = if it.note.trim().is_empty() { String::new() } else { format!("\n备注：{}", truncate(it.note)) };
            format!("[{i}]\n{}{note}", truncate(it.content))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn parse_indexed(text: &str, n: usize, field: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("Gemini 返回格式不对：{e}"))?;
    let mut out = vec![Value::Null; n];
    for row in v.as_array().cloned().unwrap_or_default() {
        if let Some(i) = row["i"].as_u64().map(|i| i as usize).filter(|i| *i < n) {
            out[i] = row[field].clone();
        }
    }
    Ok(out)
}

/// 技能：每条给 1–3 个“服务于什么任务/主题”的标签，优先复用已有标签。
pub fn suggest_skill_tags(key: &str, model: &str, items: &[Item], existing: &[String]) -> Result<Vec<Vec<String>>, String> {
    let prompt = format!(
        "你在帮用户整理收集到的“技能”笔记，便于以后开始某个任务时检索出相关技能。\n\
         为每条笔记给出 1 到 3 个简短的中文标签，说明它能用在什么任务或主题上（例如“前端开发”“写周报”“数据分析”）。\n\
         尽量复用已有标签，只有都不合适时才新建。标签不超过 8 个字。\n\
         已有标签：{}\n\n笔记：\n{}",
        if existing.is_empty() { "（暂无）".to_string() } else { existing.join("、") },
        items_block(items)
    );
    let schema = json!({
        "type": "ARRAY",
        "items": {
            "type": "OBJECT",
            "properties": {
                "i": { "type": "INTEGER" },
                "tags": { "type": "ARRAY", "items": { "type": "STRING" } }
            },
            "required": ["i", "tags"]
        }
    });
    let text = call(key, model, &prompt, Some(schema))?;
    Ok(parse_indexed(&text, items.len(), "tags")?
        .into_iter()
        .map(|v| {
            v.as_array()
                .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).take(3).collect())
                .unwrap_or_default()
        })
        .collect())
}

/// 知识：每条一个分类，优先复用已有分类。
pub fn suggest_knowledge_categories(key: &str, model: &str, items: &[Item], existing: &[String]) -> Result<Vec<String>, String> {
    let prompt = format!(
        "你在帮用户把收集到的“知识”笔记归档到分类文件夹里。\n\
         为每条笔记选一个分类。优先从已有分类里选；都不合适时新建一个概括性的中文分类名（2 到 6 个字），\n\
         不要建得过细，同类内容应归到同一个分类。\n\
         已有分类：{}\n\n笔记：\n{}",
        if existing.is_empty() { "（暂无）".to_string() } else { existing.join("、") },
        items_block(items)
    );
    let schema = json!({
        "type": "ARRAY",
        "items": {
            "type": "OBJECT",
            "properties": { "i": { "type": "INTEGER" }, "category": { "type": "STRING" } },
            "required": ["i", "category"]
        }
    });
    let text = call(key, model, &prompt, Some(schema))?;
    Ok(parse_indexed(&text, items.len(), "category")?
        .into_iter()
        .map(|v| v.as_str().unwrap_or("").trim().to_string())
        .collect())
}

/// 本周小结：纯文本。
pub fn weekly_summary(key: &str, model: &str, digest: &str) -> Result<String, String> {
    let prompt = format!(
        "下面是用户这一周用划词工具收集并回顾的内容。请用中文写一段 150 字以内的周小结：\n\
         这周主要关注了什么、学到了哪些技能和知识、下周打算做什么。语气平实，不要客套，不要使用 Markdown 标题。\n\n{digest}"
    );
    call(key, model, &prompt, None).map(|t| t.trim().to_string())
}

/// 计算向量。query = true 用于检索语句，false 用于被检索的技能。每批最多 100 条。
pub fn embed(key: &str, texts: &[String], query: bool) -> Result<Vec<Vec<f32>>, String> {
    let task = if query { "RETRIEVAL_QUERY" } else { "RETRIEVAL_DOCUMENT" };
    let mut out = Vec::with_capacity(texts.len());
    for chunk in texts.chunks(100) {
        let requests: Vec<Value> = chunk
            .iter()
            .map(|t| json!({
                "model": format!("models/{EMBED_MODEL}"),
                "content": { "parts": [{ "text": truncate(t) }] },
                "taskType": task,
                "outputDimensionality": EMBED_DIM,
            }))
            .collect();
        let v = post(key, EMBED_MODEL, "batchEmbedContents", json!({ "requests": requests }))?;
        let embs = v["embeddings"].as_array().cloned().unwrap_or_default();
        if embs.len() != chunk.len() {
            return Err("Gemini 返回的向量数量不对".into());
        }
        for e in embs {
            out.push(
                e["values"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default(),
            );
        }
    }
    Ok(out)
}

/// 用一个极短的请求验证密钥和模型名是否可用。
pub fn test(key: &str, model: &str) -> Result<(), String> {
    call(key, model, "回复“好”。", None).map(|_| ())
}

pub fn digest(items: &[(String, String, String)]) -> String {
    // (分类, 内容, 去向)
    items
        .iter()
        .map(|(cat, content, outcome)| {
            let c: String = content.chars().take(200).collect();
            format!("- [{cat}] {c}（{outcome}）")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_indexed_tolerates_missing_and_out_of_range() {
        let out = parse_indexed(r#"[{"i":1,"category":"数据库"},{"i":9,"category":"x"}]"#, 2, "category").unwrap();
        assert!(out[0].is_null());
        assert_eq!(out[1], json!("数据库"));
        assert!(parse_indexed("not json", 1, "x").is_err());
    }

    #[test]
    fn items_are_truncated() {
        let long = "字".repeat(5000);
        let block = items_block(&[Item { content: &long, note: "" }]);
        assert!(block.chars().count() < 1600);
    }
}
