// 第二期：每周回顾、下周待办、回顾与 AI 设置。
// 依赖 main.js 中的 invoke / esc / fmtTime / LABELS / main。
// 原则：没有配置 AI 服务时，所有步骤都能手动完成，只是不显示“AI 建议”按钮。

const WEEKDAYS = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
const rv = { step: "inspiration", state: null, review: null, items: [], tags: [], cats: [], busy: false };

function splitTags(s) {
  return s.split(/[,，、;；\s]+/).map((t) => t.trim()).filter(Boolean);
}

function fmtDue(s) {
  // "2026-11-29 20:00" → "11/29（周日）20:00"
  const [d, t] = s.split(" ");
  const dt = new Date(d + "T00:00:00");
  return `${dt.getMonth() + 1}/${dt.getDate()}（${WEEKDAYS[dt.getDay()]}）${t}`;
}

async function refreshReviewBadge() {
  try {
    const st = await invoke("get_review_state");
    const b = document.getElementById("review-badge");
    b.hidden = !(st.due && !st.completed);
    b.textContent = "待做";
  } catch (e) {
    console.error(e);
  }
}

// ---------- 回顾 ----------

async function renderReview() {
  main.innerHTML = `<div class="empty">加载中…</div>`;
  try {
    rv.state = await invoke("get_review_state");
    const prog = await invoke("begin_review");
    rv.review = prog.review;
    rv.handled = prog.handled;
  } catch (e) {
    main.innerHTML = `<div class="empty">读取回顾失败：${esc(e)}</div>`;
    return;
  }
  const st = rv.state;
  const status = st.completed
    ? `本期回顾已完成。下次：${fmtDue(st.next_due)}`
    : st.due
      ? `计划时间已到（${esc(st.period)}），把它做完吧。`
      : `下次计划时间：${fmtDue(st.next_due)}。也可以现在提前做。`;
  main.innerHTML = `
    <div class="rv">
      <div class="rv-head">
        <div>
          <h2>每周回顾</h2>
          <div class="muted">${status}</div>
          <div class="muted">灵感会排进下周：<b>${esc(st.target_week)}</b>（${esc(st.target_range)}）</div>
        </div>
        ${st.due && !st.completed ? `<button id="snooze">1 小时后再提醒</button>` : ""}
      </div>
      ${st.ai.configured ? "" : `<div class="rv-note">未配置 AI（可选）。所有步骤都可以手动完成；想要标签和分类建议，可在设置里填写 AI 服务（Gemini / DeepSeek 等）的密钥。</div>`}
      <div class="rv-tabs" id="rv-tabs"></div>
      <div id="rv-body"></div>
      <div id="rv-history"></div>
    </div>`;
  document.getElementById("snooze")?.addEventListener("click", async (e) => {
    try {
      const t = await invoke("snooze_review", { minutes: 60 });
      e.target.replaceWith(Object.assign(document.createElement("span"), { className: "muted", textContent: `好的，${t} 再提醒你。` }));
    } catch (err) { alertInline(String(err)); }
  });
  await renderStep();
  renderHistory();
}

function alertInline(text) {
  const body = document.getElementById("rv-body");
  const div = document.createElement("div");
  div.className = "msg err";
  div.textContent = text;
  body?.prepend(div);
}

async function renderTabs() {
  const st = await invoke("get_review_state");
  rv.state = st;
  const tabs = [
    ["inspiration", `灵感 ${st.pending.inspiration || ""}`],
    ["skill", `技能 ${st.pending.skill || ""}`],
    ["knowledge", `知识 ${st.pending.knowledge || ""}`],
    ["finish", "完成"],
  ];
  document.getElementById("rv-tabs").innerHTML = tabs
    .map(([k, label], i) => `<a data-step="${k}" class="${rv.step === k ? "active" : ""}">${i + 1}. ${label.trim()}</a>`)
    .join("");
  document.querySelectorAll("#rv-tabs a").forEach((a) => a.addEventListener("click", () => { rv.step = a.dataset.step; renderStep(); }));
}

