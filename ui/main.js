const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const LABELS = { inspiration: "灵感", skill: "技能", knowledge: "知识", action: "下一个就办" };
const STAR_KEY = "synapse-star-first";
const SORT_KEY = "synapse-sort";
const main = document.getElementById("main");
const state = {
  view: "all",
  query: "",
  editing: null,
  confirmDelete: null,
  expanded: new Set(),
  editingWhy: null,
  editingSummary: null,
  sort: loadSort(),
  focus: "",
  notes: new Map(),
};
let loadSeq = 0;

function loadSort() {
  try {
    const s = localStorage.getItem(SORT_KEY);
    if (s === "time" || s === "star" || s === "focus") return s;
    if (localStorage.getItem(STAR_KEY) === "1") return "star";
  } catch (_) {}
  return "time";
}

function hasFocus() {
  return Boolean(state.focus && state.focus.trim());
}

function effectiveSort() {
  return state.sort === "focus" && !hasFocus() ? "time" : state.sort;
}

/** 去掉后端用来识别“已满”的前缀，只留给人看的话。 */
function errText(e) {
  return String(e).replace(/^ACTION_FULL：/, "");
}

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function fmtTime(ms) {
  const d = new Date(ms);
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

// ---------- 导航 ----------

function setView(view) {
  state.view = view;
  state.editing = null;
  state.editingWhy = null;
  state.editingSummary = null;
  state.confirmDelete = null;
  document.querySelectorAll("nav a").forEach((a) => a.classList.toggle("active", a.dataset.view === view));
  if (view === "settings") renderSettings();
  else if (view === "review") renderReview();
  else if (view === "todos") renderTodos();
  else if (view === "skills") renderSkills();
  else renderNotesShell();
}

const NOTE_VIEWS = ["all", "inspiration", "skill", "knowledge", "action"];

document.querySelectorAll("nav a").forEach((a) => a.addEventListener("click", () => setView(a.dataset.view)));

async function refreshCounts() {
  try {
    const [rows, q] = await Promise.all([invoke("note_counts"), invoke("list_actions", { doneLimit: 0 })]);
    const map = Object.fromEntries(rows);
    let total = 0;
    for (const c of ["inspiration", "skill", "knowledge"]) {
      total += map[c] || 0;
      document.querySelector(`[data-count="${c}"]`).textContent = map[c] || "";
    }
    document.querySelector('[data-count="all"]').textContent = total || "";
    // “下一个就办”只显示未完成数 / 上限
    document.querySelector('[data-count="action"]').textContent = q.open ? `${q.open}/${q.limit}` : "";
    if (typeof refreshReviewBadge === "function") refreshReviewBadge();
  } catch (e) {
    console.error(e);
  }
}

// ---------- 笔记列表 ----------

function updateSortControl() {
  const sel = document.getElementById("sort-mode");
  if (!sel) return;
  const opt = sel.querySelector('option[value="focus"]');
  if (opt) {
    opt.disabled = !hasFocus();
    opt.textContent = hasFocus() ? "与主攻方向相关" : "与主攻方向相关（未填）";
  }
  sel.value = effectiveSort();
}

async function renderNotesShell() {
  try {
    state.focus = (await invoke("get_focus")) || "";
  } catch (_) {}
  if (!NOTE_VIEWS.includes(state.view)) return;
  const curSort = effectiveSort();
  main.innerHTML = `
    <div class="toolbar">
      <input id="search" type="search" placeholder="搜索内容、摘要、原因或来源…" value="${esc(state.query)}" />
      <select id="sort-mode" class="sort-select" title="列表排序方式">
        <option value="time" ${curSort === "time" ? "selected" : ""}>按时间</option>
        <option value="star" ${curSort === "star" ? "selected" : ""}>★ 星标优先</option>
        <option value="focus" ${!hasFocus() ? "disabled" : ""} ${curSort === "focus" ? "selected" : ""}>${hasFocus() ? "与主攻方向相关" : "与主攻方向相关（未填）"}</option>
      </select>
    </div>
    <div id="rel-status" class="rv-note" hidden></div>
    <div id="pinq"></div>
    <div id="list"></div>`;
  document.getElementById("sort-mode").addEventListener("change", (e) => {
    state.sort = e.target.value;
    try { localStorage.setItem(SORT_KEY, state.sort); } catch (_) {}
    if (state.sort !== "focus") {
      const rel = document.getElementById("rel-status");
      if (rel) rel.hidden = true;
    }
    loadNotes();
  });
  const input = document.getElementById("search");
  let t;
  input.addEventListener("input", () => {
    clearTimeout(t);
    t = setTimeout(() => { state.query = input.value; loadNotes(); }, 200);
  });
  loadNotes();
}

// ---------- 置顶区：下一个就办 ----------

async function loadPinned() {
  const box = document.getElementById("pinq");
  if (!box) return;
  // “下一个就办”页面自己显示完整列表；搜索时不显示置顶区，免得挡住结果
  if (state.view === "action" || state.query) { box.innerHTML = ""; return; }
  let q;
  try {
    q = await invoke("list_actions", { doneLimit: 0 });
  } catch (e) {
    box.innerHTML = "";
    return;
  }
  const open = q.items.filter((n) => n.status !== "done");
  if (!open.length) { box.innerHTML = ""; return; }
  box.innerHTML = `
    <div class="pinq">
      <div class="pinq-head"><span>🎯 下一个就办</span><span class="muted">${open.length}/${q.limit} · 勾选即完成</span></div>
      ${open.map(pinRow).join("")}
      <div class="msg err" data-f="pin-err"></div>
    </div>`;
  bindPinRows(box);
}

function pinRow(n) {
  return `
    <div class="pin-row ${n.status === "done" ? "done" : ""}" data-id="${n.id}">
      <input type="checkbox" ${n.status === "done" ? "checked" : ""} title="${n.status === "done" ? "取消完成" : "完成"}" />
      <div class="body">
        <div class="txt" title="${esc(n.content)}">${esc(n.content)}</div>
        ${n.note ? `<div class="why">为什么：${esc(n.note)}</div>` : ""}
        ${n.status === "done" && n.done_at ? `<div class="why">完成于 ${fmtTime(n.done_at)}</div>` : ""}
      </div>
      ${n.status === "done" ? "" : `<button class="ghost sm" data-act="demote" title="移回灵感，下次周回顾再处理">降为灵感</button>`}
    </div>`;
}

function bindPinRows(box) {
  const showErr = (e) => {
    const el = box.querySelector('[data-f="pin-err"]');
    if (el) el.textContent = errText(e);
  };
  box.querySelectorAll(".pin-row").forEach((row) => {
    const id = row.dataset.id;
    row.querySelector('input[type="checkbox"]').addEventListener("change", async (e) => {
      try {
        await invoke("set_action_done", { id, done: e.target.checked });
      } catch (err) {
        e.target.checked = !e.target.checked;
        showErr(err);
      }
    });
    row.querySelector('[data-act="demote"]')?.addEventListener("click", async () => {
      try { await invoke("demote_to_inspiration", { id }); } catch (err) { showErr(err); }
    });
  });
}

async function loadNotes() {
  const seq = ++loadSeq;
  loadPinned();
  updateSortControl();
  const list = document.getElementById("list");
  if (!list) return;
  const sort = effectiveSort();
  if (sort === "focus" && !list.children.length) {
    list.innerHTML = `<div class="empty">正在按主攻方向计算相关度…</div>`;
  }
  let notes;
  try {
    if (state.view === "action") return loadActionView(list, seq);
    notes = await invoke("list_notes", {
      category: state.view === "all" ? null : state.view,
      query: state.query || null,
      starredFirst: sort === "star",
      sort,
    });
  } catch (e) {
    if (seq !== loadSeq) return;
    list.innerHTML = `<div class="empty">读取失败：${esc(e)}</div>`;
    return;
  }
  if (seq !== loadSeq) return;
  state.notes = new Map(notes.map((n) => [n.id, n]));
  if (!notes.length) {
    list.innerHTML = state.query
      ? `<div class="empty">没有匹配的记录</div>`
      : `<div class="empty">还没有记录。<br/>在任意窗口选中文字，按快捷键即可保存。</div>`;
    return;
  }
  list.innerHTML = notes.map(renderCard).join("");
  bindCards();
}

/** “下一个就办”页：未完成 + 全部已完成历史。搜索时按普通卡片列出匹配项。 */
async function loadActionView(list, seq) {
  const sort = effectiveSort();
  if (state.query) {
    const notes = await invoke("list_notes", {
      category: "action",
      query: state.query,
      starredFirst: sort === "star",
      sort,
    });
    if (seq !== undefined && seq !== loadSeq) return;
    state.notes = new Map(notes.map((n) => [n.id, n]));
    list.innerHTML = notes.length ? notes.map(renderCard).join("") : `<div class="empty">没有匹配的记录</div>`;
    bindCards();
    return;
  }
  const q = await invoke("list_actions", { doneLimit: 500 });
  if (seq !== undefined && seq !== loadSeq) return;
  const open = q.items.filter((n) => n.status !== "done");
  const done = q.items.filter((n) => n.status === "done");
  state.notes = new Map(open.map((n) => [n.id, n]));
  list.innerHTML = `
    <p class="muted">放必须尽快开动的事，最多 ${q.limit} 项，满了要先完成或降为灵感。不进每周回顾，也不会提醒。采集时按 4 加入；每周回顾里也可以把灵感升级进来。</p>
    <div class="pinq" id="act-open">
      <div class="pinq-head"><span>🎯 未完成</span><span class="muted">${open.length}/${q.limit}</span></div>
      ${open.length ? open.map(pinRow).join("") : `<div class="muted empty-row">没有未完成的事项。</div>`}
      <div class="msg err" data-f="pin-err"></div>
    </div>
    ${open.length ? `<h3>详情与编辑</h3>${open.map(renderCard).join("")}` : ""}
    ${done.length ? `
      <details class="pinq" id="act-done">
        <summary class="pinq-head"><span>已完成 ${done.length}</span><span class="muted">取消勾选可放回（受上限约束）</span></summary>
        ${done.map(pinRow).join("")}
        <div class="msg err" data-f="pin-err"></div>
      </details>` : ""}`;
  list.querySelectorAll(".pinq").forEach(bindPinRows);
  bindCards();
}

function renderCard(n) {
  const src = [n.source_app, n.source_title].filter(Boolean).join(" · ");
  if (state.editing === n.id) {
    return `
      <div class="card" data-id="${n.id}">
        <textarea data-f="content">${esc(n.content)}</textarea>
        <textarea data-f="note" class="note-edit" placeholder="为什么记它 / 备注（可选）">${esc(n.note)}</textarea>
        <div class="edit-row">
          <select data-f="category">
            ${Object.entries(LABELS).map(([k, v]) => `<option value="${k}" ${k === n.category ? "selected" : ""}>${v}</option>`).join("")}
          </select>
          <span class="grow msg err" data-f="err"></span>
          <button data-act="cancel">取消</button>
          <button class="primary" data-act="save">保存</button>
        </div>
      </div>`;
  }
  const expanded = state.expanded.has(n.id);
  const hasSum = Boolean(n.ai_summary);
  const summaryHtml = state.editingSummary === n.id
    ? `<div class="sum-edit-row">
         <input data-f="summary" maxlength="160" placeholder="写一句摘要（Enter 保存，Esc 取消）" value="${esc(n.ai_summary || "")}" />
         <button class="primary" data-act="sum-save">保存</button>
         ${hasSum ? `<button class="danger" data-act="sum-clear" title="清除摘要">清除</button>` : ""}
         <button data-act="sum-cancel">取消</button>
       </div>`
    : hasSum
      ? `<div class="sum-row">
           <div class="ai-summary" data-act="sum-edit" title="点击修改摘要">${esc(n.ai_summary)}</div>
           <button class="sum-act ghost sm" data-act="sum-edit" title="修改摘要">编辑</button>
           <button class="sum-act ghost sm danger" data-act="sum-clear" title="清除摘要">清除</button>
         </div>`
      : "";
  const clampCls = expanded ? "" : hasSum ? "clamp clamp-2" : "clamp";
  const relHtml = typeof n.relevance === "number" && n.relevance > 0.05
    ? `<span class="rel-meter" title="与当前主攻方向相关"><i style="width:${Math.round(n.relevance * 100)}%;opacity:${(0.35 + n.relevance * 0.65).toFixed(2)}"></i></span>`
    : "";
  return `
    <div class="card" data-id="${n.id}">
      ${summaryHtml}
      <div class="content ${clampCls}" data-act="toggle" title="${expanded ? "点击收起" : "点击展开全文"}">${esc(n.content)}</div>
      ${state.editingWhy === n.id
        ? `<input class="why-edit" data-f="why" maxlength="500" placeholder="为什么记它？Enter 保存，Esc 取消" value="${esc(n.note)}" />`
        : n.note
          ? `<div class="remark" data-act="why" title="点击修改">${esc(n.note)}</div>`
          : `<span class="add-why" data-act="why">+ 写一句为什么记它</span>`}
      ${cardExtra(n)}
      <div class="meta">
        <button class="star ${n.starred ? "on" : ""}" data-act="star" title="${n.starred ? "取消星标" : "标为重要"}">${n.starred ? "★" : "☆"}</button>
        <span class="badge ${n.category}">${LABELS[n.category] || n.category}</span>
        ${relHtml}
        <span>${fmtTime(n.created_at)}</span>
        <span class="src" title="${esc(src)}">${esc(src)}</span>
        ${state.confirmDelete === n.id
          ? `<span>确定删除？</span><button class="danger" data-act="del-yes">删除</button><button data-act="del-no">取消</button>`
          : `${n.category === "inspiration" ? `<button data-act="promote" title="放进置顶的“下一个就办”">升为就办</button>` : ""}${!hasSum && n.content.length > 100 ? `<button data-act="sum-edit" title="手动写一句摘要">摘要</button>` : ""}<button data-act="edit">编辑</button><button class="danger" data-act="del">删除</button>`}
      </div>
    </div>`;
}

function cardExtra(n) {
  const bits = [];
  if (n.category === "inspiration" && n.status === "planned") bits.push(`待办 ${esc(n.review_week || "")}${n.plan_text ? "：" + esc(n.plan_text) : ""}`);
  if (n.category === "inspiration" && n.status === "done") bits.push("已完成");
  if (n.category === "inspiration" && n.status === "archived") bits.push("已丢弃");
  if (n.category === "skill" && n.tags?.length) bits.push(n.tags.map((t) => `#${esc(t)}`).join(" "));
  if (n.category === "knowledge" && n.knowledge_category) bits.push(`分类：${esc(n.knowledge_category)}`);
  if (n.category === "action") bits.push(n.status === "done" ? `已完成${n.done_at ? " " + fmtTime(n.done_at) : ""}` : "未完成");
  return bits.length ? `<div class="extra">${bits.join(" · ")}</div>` : "";
}

function cardError(card, e) {
  let el = card.querySelector('[data-f="card-err"]');
  if (!el) {
    el = Object.assign(document.createElement("div"), { className: "msg err" });
    el.dataset.f = "card-err";
    card.appendChild(el);
  }
  el.textContent = errText(e);
}

/** 只替换列表里的这一张卡片，保持其余卡片与滚动位置不变。 */
function replaceCard(note) {
  const prev = state.notes.get(note.id);
  if (note.relevance == null && prev?.relevance != null) {
    note.relevance = prev.relevance;
  }
  state.notes.set(note.id, note);
  const cur = document.querySelector(`#list .card[data-id="${CSS.escape(note.id)}"]`);
  if (!cur) return;
  const tpl = document.createElement("template");
  tpl.innerHTML = renderCard(note).trim();
  const next = tpl.content.firstElementChild;
  cur.replaceWith(next);
  bindCard(next);
}

function bindCard(card) {
  const id = card.dataset.id;
  const sumInput = card.querySelector('[data-f="summary"]');
  if (sumInput) {
    sumInput.focus();
    sumInput.setSelectionRange(sumInput.value.length, sumInput.value.length);
    sumInput.addEventListener("keydown", (e) => {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Enter") { e.preventDefault(); card.querySelector('[data-act="sum-save"]')?.click(); }
      if (e.key === "Escape") { e.preventDefault(); card.querySelector('[data-act="sum-cancel"]')?.click(); }
    });
  }
  const why = card.querySelector('[data-f="why"]');
  if (why) {
    why.focus();
    why.setSelectionRange(why.value.length, why.value.length);
    let done = false;
    const finish = async (save) => {
      if (done) return;
      done = true;
      let updated = state.notes.get(id);
      if (save) {
        try { updated = await invoke("set_note_text", { id, note: why.value }); }
        catch (e) { done = false; return cardError(card, e); }
      }
      if (state.editingWhy === id) state.editingWhy = null;
      if (updated) replaceCard(updated); else loadNotes();
    };
    why.addEventListener("keydown", (e) => {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Enter") { e.preventDefault(); finish(true); }
      if (e.key === "Escape") { e.preventDefault(); finish(false); }
    });
    why.addEventListener("blur", () => finish(true));
  }
  card.querySelectorAll("[data-act]").forEach((el) =>
    el.addEventListener("click", async () => {
      const act = el.dataset.act;
      const n = state.notes.get(id);
      if (act === "why") {
        const prevWhy = state.editingWhy;
        state.editingWhy = id;
        state.editing = null;
        state.editingSummary = null;
        if (prevWhy && prevWhy !== id && state.notes.has(prevWhy)) replaceCard(state.notes.get(prevWhy));
        if (n) return replaceCard(n);
        return loadNotes();
      }
      if (act === "sum-edit") {
        const prevSum = state.editingSummary;
        state.editingSummary = id;
        state.editing = null;
        state.editingWhy = null;
        if (prevSum && prevSum !== id && state.notes.has(prevSum)) replaceCard(state.notes.get(prevSum));
        if (n) return replaceCard(n);
        return loadNotes();
      }
      if (act === "sum-cancel") {
        state.editingSummary = null;
        if (n) return replaceCard(n);
        return loadNotes();
      }
      if (act === "sum-save") {
        const v = card.querySelector('[data-f="summary"]')?.value ?? "";
        try {
          const updated = await invoke("set_note_summary", { id, summary: v });
          state.editingSummary = null;
          replaceCard(updated);
        } catch (e) { cardError(card, e); }
        return;
      }
      if (act === "sum-clear") {
        try {
          const updated = await invoke("set_note_summary", { id, summary: "" });
          state.editingSummary = null;
          replaceCard(updated);
        } catch (e) { cardError(card, e); }
        return;
      }
      if (act === "star") {
        // 就地切换，不重排列表，避免滚动位置跳动
        const on = !el.classList.contains("on");
        try {
          const updated = await invoke("set_starred", { id, starred: on });
          if (n) n.starred = updated.starred;
          el.classList.toggle("on", on);
          el.textContent = on ? "★" : "☆";
          el.title = on ? "取消星标" : "标为重要";
        } catch (e) { cardError(card, e); }
        return;
      }
      if (act === "promote") {
        try { await invoke("promote_to_action", { id }); } catch (e) { cardError(card, e); }
        return;
      }
      if (act === "toggle") {
        state.expanded.has(id) ? state.expanded.delete(id) : state.expanded.add(id);
        if (n) return replaceCard(n);
        return loadNotes();
      }
      if (act === "edit") { state.editing = id; state.editingSummary = null; state.confirmDelete = null; if (n) return replaceCard(n); return loadNotes(); }
      if (act === "cancel") { state.editing = null; if (n) return replaceCard(n); return loadNotes(); }
      if (act === "del") { state.confirmDelete = id; if (n) return replaceCard(n); return loadNotes(); }
      if (act === "del-no") { state.confirmDelete = null; if (n) return replaceCard(n); return loadNotes(); }
      if (act === "del-yes") {
        await invoke("delete_note", { id });
        state.confirmDelete = null;
        return; // notes-changed 事件会刷新
      }
      if (act === "save") {
        const f = (k) => card.querySelector(`[data-f="${k}"]`);
        try {
          await invoke("update_note", {
            id,
            category: f("category").value,
            content: f("content").value,
            note: f("note").value,
          });
          state.editing = null;
        } catch (e) {
          f("err").textContent = errText(e);
        }
      }
    })
  );
}

function bindCards() {
  document.querySelectorAll("#list .card").forEach(bindCard);
}

// ---------- 设置 ----------

const CODE_NAMES = { Space: "Space", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/" };

function prettyHotkey(s) {
  return s.split("+").map((p) => {
    if (p.startsWith("Key")) return p.slice(3);
    if (p.startsWith("Digit")) return p.slice(5);
    return CODE_NAMES[p] || p;
  }).join(" + ");
}

function hotkeyFromEvent(e) {
  if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return null; // 只按了修饰键，继续等
  const mods = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  return [...mods, e.code].join("+");
}

const THEME_OPTIONS = [
  ["auto", "跟随系统", "linear-gradient(90deg, #e9e6e1 50%, #1c1f24 50%)"],
  ["mist", "雾霭", "linear-gradient(135deg, #f3f1ed, #c9d3dd 60%, #d9c9bd)"],
  ["night", "夜航", "linear-gradient(135deg, #1c1f24, #2c3a40 60%, #3a3346)"],
  ["celadon", "青瓷", "linear-gradient(90deg, #2e3437 30%, #f1efea 30%, #f1efea 80%, #5f8f8b 80%)"],
];

async function renderSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    main.innerHTML = `<div class="empty">读取设置失败：${esc(e)}</div>`;
    return;
  }
  state.focus = s.focus || "";
  main.innerHTML = `
    <div class="settings">
      <h2 class="page-title">设置</h2>
      <section>
        <h2>当前主攻方向</h2>
        <p class="muted">写下你近期正在推进的任务、项目或学习方向。填写后，笔记列表可选“与主攻方向相关”实时排序，修改后立即生效。</p>
        <textarea id="focus-input" class="w-full" rows="2" placeholder="例如：用 Rust 和 Tauri 开发桌面效率工具，关注本地数据库与轻量界面">${esc(s.focus || "")}</textarea>
        <div class="edit-row">
          <button class="primary" id="focus-save">保存</button>
          <button id="focus-clear" ${s.focus ? "" : "hidden"}>清空</button>
          <span class="msg grow" id="focus-msg"></span>
        </div>
      </section>
      <section>
        <h2>外观</h2>
        <div class="theme-pick" id="theme-pick">
          ${THEME_OPTIONS.map(([id, name, sw]) => `<button data-theme-id="${id}"><i style="background:${sw}"></i>${name}</button>`).join("")}
        </div>
        <p class="muted">“跟随系统”时，Windows 浅色模式用雾霭，深色模式用夜航。</p>
      </section>
      <section>
        <h2>采集快捷键</h2>
        <p class="muted">选中文字后按下它，会弹出“灵感 / 技能 / 知识 / 下一个就办”四个按钮，按 1–4 直接保存；按 Tab 可以先写一句为什么记它。</p>
        <div class="hotkey-box" id="hk" tabindex="0">${esc(prettyHotkey(s.hotkey))}</div>
        <div class="msg ${s.hotkey_error ? "err" : ""}" id="hk-msg">${esc(s.hotkey_error || "点击上面的框，然后按下新的组合键。Esc 取消。")}</div>
        <ul class="tips">
          <li>必须包含 Ctrl、Alt 或 Shift；不支持 Win 键。</li>
          <li>只能检测出被其他程序“全局”占用的组合。如果某个软件只在自己窗口里用这个组合（例如浏览器的 Ctrl+Shift+C），这里检测不到，试用时发现冲突就换一个。</li>
          <li>推荐 Ctrl+Alt+字母，冲突最少。</li>
        </ul>
      </section>
      <div id="search-hk"></div>
      <section>
        <h2>开机自动启动</h2>
        <label><input type="checkbox" id="autostart" ${s.autostart ? "checked" : ""}/> 登录 Windows 后自动在托盘运行</label>
        <div class="msg" id="as-msg"></div>
      </section>
      <section>
        <h2>数据位置</h2>
        <p><code>${esc(s.data_dir)}\\synapse.db</code></p>
        <p class="muted">所有记录保存在本机。想备份到云端，在下方“云端备份”里选择 Google Drive、OneDrive 等同步软件的文件夹。</p>
        <p class="muted">取词失败时，同目录下的 <code>capture.log</code> 记录了每次取词的步骤（不含选中的正文），把相关几行发给开发者即可定位原因。</p>
      </section>
      <div id="phase3-extra"></div>
      <div id="settings-extra"></div>
    </div>`;

  const focusInput = document.getElementById("focus-input");
  const focusClear = document.getElementById("focus-clear");
  const focusMsg = document.getElementById("focus-msg");
  const saveFocus = async (val) => {
    try {
      const saved = await invoke("set_focus", { focus: val });
      state.focus = saved;
      focusInput.value = saved;
      focusClear.hidden = !saved;
      focusMsg.className = "msg ok";
      focusMsg.textContent = saved ? "已保存，按主攻方向排序会立即按新内容计算。" : "已清空主攻方向。";
    } catch (err) {
      focusMsg.className = "msg err";
      focusMsg.textContent = "保存失败：" + err;
    }
  };
  document.getElementById("focus-save").addEventListener("click", () => saveFocus(focusInput.value));
  focusClear.addEventListener("click", () => saveFocus(""));
  focusInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.ctrlKey) { e.preventDefault(); saveFocus(focusInput.value); }
  });

  const pick = document.getElementById("theme-pick");
  const markTheme = () => pick.querySelectorAll("button").forEach((b) => b.classList.toggle("on", b.dataset.themeId === window.synapseTheme.get()));
  pick.querySelectorAll("button").forEach((b) => b.addEventListener("click", () => { window.synapseTheme.set(b.dataset.themeId); markTheme(); }));
  markTheme();
  renderPhase3Settings(document.getElementById("phase3-extra"));
  renderSettingsExtra(document.getElementById("settings-extra"));

  const box = document.getElementById("hk");
  const msg = document.getElementById("hk-msg");
  let recording = false;

  const stop = async (text, cls) => {
    recording = false;
    box.classList.remove("recording");
    window.removeEventListener("keydown", onKey, true);
    try { await invoke("pause_hotkey", { paused: false }); }
    catch (e) { text = String(e); cls = "err"; }
    if (text !== undefined) { msg.textContent = text; msg.className = "msg " + (cls || ""); }
  };

  const onKey = async (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") { box.textContent = prettyHotkey(s.hotkey); return stop("已取消。", ""); }
    const hk = hotkeyFromEvent(e);
    if (!hk) { box.textContent = "请继续按下一个普通键…"; return; }
    box.textContent = prettyHotkey(hk);
    try {
      // set_hotkey 会自己注册新键，录制期间的暂停状态要先恢复，避免旧键丢失
      await invoke("pause_hotkey", { paused: false }).catch(() => {});
      const saved = await invoke("set_hotkey", { hotkey: hk });
      s.hotkey = saved;
      recording = false;
      box.classList.remove("recording");
      window.removeEventListener("keydown", onKey, true);
      msg.textContent = `已改为 ${prettyHotkey(saved)}，立即生效。`;
      msg.className = "msg ok";
    } catch (err) {
      box.textContent = prettyHotkey(s.hotkey);
      stop(String(err), "err");
    }
  };

  box.addEventListener("click", async () => {
    if (recording) return;
    recording = true;
    box.classList.add("recording");
    box.textContent = "请按下组合键…";
    msg.textContent = "";
    await invoke("pause_hotkey", { paused: true }).catch(() => {});
    window.addEventListener("keydown", onKey, true);
  });
  box.addEventListener("blur", () => { if (recording) { box.textContent = prettyHotkey(s.hotkey); stop(); } });

  document.getElementById("autostart").addEventListener("change", async (e) => {
    const m = document.getElementById("as-msg");
    try {
      const on = await invoke("set_autostart", { enabled: e.target.checked });
      e.target.checked = on;
      m.textContent = on ? "已开启。" : "已关闭。";
      m.className = "msg ok";
    } catch (err) {
      m.textContent = "设置失败：" + err;
      m.className = "msg err";
    }
  });
}

