//! 可选的 AI 接入：Gemini（Google AI Studio）、DeepSeek，或任意 OpenAI 兼容接口。
//!
//! 没有密钥时，这里的函数都不会被调用，所有流程手动完成。
//! 密钥保存在 Windows 凭据管理器（每个服务一条），不写入数据库或文件。

use crate::i18n::Lang;
use serde_json::{json, Value};
use std::time::Duration;

const KEYRING_SERVICE: &str = "synapse-notebook";
pub const DEFAULT_MODEL: &str = "gemini-flash-latest";
pub const EMBED_MODEL: &str = "gemini-embedding-001";
const EMBED_DIM: u32 = 768;
const MAX_ITEM_CHARS: usize = 1500;

// ---------- 服务 ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Gemini,
    DeepSeek,
    OpenAi,
}

pub const PROVIDERS: [Provider; 3] = [Provider::Gemini, Provider::DeepSeek, Provider::OpenAi];

impl Provider {
    pub fn parse(s: &str) -> Option<Provider> {
        match s {
            "gemini" => Some(Provider::Gemini),
            "deepseek" => Some(Provider::DeepSeek),
            "openai" => Some(Provider::OpenAi),
            _ => None,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Provider::Gemini => "gemini",
            Provider::DeepSeek => "deepseek",
            Provider::OpenAi => "openai",
        }
    }
    pub fn name_for(self, lang: Lang) -> &'static str {
        match self {
            Provider::Gemini => "Gemini",
            Provider::DeepSeek => "DeepSeek",
            Provider::OpenAi => lang.pick("AI 服务", "AI Service"),
        }
    }
    pub fn default_model(self) -> &'static str {
        match self {
            Provider::Gemini => DEFAULT_MODEL,
            Provider::DeepSeek => "deepseek-chat",
            Provider::OpenAi => "",
        }
    }
    pub fn default_base_url(self) -> &'static str {
        match self {
            Provider::DeepSeek => "https://api.deepseek.com",
            _ => "",
        }
    }
    fn keyring_user(self) -> &'static str {
        // Gemini 沿用旧的条目名，升级后不用重新填密钥
        match self {
            Provider::Gemini => "gemini-api-key",
            Provider::DeepSeek => "deepseek-api-key",
            Provider::OpenAi => "openai-compatible-api-key",
        }
    }
}

/// 一次调用所需的全部配置。
#[derive(Clone, Debug)]
pub struct Config {
    pub provider: Provider,
    pub key: String,
    pub model: String,
    /// OpenAI 兼容接口的地址（DeepSeek 用固定值，Gemini 不用）
    pub base_url: String,
    /// OpenAI 兼容接口的向量模型；空表示不支持语义检索
    pub embed_model: String,
}

impl Config {
    /// 是否能做语义检索。DeepSeek 没有向量接口。
    pub fn can_embed(&self) -> bool {
        match self.provider {
            Provider::Gemini => true,
            Provider::DeepSeek => false,
            Provider::OpenAi => !self.embed_model.trim().is_empty(),
        }
    }
    /// 存进数据库的向量模型标识；换了服务或模型，旧向量会自动重算。
    pub fn embed_id(&self) -> String {
        match self.provider {
            Provider::Gemini => EMBED_MODEL.to_string(),
            _ => format!("{}|{}|{}", self.provider.id(), self.base_url.trim_end_matches('/'), self.embed_model.trim()),
        }
    }
}

// ---------- 密钥 ----------

fn entry(p: Provider, lang: Lang) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, p.keyring_user()).map_err(|e| {
        if lang.is_en() { format!("Cannot access Windows Credential Manager: {e}") } else { format!("无法访问凭据管理器：{e}") }
    })
}

pub fn load_key(p: Provider) -> Option<String> {
    entry(p, Lang::Zh).ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

pub fn save_key(p: Provider, key: &str, lang: Lang) -> Result<(), String> {
    entry(p, lang)?.set_password(key.trim()).map_err(|e| {
        if lang.is_en() { format!("Failed to save the API key: {e}") } else { format!("保存密钥失败：{e}") }
    })
}

pub fn delete_key(p: Provider, lang: Lang) -> Result<(), String> {
    match entry(p, lang)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(if lang.is_en() { format!("Failed to remove the API key: {e}") } else { format!("删除密钥失败：{e}") }),
    }
}