async function renderStep() {
  await renderTabs();
  const body = document.getElementById("rv-body");
  if (rv.step === "finish") return renderFinish(body);
  let items;
  try {
    items = await invoke("review_items", { category: rv.step });
    [rv.tags, rv.cats] = await Promise.all([invoke("all_tags"), invoke("all_knowledge_categories")]);
  } catch (e) {
    body.innerHTML = `<div class="empty">读取失败：${esc(e)}</div>`;
    return;
  }
  // “先留着”的条目本次已处理，不再显示
  rv.items = items.filter((n) => !(n.status === "inbox" && n.reviewed_at && n.reviewed_at >= rv.review.created_at));
  if (!rv.items.length) {
    const next = { inspiration: "skill", skill: "knowledge", knowledge: "finish" }[rv.step];
    body.innerHTML = `<div class="empty">这一步没有要处理的${LABELS[rv.step]}了。<br/><br/><button class="primary" id="next">下一步</button></div>`;
    document.getElementById("next").onclick = () => { rv.step = next; renderStep(); };
    return;
  }
  if (rv.step === "inspiration") renderInspirations(body);
  else renderClassify(body, rv.step);
}

function srcLine(n) {
  const src = [n.source_app, n.source_title].filter(Boolean).join(" · ");
  return `<div class="meta"><span>${fmtTime(n.created_at)}</span><span class="src" title="${esc(src)}">${esc(src)}</span></div>`;
}

function renderInspirations(body) {
  body.innerHTML = `
    <p class="muted">逐条决定：排进下周（排期只是你写给自己的文字，不会提醒）、升为“下一个就办”（置顶，最多 5 项）、先留着、或者丢弃。</p>
    ${rv.items.map((n) => `
      <div class="card" data-id="${n.id}">
        ${n.status === "planned" ? `<div class="extra">上次排期未完成：${esc(n.review_week || "")} ${esc(n.plan_text || "")}</div>` : ""}
        <div class="content clamp">${esc(n.content)}</div>
        ${n.note ? `<div class="remark">${esc(n.note)}</div>` : ""}
        ${srcLine(n)}
        <div class="edit-row">
          <input data-f="plan" placeholder="排期，例如：周三晚上 / 周末上午" value="${esc(n.status === "planned" ? n.plan_text || "" : "")}" style="flex:1" />
          <button class="primary" data-act="plan">排进下周</button>
          <button data-act="promote" title="放进主窗口顶部的置顶区，不进下周待办">升为就办</button>
          <button data-act="keep">先留着</button>
          ${n.status === "planned" ? `<button data-act="done">已完成</button>` : ""}
          <button class="danger" data-act="archive">丢弃</button>
        </div>
        <div class="msg err" data-f="err"></div>
      </div>`).join("")}`;
  body.querySelectorAll(".card").forEach((card) => {
    const id = card.dataset.id;
    const plan = card.querySelector('[data-f="plan"]');
    plan.addEventListener("keydown", (e) => { if (e.key === "Enter") card.querySelector('[data-act="plan"]').click(); });
    card.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", async () => {
      const act = b.dataset.act;
      try {
        if (act === "plan") await invoke("plan_inspiration", { id, planText: plan.value });
        if (act === "keep") await invoke("keep_for_later", { id });
        if (act === "archive") await invoke("archive_note", { id });
        if (act === "done") await invoke("set_done", { id, done: true });
        if (act === "promote") await invoke("promote_to_action", { id });
        card.remove();
        if (!body.querySelector(".card")) renderStep(); else renderTabs();
      } catch (e) {
        card.querySelector('[data-f="err"]').textContent = String(e).replace(/^ACTION_FULL：/, "");
      }
    }));
  });
}