// ---------- 事件 ----------

// 列表滚动后才给吸顶的搜索栏加底色，平时保持透明
main.addEventListener("scroll", () => document.body.classList.toggle("scrolled", main.scrollTop > 4), { passive: true });

listen("notes-changed", () => {
  refreshCounts();
  // 回顾、待办页自己负责刷新，避免打断正在填写的内容
  if (NOTE_VIEWS.includes(state.view)) loadNotes();
});
listen("note-enriched", (ev) => {
  const { id, ai_summary } = ev.payload || {};
  if (!id) return;
  const n = state.notes.get(id);
  if (!n) return;
  n.ai_summary = ai_summary || null;
  // 正在编辑该卡片时不打断输入；否则只就地替换这一张卡片，滚动位置不变
  if (state.editing === id || state.editingWhy === id || state.editingSummary === id) return;
  replaceCard(n);
});
listen("focus-changed", (ev) => {
  state.focus = ev.payload || "";
  updateSortControl();
  if (NOTE_VIEWS.includes(state.view) && state.sort === "focus") loadNotes();
});
listen("embeddings-progress", (ev) => {
  const { running, done, total, error } = ev.payload || {};
  const el = document.getElementById("rel-status");
  if (el && NOTE_VIEWS.includes(state.view) && effectiveSort() === "focus") {
    if (running) {
      el.hidden = false;
      el.className = "rv-note";
      el.textContent = `正在为历史笔记计算语义向量（${done}/${total}），先按已有数据展示，完成后自动更新…`;
    } else if (error) {
      el.hidden = false;
      el.className = "rv-note msg err";
      el.textContent = `部分笔记向量计算中断（已保存 ${done}/${total} 条进度，下次会从断点继续）：${error}`;
    } else {
      el.hidden = true;
    }
  }
  if (!running && !error && total > 0 && done >= total && NOTE_VIEWS.includes(state.view) && effectiveSort() === "focus") {
    loadNotes();
  }
});
listen("navigate", (ev) => {
  const p = ev.payload;
  if (["settings", "review", "todos", "skills", "action"].includes(p)) setView(p);
  else setView(NOTE_VIEWS.includes(state.view) ? state.view : "all");
});

setView("all");
refreshCounts();