// ---------- 调用 ----------

pub(crate) fn agent(lang: Lang) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| {
        if lang.is_en() { format!("Failed to initialize TLS: {e}") } else { format!("初始化 TLS 失败：{e}") }
    })?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(Duration::from_secs(60))
        .build())
}

fn http_error(name: &str, model: &str, code: u16, msg: &str, lang: Lang) -> String {
    let m = msg.to_lowercase();
    if lang.is_en() {
        return match code {
            400 if m.contains("api key") => "Invalid API key. Please check Settings.".into(),
            401 => "Invalid API key. Please check Settings.".into(),
            402 => format!("Insufficient {name} account balance (402)."),
            403 => format!("API key lacks permission (403): {msg}"),
            404 => format!("Model '{model}' or endpoint URL not found. Please check Settings."),
            429 => "Rate limit or quota exceeded. Please try again later.".into(),
            _ => format!("{name} returned error {code}: {msg}"),
        };
    }
    match code {
        400 if m.contains("api key") => "API 密钥无效，请在设置里检查。".into(),
        401 => "API 密钥无效，请在设置里检查。".into(),
        402 => format!("{name} 账户余额不足（402）。"),
        403 => format!("密钥没有权限（403）：{msg}"),
        404 => format!("找不到模型 {model} 或接口地址不对，请在设置里检查。"),
        429 => "请求太频繁或额度用完，请稍后再试。".into(),
        _ => format!("{name} 返回错误 {code}：{msg}"),
    }
}

fn send(cfg: &Config, url: &str, model: &str, body: Value, lang: Lang) -> Result<Value, String> {
    let name = cfg.provider.name_for(lang);
    let req = agent(lang)?.post(url);
    let req = match cfg.provider {
        Provider::Gemini => req.set("x-goog-api-key", &cfg.key),
        _ => req.set("Authorization", &format!("Bearer {}", cfg.key)),
    };
    match req.send_json(body) {
        Ok(r) => r.into_json().map_err(|e| {
            if lang.is_en() {
                format!("Failed to parse {name} response: {e}")
            } else {
                format!("{name} 返回无法解析：{e}")
            }
        }),
        Err(ureq::Error::Status(code, r)) => {
            let detail: Value = r.into_json().unwrap_or(Value::Null);
            let msg = detail["error"]["message"].as_str().or(detail["message"].as_str()).unwrap_or("").to_string();
            Err(http_error(name, model, code, &msg, lang))
        }
        Err(e) => Err(if lang.is_en() {
            format!("Unable to connect to {name}: {e}")
        } else {
            format!("连不上 {name}：{e}")
        }),
    }
}

fn gemini_url(model: &str, method: &str) -> String {
    format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:{method}")
}

/// OpenAI 兼容接口地址：去掉末尾的 / 和用户误填的 /chat/completions。
fn openai_url(base: &str, path: &str, lang: Lang) -> Result<String, String> {
    let b = base.trim().trim_end_matches('/');
    let b = b.strip_suffix("/chat/completions").unwrap_or(b).trim_end_matches('/');
    if !(b.starts_with("https://") || b.starts_with("http://")) {
        return Err(lang.pick(
            "接口地址要以 https:// 或 http:// 开头，请在设置里检查。",
            "Endpoint URL must start with https:// or http://. Please check Settings.",
        ).into());
    }
    Ok(format!("{b}/{path}"))
}