function renderClassify(body, cat) {
  const isSkill = cat === "skill";
  const options = isSkill ? rv.tags : rv.cats;
  const hint = isSkill
    ? "给每条技能写上它能用在哪些任务或主题上，多个用逗号分隔。以后描述要做的任务时，就靠这些标签找出相关技能。"
    : "给每条知识选一个分类。第三期会按分类归档到 Google Drive。";
  body.innerHTML = `
    <p class="muted">${hint}</p>
    <div class="edit-row" style="margin-bottom:10px">
      ${rv.state.ai.configured ? `<button id="ai-suggest">AI 建议${isSkill ? "标签" : "分类"}</button>` : ""}
      <span class="msg" id="ai-msg" style="flex:1"></span>
      <button class="primary" id="save-all">保存已填写的</button>
    </div>
    <datalist id="opts">${options.map((o) => `<option value="${esc(o)}"></option>`).join("")}</datalist>
    ${options.length ? `<div class="chips">已有${isSkill ? "标签" : "分类"}：${options.slice(0, 30).map((o) => `<span class="chip">${esc(o)}</span>`).join("")}</div>` : ""}
    ${rv.items.map((n) => `
      <div class="card" data-id="${n.id}">
        <div class="content clamp">${esc(n.content)}</div>
        ${n.note ? `<div class="remark">${esc(n.note)}</div>` : ""}
        ${srcLine(n)}
        <div class="edit-row">
          <input data-f="val" list="opts" placeholder="${isSkill ? "标签，如：前端开发, 写周报" : "分类，如：数据库"}" value="${esc(isSkill ? (n.tags || []).join(", ") : n.knowledge_category || "")}" style="flex:1" />
          <button data-act="save">保存</button>
        </div>
        <div class="msg err" data-f="err"></div>
      </div>`).join("")}`;

  const saveCard = async (card) => {
    const input = card.querySelector('[data-f="val"]');
    const v = input.value.trim();
    if (!v) return false;
    try {
      if (isSkill) await invoke("set_skill_tags", { id: card.dataset.id, tags: splitTags(v) });
      else await invoke("set_knowledge_category", { id: card.dataset.id, category: v });
      card.remove();
      return true;
    } catch (e) {
      card.querySelector('[data-f="err"]').textContent = String(e);
      return false;
    }
  };
  const after = () => { if (!body.querySelector(".card")) renderStep(); else renderTabs(); };

  body.querySelectorAll(".card").forEach((card) => {
    const input = card.querySelector('[data-f="val"]');
    input.addEventListener("keydown", async (e) => { if (e.key === "Enter" && await saveCard(card)) after(); });
    card.querySelector('[data-act="save"]').addEventListener("click", async () => {
      if (!input.value.trim()) { card.querySelector('[data-f="err"]').textContent = "先填写再保存。"; return; }
      if (await saveCard(card)) after();
    });
  });
  body.querySelectorAll(".chip").forEach((chip) => chip.addEventListener("click", () => {
    const input = document.activeElement?.dataset?.f === "val" ? document.activeElement : body.querySelector('.card [data-f="val"]');
    if (!input) return;
    input.value = isSkill && input.value.trim() ? `${input.value.trim()}, ${chip.textContent}` : chip.textContent;
  }));

  document.getElementById("save-all").addEventListener("click", async () => {
    let n = 0;
    for (const card of [...body.querySelectorAll(".card")]) if (await saveCard(card)) n++;
    document.getElementById("ai-msg").textContent = n ? `已保存 ${n} 条。` : "没有已填写的条目。";
    after();
  });

  document.getElementById("ai-suggest")?.addEventListener("click", async (e) => {
    const btn = e.target;
    const msg = document.getElementById("ai-msg");
    const cards = [...body.querySelectorAll(".card")];
    const ids = cards.map((c) => c.dataset.id);
    btn.disabled = true;
    msg.className = "msg";
    msg.textContent = `${rv.state.ai.name} 思考中…`;
    try {
      const out = await invoke(isSkill ? "ai_suggest_tags" : "ai_suggest_categories", { ids });
      let filled = 0;
      cards.forEach((c, i) => {
        const input = c.querySelector('[data-f="val"]');
        const v = isSkill ? (out[i] || []).join(", ") : out[i] || "";
        if (v && !input.value.trim()) { input.value = v; input.classList.add("suggested"); filled++; }
      });
      msg.textContent = `已填入 ${filled} 条建议，请检查修改后保存（空着的框才会被填）。`;
    } catch (err) {
      msg.className = "msg err";
      msg.textContent = `AI 建议失败：${err}。可以直接手动填写。`;
    } finally {
      btn.disabled = false;
    }
  });
}

async function renderFinish(body) {
  const prog = await invoke("begin_review");
  rv.handled = prog.handled;
  const groups = {};
  for (const [cat, content, outcome] of rv.handled) (groups[cat] ||= []).push([content, outcome]);
  const pendingLeft = Object.values(rv.state.pending).reduce((a, b) => a + b, 0);
  body.innerHTML = `
    ${rv.state.completed ? `<div class="rv-note">本期已经完成过。可以修改小结后再次保存。</div>` : ""}
    ${pendingLeft ? `<div class="rv-note">还有 ${pendingLeft} 条没处理，它们会留到下次回顾。</div>` : ""}
    <h3>本次处理了 ${rv.handled.length} 条</h3>
    ${Object.entries(groups).map(([cat, rows]) => `
      <div class="card">
        <b>${esc(cat)}</b>
        <ul class="handled">${rows.map(([c, o]) => `<li><span class="muted">${esc(o)}</span> · ${esc(c.slice(0, 80))}${c.length > 80 ? "…" : ""}</li>`).join("")}</ul>
      </div>`).join("")}
    <h3>本周小结</h3>
    <textarea id="summary" rows="6" style="width:100%" placeholder="写几句这周的收获和下周的打算（可选）">${esc(rv.review.summary || "")}</textarea>
    <div class="edit-row">
      ${rv.state.ai.configured ? `<button id="ai-summary">AI 生成小结</button>` : ""}
      <span class="msg" id="sum-msg" style="flex:1"></span>
      <button class="primary" id="finish">完成回顾</button>
    </div>`;
  document.getElementById("ai-summary")?.addEventListener("click", async (e) => {
    const msg = document.getElementById("sum-msg");
    const ta = document.getElementById("summary");
    if (ta.value.trim()) { msg.className = "msg"; msg.textContent = "小结框里已有内容。清空后再点，避免覆盖你写的。"; return; }
    e.target.disabled = true;
    msg.className = "msg";
    msg.textContent = `${rv.state.ai.name} 生成中…`;
    try {
      ta.value = await invoke("ai_summary");
      msg.textContent = "已生成，可以修改。";
    } catch (err) {
      msg.className = "msg err";
      msg.textContent = `生成失败：${err}`;
    } finally {
      e.target.disabled = false;
    }
  });
  document.getElementById("finish").addEventListener("click", async () => {
    const msg = document.getElementById("sum-msg");
    try {
      await invoke("complete_review", { summary: document.getElementById("summary").value });
      msg.className = "msg ok";
      msg.textContent = "回顾完成。";
      refreshReviewBadge();
      setTimeout(renderReview, 600);
    } catch (err) {
      msg.className = "msg err";
      msg.textContent = String(err);
    }
  });
}

async function renderHistory() {
  const el = document.getElementById("rv-history");
  if (!el) return;
  try {
    const list = await invoke("list_reviews");
    if (!list.length) return;
    el.innerHTML = `<h3>往期回顾</h3>` + list.map((r) => `
      <details class="card">
        <summary>${esc(r.period)} · 排期 ${r.stats.planned ?? 0}${r.stats.promoted ? ` · 就办 ${r.stats.promoted}` : ""} · 技能 ${r.stats.skills ?? 0} · 知识 ${r.stats.knowledge ?? 0}</summary>
        <div class="content" style="margin-top:6px">${esc(r.summary || "（没有写小结）")}</div>
      </details>`).join("");
  } catch (e) {
    console.error(e);
  }
}

// ---------- 下周待办 ----------