/// 生成文本。json_shape 不为空时要求返回 JSON：Gemini 用 responseSchema，
/// OpenAI 兼容接口用 JSON 模式并把格式写进提示词（JSON 模式要求顶层是对象）。
fn call(cfg: &Config, prompt: &str, schema: Option<Value>, json_shape: &str, lang: Lang) -> Result<String, String> {
    let name = cfg.provider.name_for(lang);
    let text = match cfg.provider {
        Provider::Gemini => {
            let mut gen = json!({ "temperature": 0.3 });
            if let Some(s) = schema {
                gen["responseMimeType"] = json!("application/json");
                gen["responseSchema"] = s;
            }
            let body = json!({
                "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
                "generationConfig": gen,
            });
            let value = send(cfg, &gemini_url(&cfg.model, "generateContent"), &cfg.model, body, lang)?;
            let parts = value["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
            let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
            if text.trim().is_empty() {
                let reason = value["candidates"][0]["finishReason"].as_str().unwrap_or(lang.pick("未知", "unknown"));
                return Err(if lang.is_en() {
                    format!("{name} returned empty content ({reason}).")
                } else {
                    format!("{name} 没有返回内容（{reason}）。")
                });
            }
            text
        }
        Provider::DeepSeek | Provider::OpenAi => {
            let want_json = schema.is_some();
            let prompt = if want_json {
                if lang.is_en() {
                    format!("{prompt}\n\nOutput valid JSON only with no extra text. Format: {json_shape}")
                } else {
                    format!("{prompt}\n\n只输出 JSON，不要其他文字。格式：{json_shape}")
                }
            } else {
                prompt.to_string()
            };
            let mut body = json!({
                "model": cfg.model,
                "messages": [{ "role": "user", "content": prompt }],
                "temperature": 0.3,
                "stream": false,
            });
            if want_json {
                body["response_format"] = json!({ "type": "json_object" });
            }
            let value = send(cfg, &openai_url(&cfg.base_url, "chat/completions", lang)?, &cfg.model, body, lang)?;
            let text = value["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string();
            if text.trim().is_empty() {
                let reason = value["choices"][0]["finish_reason"].as_str().unwrap_or(lang.pick("未知", "unknown"));
                return Err(if lang.is_en() {
                    format!("{name} returned empty content ({reason}).")
                } else {
                    format!("{name} 没有返回内容（{reason}）。")
                });
            }
            text
        }
    };
    Ok(text)
}

fn truncate(s: &str) -> String {
    s.chars().take(MAX_ITEM_CHARS).collect()
}

pub struct Item<'a> {
    pub content: &'a str,
    pub note: &'a str,
}

fn items_block(items: &[Item], lang: Lang) -> String {
    let note_prefix = lang.pick("\n备注：", "\nNote: ");
    items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let note = if it.note.trim().is_empty() { String::new() } else { format!("{note_prefix}{}", truncate(it.note)) };
            format!("[{i}]\n{}{note}", truncate(it.content))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// 去掉模型偶尔加上的 ```json 代码块标记。
fn strip_fence(text: &str) -> &str {
    let t = text.trim();
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).unwrap_or(t);
    t.strip_suffix("```").unwrap_or(t).trim()
}

/// 接受数组，或 {"items": [...]} 这样包一层的对象。
fn parse_indexed(text: &str, n: usize, field: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(strip_fence(text)).map_err(|e| format!("Invalid AI JSON response: {e}"))?;
    let rows = match &v {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o.values().find_map(|x| x.as_array().cloned()).unwrap_or_default(),
        _ => vec![],
    };
    let mut out = vec![Value::Null; n];
    for row in rows {
        if let Some(i) = row["i"].as_u64().map(|i| i as usize).filter(|i| *i < n) {
            out[i] = row[field].clone();
        }
    }
    Ok(out)
}

/// 技能：每条给 1–3 个“服务于什么任务/主题”的标签，优先复用已有标签。
pub fn suggest_skill_tags(cfg: &Config, items: &[Item], existing: &[String], lang: Lang) -> Result<Vec<Vec<String>>, String> {
    let (prompt, shape) = if lang.is_en() {
        (
            format!(
                "You are helping organize saved 'Skill' notes so the user can retrieve relevant skills when starting a task.\n\
                 Give 1 to 3 concise English tags for each note describing what task or topic it applies to (e.g., \"Frontend\", \"Weekly Report\", \"Data Analysis\").\n\
                 Prefer reusing existing tags; only create a new one when none fit. Keep each tag under 24 characters.\n\
                 Existing tags: {}\n\nNotes:\n{}",
                if existing.is_empty() { "(none)".to_string() } else { existing.join(", ") },
                items_block(items, lang)
            ),
            r#"{"items":[{"i":0,"tags":["Tag 1","Tag 2"]}]}"#,
        )
    } else {
        (
            format!(
                "你在帮用户整理收集到的“技能”笔记，便于以后开始某个任务时检索出相关技能。\n\
                 为每条笔记给出 1 到 3 个简短的中文标签，说明它能用在什么任务或主题上（例如“前端开发”“写周报”“数据分析”）。\n\
                 尽量复用已有标签，只有都不合适时才新建。标签不超过 8 个字。\n\
                 已有标签：{}\n\n笔记：\n{}",
                if existing.is_empty() { "（暂无）".to_string() } else { existing.join("、") },
                items_block(items, lang)
            ),
            r#"{"items":[{"i":0,"tags":["标签1","标签2"]}]}"#,
        )
    };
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
    let text = call(cfg, &prompt, Some(schema), shape, lang)?;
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
pub fn suggest_knowledge_categories(cfg: &Config, items: &[Item], existing: &[String], lang: Lang) -> Result<Vec<String>, String> {
    let (prompt, shape) = if lang.is_en() {
        (
            format!(
                "You are helping file saved 'Knowledge' notes into category folders.\n\
                 Pick one category for each note. Prefer reusing existing categories; if none fit, create a broad, concise English category name (1 to 3 words).\n\
                 Avoid overly specific categories; group similar topics together.\n\
                 Existing categories: {}\n\nNotes:\n{}",
                if existing.is_empty() { "(none)".to_string() } else { existing.join(", ") },
                items_block(items, lang)
            ),
            r#"{"items":[{"i":0,"category":"Category"}]}"#,
        )
    } else {
        (
            format!(
                "你在帮用户把收集到的“知识”笔记归档到分类文件夹里。\n\
                 为每条笔记选一个分类。优先从已有分类里选；都不合适时新建一个概括性的中文分类名（2 到 6 个字），\n\
                 不要建得过细，同类内容应归到同一个分类。\n\
                 已有分类：{}\n\n笔记：\n{}",
                if existing.is_empty() { "（暂无）".to_string() } else { existing.join("、") },
                items_block(items, lang)
            ),
            r#"{"items":[{"i":0,"category":"分类名"}]}"#,
        )
    };
    let schema = json!({
        "type": "ARRAY",
        "items": {
            "type": "OBJECT",
            "properties": { "i": { "type": "INTEGER" }, "category": { "type": "STRING" } },
            "required": ["i", "category"]
        }
    });
    let text = call(cfg, &prompt, Some(schema), shape, lang)?;
    Ok(parse_indexed(&text, items.len(), "category")?
        .into_iter()
        .map(|v| v.as_str().unwrap_or("").trim().to_string())
        .collect())
}

/// 本周小结：纯文本。
pub fn weekly_summary(cfg: &Config, digest: &str, lang: Lang) -> Result<String, String> {
    let prompt = if lang.is_en() {
        format!(
            "Below are the notes the user captured and reviewed this week. Write a concise weekly recap in English (under 120 words):\n\
             what they focused on, what skills and knowledge they picked up, and what they plan to do next week. Keep the tone plain and direct, with no pleasantries and no Markdown headings.\n\n{digest}"
        )
    } else {
        format!(
            "下面是用户这一周用划词工具收集并回顾的内容。请用中文写一段 150 字以内的周小结：\n\
             这周主要关注了什么、学到了哪些技能和知识、下周打算做什么。语气平实，不要客套，不要使用 Markdown 标题。\n\n{digest}"
        )
    };
    call(cfg, &prompt, None, "", lang).map(|t| t.trim().to_string())
}

fn clean_summary(raw: &str) -> String {
    let s = strip_fence(raw)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let s = s
        .trim_start_matches(|c: char| matches!(c, '-' | '*' | '•' | '#'))
        .trim();
    let s = s
        .strip_prefix("摘要：")
        .or_else(|| s.strip_prefix("摘要:"))
        .or_else(|| s.strip_prefix("Summary:"))
        .or_else(|| s.strip_prefix("Summary："))
        .or_else(|| s.strip_prefix("summary:"))
        .unwrap_or(s)
        .trim();
    let s = s
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」'))
        .trim();
    s.chars().take(140).collect()
}

/// 单条长摘录的一句话摘要。只发送摘录正文，不发送来源标题/应用，也不推测记录动机。
pub fn summarize(cfg: &Config, content: &str, lang: Lang) -> Result<String, String> {
    let prompt = if lang.is_en() {
        format!(
            "Write a single concise English sentence summarizing the excerpt below (under 20 words) so it can be scanned on the first line of a card.\n\
             Do not speculate about why the user saved it. Do not add a 'Summary:' prefix or quotation marks. Output only that one sentence.\n\n{}",
            truncate(content)
        )
    } else {
        format!(
            "请用中文为下面这段摘录写一句简短摘要（不超过 35 个字），直接点明核心信息，便于卡片首行快速扫读。\n\
             不要推测用户的记录动机，不要加“摘要：”前缀或引号，只输出这一句话。\n\n{}",
            truncate(content)
        )
    };
    let text = call(cfg, &prompt, None, "", lang)?;
    Ok(clean_summary(&text))
}

/// 批量为旧长笔记补生成摘要（每批若干条，减少请求次数）。只发送摘录正文。
pub fn summarize_batch(cfg: &Config, contents: &[&str], lang: Lang) -> Result<Vec<String>, String> {
    if contents.is_empty() {
        return Ok(vec![]);
    }
    if contents.len() == 1 {
        return Ok(vec![summarize(cfg, contents[0], lang)?]);
    }
    let block = contents
        .iter()
        .enumerate()
        .map(|(i, c)| format!("[{i}]\n{}", truncate(c)))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (prompt, shape) = if lang.is_en() {
        (
            format!(
                "Write a single concise English sentence summarizing each excerpt below (under 20 words) so it can be scanned on the first line of a card.\n\
                 Do not speculate about why the user saved it. Do not add a 'Summary:' prefix or quotation marks.\n\nExcerpts:\n{block}"
            ),
            r#"{"items":[{"i":0,"summary":"One-sentence summary"}]}"#,
        )
    } else {
        (
            format!(
                "请用中文为下面每条摘录各写一句简短摘要（不超过 35 个字），直接点明核心信息，便于卡片首行快速扫读。\n\
                 不要推测用户的记录动机，不要加“摘要：”前缀或引号。\n\n摘录：\n{block}"
            ),
            r#"{"items":[{"i":0,"summary":"一句话摘要"}]}"#,
        )
    };
    let schema = json!({
        "type": "ARRAY",
        "items": {
            "type": "OBJECT",
            "properties": {
                "i": { "type": "INTEGER" },
                "summary": { "type": "STRING" }
            },
            "required": ["i", "summary"]
        }
    });
    let text = call(cfg, &prompt, Some(schema), shape, lang)?;
    Ok(parse_indexed(&text, contents.len(), "summary")?
        .into_iter()
        .map(|v| clean_summary(v.as_str().unwrap_or("")))
        .collect())
}

/// 计算向量。query = true 用于检索语句，false 用于被检索的技能。
pub fn embed(cfg: &Config, texts: &[String], query: bool, lang: Lang) -> Result<Vec<Vec<f32>>, String> {
    let name = cfg.provider.name_for(lang);
    let mut out = Vec::with_capacity(texts.len());
    match cfg.provider {
        Provider::DeepSeek => {
            return Err(lang.pick(
                "DeepSeek 不提供向量接口，只能用关键词检索。",
                "DeepSeek does not provide an embeddings API; falling back to keyword search.",
            ).into());
        }
        Provider::Gemini => {
            let task = if query { "RETRIEVAL_QUERY" } else { "RETRIEVAL_DOCUMENT" };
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
                let v = send(cfg, &gemini_url(EMBED_MODEL, "batchEmbedContents"), EMBED_MODEL, json!({ "requests": requests }), lang)?;
                let embs = v["embeddings"].as_array().cloned().unwrap_or_default();
                if embs.len() != chunk.len() {
                    return Err(if lang.is_en() {
                        format!("{name} returned an unexpected number of embeddings")
                    } else {
                        format!("{name} 返回的向量数量不对")
                    });
                }
                for e in embs {
                    out.push(floats(&e["values"]));
                }
            }
        }
        Provider::OpenAi => {
            let model = cfg.embed_model.trim();
            let url = openai_url(&cfg.base_url, "embeddings", lang)?;
            // 不少国内服务每批最多 10 条
            for chunk in texts.chunks(10) {
                let input: Vec<String> = chunk.iter().map(|t| truncate(t)).collect();
                let v = send(cfg, &url, model, json!({ "model": model, "input": input }), lang)?;
                let mut data = v["data"].as_array().cloned().unwrap_or_default();
                if data.len() != chunk.len() {
                    return Err(if lang.is_en() {
                        format!("{name} returned an unexpected number of embeddings")
                    } else {
                        format!("{name} 返回的向量数量不对")
                    });
                }
                data.sort_by_key(|d| d["index"].as_u64().unwrap_or(0));
                for d in data {
                    out.push(floats(&d["embedding"]));
                }
            }
        }
    }
    Ok(out)
}

fn floats(v: &Value) -> Vec<f32> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default()
}