async function renderTodos() {
  let todos, st;
  try {
    [todos, st] = await Promise.all([invoke("list_todos"), invoke("get_review_state")]);
  } catch (e) {
    main.innerHTML = `<div class="empty">读取失败：${esc(e)}</div>`;
    return;
  }
  if (!todos.length) {
    main.innerHTML = `<div class="empty">还没有待办。<br/>每周回顾时，把灵感“排进下周”就会出现在这里。</div>`;
    return;
  }
  const byWeek = {};
  for (const t of todos) (byWeek[t.review_week || "未指定"] ||= []).push(t);
  main.innerHTML = `
    <p class="muted">排期只是给自己的软计划，不会提醒。没完成的会在下次回顾时再拿出来。</p>
    ${Object.entries(byWeek).map(([week, items]) => `
      <h3>${esc(week)}${week === st.target_week ? "（下周）" : ""}</h3>
      ${items.map((n) => `
        <div class="card todo ${n.status === "done" ? "done" : ""}" data-id="${n.id}">
          <label class="todo-row">
            <input type="checkbox" ${n.status === "done" ? "checked" : ""} />
            <span class="content clamp">${esc(n.content)}</span>
          </label>
          <input class="plan" data-f="plan" placeholder="排期（可选）" value="${esc(n.plan_text || "")}" />
        </div>`).join("")}`).join("")}`;
  main.querySelectorAll(".todo").forEach((card) => {
    const id = card.dataset.id;
    card.querySelector('input[type="checkbox"]').addEventListener("change", async (e) => {
      try {
        await invoke("set_done", { id, done: e.target.checked });
        card.classList.toggle("done", e.target.checked);
      } catch (err) {
        e.target.checked = !e.target.checked;
      }
    });
    const plan = card.querySelector('[data-f="plan"]');
    const original = plan.value;
    plan.addEventListener("change", async () => {
      try { await invoke("set_plan_text", { id, planText: plan.value }); }
      catch (err) { plan.value = original; }
    });
  });
}

// ---------- 设置：回顾时间、AI 服务 ----------

async function renderSettingsExtra(el) {
  let st;
  try {
    st = await invoke("get_review_state");
  } catch (e) {
    el.innerHTML = `<section><div class="msg err">读取回顾设置失败：${esc(e)}</div></section>`;
    return;
  }
  el.innerHTML = `
    <section>
      <h2>每周回顾时间</h2>
      <div class="edit-row">
        <select id="rv-day">${WEEKDAYS.map((w, i) => `<option value="${i}" ${i === st.day ? "selected" : ""}>${w}</option>`).join("")}</select>
        <input id="rv-time" type="time" value="${esc(st.time)}" />
        <button id="rv-save">保存</button>
        <span class="msg" id="rv-msg"></span>
      </div>
      <p class="muted">到点会弹出通知并打开回顾页。电脑关着的话，下次开机时补提醒。</p>
    </section>
    <section id="ai-section"></section>`;

  document.getElementById("rv-save").addEventListener("click", async () => {
    const m = document.getElementById("rv-msg");
    try {
      await invoke("set_review_schedule", { day: Number(document.getElementById("rv-day").value), time: document.getElementById("rv-time").value });
      const s2 = await invoke("get_review_state");
      m.className = "msg ok";
      m.textContent = `已保存。下次：${fmtDue(s2.next_due)}`;
    } catch (e) {
      m.className = "msg err";
      m.textContent = String(e);
    }
  });
  renderAiSection(document.getElementById("ai-section"), st.ai);
}

const AI_HELP = {
  gemini: {
    keyHint: "Google AI Studio 的 API 密钥",
    tips: [
      "密钥在 aistudio.google.com 的 “Get API key” 里创建。",
      "模型名默认 <code>gemini-flash-latest</code>，提示找不到模型时可换成 AI Studio 里列出的其他 Flash 模型。",
      "支持语义检索：找技能时按意思匹配，不只看字面。",
    ],
  },
  deepseek: {
    keyHint: "DeepSeek 开放平台的 API 密钥（sk- 开头）",
    tips: [
      "密钥在 platform.deepseek.com 的 “API keys” 里创建，需要先充值。",
      "模型名默认 <code>deepseek-chat</code>。",
      "DeepSeek 没有向量接口，找技能只能用关键词检索（按字面和标签匹配）。标签、分类、小结建议都能用。",
    ],
  },
  openai: {
    keyHint: "该服务的 API 密钥",
    tips: [
      "适用于兼容 OpenAI 接口的服务。例如阿里云百炼：接口地址 <code>https://dashscope.aliyuncs.com/compatible-mode/v1</code>，模型 <code>qwen-plus</code>，向量模型 <code>text-embedding-v4</code>。",
      "接口地址填到 <code>/v1</code> 这一级即可，不用带 <code>/chat/completions</code>。",
      "向量模型可留空；填了才能在找技能时按意思匹配，否则用关键词检索。",
    ],
  },
};

function renderAiSection(sec, ai, pick) {
  const id = pick || ai.provider;
  const p = ai.providers.find((x) => x.id === id);
  const help = AI_HELP[id];
  const isCurrent = id === ai.provider;
  let status;
  if (isCurrent && ai.configured) status = `正在使用：<b>${esc(p.name)}</b>，模型 <code>${esc(p.model)}</code>。${p.can_embed ? "找技能用语义检索。" : "找技能用关键词检索。"}`;
  else if (!isCurrent && p.configured) status = `${esc(p.name)} 已保存过密钥。点“测试并使用”切换到它。`;
  else status = ai.configured ? `当前使用的是 ${esc(ai.name)}。在这里配置好后会切换过来。` : "未配置。不配置也能完整使用，只是没有标签、分类和小结的建议。";
  sec.innerHTML = `
    <h2>AI 助手（可选）</h2>
    <div class="edit-row">
      <select id="ai-provider" style="min-width:220px">
        <option value="gemini">Gemini（Google）</option>
        <option value="deepseek">DeepSeek</option>
        <option value="openai">其他 OpenAI 兼容服务</option>
      </select>
      <span class="muted" style="flex:1">${status}</span>
    </div>
    ${id === "openai" ? `
    <div class="edit-row">
      <input id="ai-base" placeholder="接口地址，如 https://dashscope.aliyuncs.com/compatible-mode/v1" value="${esc(p.base_url)}" style="flex:1" />
    </div>` : ""}
    <div class="edit-row">
      <input id="ai-key" type="password" placeholder="${p.configured ? "已保存（留空则不修改）" : help.keyHint}" style="flex:1" autocomplete="off" />
      <input id="ai-model" placeholder="模型" value="${esc(p.model)}" style="width:170px" />
      ${id === "openai" ? `<input id="ai-embed" placeholder="向量模型（可选）" value="${esc(p.embed_model)}" style="width:170px" />` : ""}
    </div>
    <div class="edit-row">
      <button class="primary" id="ai-save">${isCurrent && ai.configured ? "测试并保存" : "测试并使用"}</button>
      ${p.configured ? `<button class="danger" id="ai-clear">删除密钥</button>` : ""}
      <span class="msg" id="ai-msg2" style="flex:1"></span>
    </div>
    <ul class="tips">
      ${help.tips.map((t) => `<li>${t}</li>`).join("")}
      <li>密钥保存在 Windows 凭据管理器，不写入数据文件，也不会进备份。</li>
      <li>开启“自动生成摘要”时，超过 100 字的正文会在后台发送给当前 AI 服务（不发来源窗口标题）；关闭后不再自动发送摘要请求。</li>
      <li>点 AI 建议、找技能，或把列表切到“与主攻方向相关”排序时，相关笔记的正文、原因和标签也会发送给 AI 服务（向量算一次存在本地）。介意的话不要配置，或不用这些功能。</li>
    </ul>
    ${isCurrent && ai.configured ? `
      <div class="ai-backfill">
        <label style="display:flex;align-items:center;gap:8px;margin-bottom:10px;cursor:pointer">
          <input type="checkbox" id="ai-auto-sum" ${ai.auto_summarize ? "checked" : ""} />
          <span>采集或修改超过 100 字的笔记时，自动在后台生成摘要</span>
          <span class="msg" id="ai-auto-msg" style="margin-top:0"></span>
        </label>
        <div id="ai-backfill"></div>
      </div>` : ""}`;
  const sel = document.getElementById("ai-provider");
  sel.value = id;
  sel.addEventListener("change", () => renderAiSection(sec, ai, sel.value));
  document.getElementById("ai-save").addEventListener("click", async (e) => {
    const m = document.getElementById("ai-msg2");
    e.target.disabled = true;
    m.className = "msg";
    m.textContent = "正在测试连接…";
    try {
      await invoke("ai_set_key", {
        provider: id,
        key: document.getElementById("ai-key").value,
        model: document.getElementById("ai-model").value,
        baseUrl: document.getElementById("ai-base")?.value ?? null,
        embedModel: document.getElementById("ai-embed")?.value ?? null,
      });
      const st = await invoke("get_review_state");
      renderAiSection(sec, st.ai);
      const m2 = document.getElementById("ai-msg2");
      m2.className = "msg ok";
      m2.textContent = "连接成功，已保存。";
    } catch (err) {
      m.className = "msg err";
      m.textContent = String(err);
      e.target.disabled = false;
    }
  });
  document.getElementById("ai-clear")?.addEventListener("click", async () => {
    try {
      await invoke("ai_clear_key", { provider: id });
      const st = await invoke("get_review_state");
      renderAiSection(sec, st.ai, id);
    } catch (err) { document.getElementById("ai-msg2").textContent = String(err); }
  });
  document.getElementById("ai-auto-sum")?.addEventListener("change", async (e) => {
    const m = document.getElementById("ai-auto-msg");
    try {
      const on = await invoke("set_auto_summarize", { enabled: e.target.checked });
      ai.auto_summarize = on;
      e.target.checked = on;
      m.className = "msg ok";
      m.textContent = on ? "已开启" : "已关闭";
    } catch (err) {
      e.target.checked = !e.target.checked;
      m.className = "msg err";
      m.textContent = String(err);
    }
  });
  if (isCurrent && ai.configured) refreshBackfillBox();
}