/// 用极短的请求验证密钥、模型名和地址是否可用；配置了向量模型的话一并验证。
pub fn test(cfg: &Config, lang: Lang) -> Result<(), String> {
    if cfg.model.trim().is_empty() {
        return Err(lang.pick("请填写模型名。", "Please enter a model name.").into());
    }
    call(cfg, lang.pick("回复“好”。", "Reply OK."), None, "", lang)?;
    if cfg.provider == Provider::OpenAi && cfg.can_embed() {
        embed(cfg, &[lang.pick("测试", "test").to_string()], true, lang).map_err(|e| {
            if lang.is_en() {
                format!("Chat model works, but embedding model failed: {e}")
            } else {
                format!("对话模型可用，但向量模型不可用：{e}")
            }
        })?;
    }
    Ok(())
}

pub fn digest(items: &[(String, String, String)]) -> String {
    // (分类, 内容, 去向)
    items
        .iter()
        .map(|(cat, content, outcome)| {
            let c: String = content.chars().take(200).collect();
            format!("- [{cat}] {c} ({outcome})")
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
    fn parse_indexed_accepts_wrapped_object_and_fences() {
        let out = parse_indexed("```json\n{\"items\":[{\"i\":0,\"tags\":[\"a\"]}]}\n```", 1, "tags").unwrap();
        assert_eq!(out[0], json!(["a"]));
    }

    #[test]
    fn clean_summary_strips_prefixes_quotes_and_multiline() {
        assert_eq!(clean_summary("  摘要：“SQLite WAL 模式允许并发读写”\n多余第二行  "), "SQLite WAL 模式允许并发读写");
        assert_eq!(clean_summary("Summary: \"SQLite WAL allows concurrent reads\"\nextra"), "SQLite WAL allows concurrent reads");
        assert_eq!(clean_summary("- 「Rust 所有权规则」"), "Rust 所有权规则");
        assert_eq!(clean_summary(&"字".repeat(200)).chars().count(), 140);
    }

    #[test]
    fn openai_url_normalizes() {
        assert_eq!(openai_url("https://api.deepseek.com/", "chat/completions", Lang::Zh).unwrap(), "https://api.deepseek.com/chat/completions");
        assert_eq!(
            openai_url("https://x.com/v1/chat/completions", "embeddings", Lang::En).unwrap(),
            "https://x.com/v1/embeddings"
        );
        assert!(openai_url("api.x.com", "embeddings", Lang::En).is_err());
    }

    #[test]
    fn embed_capability() {
        let mut c = Config { provider: Provider::DeepSeek, key: "k".into(), model: "m".into(), base_url: "".into(), embed_model: "e".into() };
        assert!(!c.can_embed());
        c.provider = Provider::OpenAi;
        assert!(c.can_embed());
        c.embed_model = " ".into();
        assert!(!c.can_embed());
        c.provider = Provider::Gemini;
        assert!(c.can_embed());
        assert_eq!(c.embed_id(), EMBED_MODEL);
    }

    #[test]
    fn items_are_truncated() {
        let long = "字".repeat(5000);
        let block = items_block(&[Item { content: &long, note: "" }], Lang::Zh);
        assert!(block.chars().count() < 1600);
    }
}