async function refreshBackfillBox(progressOverride) {
  const box = document.getElementById("ai-backfill");
  if (!box) return;
  let st = progressOverride;
  if (!st || st.eligible === undefined) {
    try {
      const full = await invoke("summary_backfill_status");
      st = progressOverride ? { ...full, ...progressOverride, eligible: full.eligible } : full;
    } catch (_) {
      return;
    }
  }
  if (!document.getElementById("ai-backfill")) return;
  const pct = st.total ? Math.round((st.done / st.total) * 100) : 0;
  let msg = "";
  let cls = "muted";
  if (st.running) {
    msg = `正在分批生成摘要：${st.done} / ${st.total}（已生成 ${st.enriched} 条）…`;
  } else if (st.error) {
    msg = `已停止（${st.done} / ${st.total}）：${st.error}`;
    cls = "msg err";
  } else if (st.stopped) {
    msg = `已中断：完成 ${st.done} / ${st.total}，生成了 ${st.enriched} 条摘要。`;
  } else if (st.total > 0 && st.done >= st.total) {
    msg = `补生成完成：共生成 ${st.enriched} 条摘要。`;
    cls = "msg ok";
  } else {
    msg = st.eligible
      ? `还有 ${st.eligible} 条超过 100 字的旧笔记尚未生成摘要（手动编辑或清除过的不会覆盖）。`
      : "所有超过 100 字的笔记均已有摘要。";
  }
  box.innerHTML = `
    <div class="edit-row" style="margin-top:0">
      ${st.running
        ? `<button id="bf-stop">中断补生成</button>`
        : `<button id="bf-start" ${st.eligible ? "" : "disabled"}>为旧笔记补生成摘要${st.eligible ? `（${st.eligible}）` : ""}</button>`}
      <span class="${cls}" style="flex:1;margin-top:0">${esc(msg)}</span>
    </div>
    ${st.running ? `<div class="bf-progress"><i style="width:${pct}%"></i></div>` : ""}`;
  document.getElementById("bf-start")?.addEventListener("click", async (e) => {
    e.target.disabled = true;
    try {
      const snap = await invoke("start_summary_backfill");
      refreshBackfillBox(snap);
    } catch (err) {
      refreshBackfillBox({ running: false, done: 0, total: 0, enriched: 0, stopped: false, error: String(err) });
    }
  });
  document.getElementById("bf-stop")?.addEventListener("click", async (e) => {
    e.target.disabled = true;
    e.target.textContent = "正在中断…";
    try { await invoke("stop_summary_backfill"); } catch (_) {}
  });
}

listen("summary-backfill-progress", (ev) => {
  refreshBackfillBox(ev.payload);
});

refreshReviewBadge();
