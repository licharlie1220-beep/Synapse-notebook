const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const CAT_ORDER = ["inspiration", "skill", "knowledge", "action"];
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

function catLabel(c) {
  return CAT_ORDER.includes(c) ? window.synapseI18n.catLabel(c) : c;
}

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
  return String(e).replace(/^ACTION_FULL[：:]\s*/, "");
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
    opt.textContent = hasFocus() ? t("notes.sort_focus") : t("notes.sort_focus_unset");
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
      <input id="search" type="search" placeholder="${esc(t("notes.search_placeholder"))}" value="${esc(state.query)}" />
      <select id="sort-mode" class="sort-select" title="${esc(t("notes.sort_title"))}">
        <option value="time" ${curSort === "time" ? "selected" : ""}>${esc(t("notes.sort_time"))}</option>
        <option value="star" ${curSort === "star" ? "selected" : ""}>${esc(t("notes.sort_star"))}</option>
        <option value="focus" ${!hasFocus() ? "disabled" : ""} ${curSort === "focus" ? "selected" : ""}>${esc(hasFocus() ? t("notes.sort_focus") : t("notes.sort_focus_unset"))}</option>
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
  let timer;
  input.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(() => { state.query = input.value; loadNotes(); }, 200);
  });
  loadNotes();
}

// ---------- 置顶区：下一个就办 ----------

async function loadPinned() {
  const box = document.getElementById("pinq");
  if (!box) return;
  // 置顶区只在“全部”里显示：灵感 / 技能 / 知识各自的视图保持干净，
  // “下一个就办”页面自己显示完整列表；搜索时也不显示，免得挡住结果
  if (state.view !== "all" || state.query) { box.innerHTML = ""; return; }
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
      <div class="pinq-head"><span>${esc(t("notes.pin_head"))}</span><span class="muted">${esc(t("notes.pin_hint", { open: open.length, limit: q.limit }))}</span></div>
      ${open.map(pinRow).join("")}
      <div class="msg err" data-f="pin-err"></div>
    </div>`;
  bindPinRows(box);
}

function pinRow(n) {
  return `
    <div class="pin-row ${n.status === "done" ? "done" : ""}" data-id="${n.id}">
      <input type="checkbox" ${n.status === "done" ? "checked" : ""} title="${esc(n.status === "done" ? t("notes.uncheck_done") : t("notes.mark_done"))}" />
      <div class="body">
        <div class="txt" title="${esc(n.content)}">${esc(n.content)}</div>
        ${n.note ? `<div class="why">${esc(t("notes.why_prefix", { note: n.note }))}</div>` : ""}
        ${n.status === "done" && n.done_at ? `<div class="why">${esc(t("notes.done_at", { time: fmtTime(n.done_at) }))}</div>` : ""}
      </div>
      ${n.status === "done" ? "" : `<button class="ghost sm" data-act="demote" title="${esc(t("notes.demote_title"))}">${esc(t("notes.demote"))}</button>`}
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
    list.innerHTML = `<div class="empty">${esc(t("notes.calculating_rel"))}</div>`;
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
    list.innerHTML = `<div class="empty">${esc(t("common.read_failed", { err: e }))}</div>`;
    return;
  }
  if (seq !== loadSeq) return;
  state.notes = new Map(notes.map((n) => [n.id, n]));
  if (!notes.length) {
    list.innerHTML = state.query
      ? `<div class="empty">${esc(t("notes.no_match"))}</div>`
      : `<div class="empty">${esc(t("notes.empty_line1"))}<br/>${esc(t("notes.empty_line2"))}</div>`;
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
    list.innerHTML = notes.length ? notes.map(renderCard).join("") : `<div class="empty">${esc(t("notes.no_match"))}</div>`;
    bindCards();
    return;
  }
  const q = await invoke("list_actions", { doneLimit: 500 });
  if (seq !== undefined && seq !== loadSeq) return;
  const open = q.items.filter((n) => n.status !== "done");
  const done = q.items.filter((n) => n.status === "done");
  state.notes = new Map(open.map((n) => [n.id, n]));
  list.innerHTML = `
    <p class="muted">${esc(t("notes.action_desc", { limit: q.limit }))}</p>
    <div class="pinq" id="act-open">
      <div class="pinq-head"><span>${esc(t("notes.action_open_head"))}</span><span class="muted">${open.length}/${q.limit}</span></div>
      ${open.length ? open.map(pinRow).join("") : `<div class="muted empty-row">${esc(t("notes.action_empty"))}</div>`}
      <div class="msg err" data-f="pin-err"></div>
    </div>
    ${open.length ? `<h3>${esc(t("notes.action_details"))}</h3>${open.map(renderCard).join("")}` : ""}
    ${done.length ? `
      <details class="pinq" id="act-done">
        <summary class="pinq-head"><span>${esc(t("notes.action_done_head", { count: done.length }))}</span><span class="muted">${esc(t("notes.action_done_hint"))}</span></summary>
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
        <textarea data-f="note" class="note-edit" placeholder="${esc(t("notes.note_edit_placeholder"))}">${esc(n.note)}</textarea>
        <div class="edit-row">
          <select data-f="category">
            ${CAT_ORDER.map((k) => `<option value="${k}" ${k === n.category ? "selected" : ""}>${esc(catLabel(k))}</option>`).join("")}
          </select>
          <span class="grow msg err" data-f="err"></span>
          <button data-act="cancel">${esc(t("common.cancel"))}</button>
          <button class="primary" data-act="save">${esc(t("common.save"))}</button>
        </div>
      </div>`;
  }
  const expanded = state.expanded.has(n.id);
  const hasSum = Boolean(n.ai_summary);
  const summaryHtml = state.editingSummary === n.id
    ? `<div class="sum-edit-row">
         <input data-f="summary" maxlength="160" placeholder="${esc(t("notes.sum_placeholder"))}" value="${esc(n.ai_summary || "")}" />
         <button class="primary" data-act="sum-save">${esc(t("common.save"))}</button>
         ${hasSum ? `<button class="danger" data-act="sum-clear" title="${esc(t("notes.sum_clear_title"))}">${esc(t("common.clear"))}</button>` : ""}
         <button data-act="sum-cancel">${esc(t("common.cancel"))}</button>
       </div>`
    : hasSum
      ? `<div class="sum-row">
           <div class="ai-summary" data-act="sum-edit" title="${esc(t("notes.sum_click_edit"))}">${esc(n.ai_summary)}</div>
           <button class="sum-act ghost sm" data-act="sum-edit" title="${esc(t("notes.sum_edit_title"))}">${esc(t("common.edit"))}</button>
           <button class="sum-act ghost sm danger" data-act="sum-clear" title="${esc(t("notes.sum_clear_title"))}">${esc(t("common.clear"))}</button>
         </div>`
      : "";
  const clampCls = expanded ? "" : hasSum ? "clamp clamp-2" : "clamp";
  const relHtml = typeof n.relevance === "number" && n.relevance > 0.05
    ? `<span class="rel-meter" title="${esc(t("notes.rel_title"))}"><i style="width:${Math.round(n.relevance * 100)}%;opacity:${(0.35 + n.relevance * 0.65).toFixed(2)}"></i></span>`
    : "";
  return `
    <div class="card" data-id="${n.id}">
      ${summaryHtml}
      <div class="content ${clampCls}" data-act="toggle" title="${esc(expanded ? t("notes.click_collapse") : t("notes.click_expand"))}">${esc(n.content)}</div>
      ${state.editingWhy === n.id
        ? `<input class="why-edit" data-f="why" maxlength="500" placeholder="${esc(t("notes.why_inline_placeholder"))}" value="${esc(n.note)}" />`
        : n.note
          ? `<div class="remark" data-act="why" title="${esc(t("notes.click_edit"))}">${esc(n.note)}</div>`
          : `<span class="add-why" data-act="why">${esc(t("notes.add_why"))}</span>`}
      ${cardExtra(n)}
      <div class="meta">
        <button class="star ${n.starred ? "on" : ""}" data-act="star" title="${esc(n.starred ? t("notes.unstar") : t("notes.star"))}">${n.starred ? "★" : "☆"}</button>
        <span class="badge ${n.category}">${esc(catLabel(n.category))}</span>
        ${relHtml}
        <span>${fmtTime(n.created_at)}</span>
        <span class="src" title="${esc(src)}">${esc(src)}</span>
        ${state.confirmDelete === n.id
          ? `<span>${esc(t("notes.confirm_delete"))}</span><button class="danger" data-act="del-yes">${esc(t("common.delete"))}</button><button data-act="del-no">${esc(t("common.cancel"))}</button>`
          : `${n.category === "inspiration" ? `<button data-act="promote" title="${esc(t("notes.promote_title"))}">${esc(t("notes.promote"))}</button>` : ""}${!hasSum && n.content.length > 100 ? `<button data-act="sum-edit" title="${esc(t("notes.summary_btn_title"))}">${esc(t("notes.summary_btn"))}</button>` : ""}<button data-act="edit">${esc(t("common.edit"))}</button><button class="danger" data-act="del">${esc(t("common.delete"))}</button>`}
      </div>
    </div>`;
}

function cardExtra(n) {
  const bits = [];
  const sep = window.synapseI18n.lang() === "en" ? ": " : "：";
  if (n.category === "inspiration" && n.status === "planned") {
    bits.push(esc(t("notes.extra_planned", { week: n.review_week || "", plan: n.plan_text ? sep + n.plan_text : "" })));
  }
  if (n.category === "inspiration" && n.status === "done") bits.push(esc(t("notes.extra_done")));
  if (n.category === "inspiration" && n.status === "archived") bits.push(esc(t("notes.extra_archived")));
  if (n.category === "skill" && n.tags?.length) bits.push(n.tags.map((tg) => `#${esc(tg)}`).join(" "));
  if (n.category === "knowledge" && n.knowledge_category) bits.push(esc(t("notes.extra_kn_cat", { cat: n.knowledge_category })));
  if (n.category === "action") {
    bits.push(n.status === "done"
      ? esc(t("notes.extra_action_done", { time: n.done_at ? " " + fmtTime(n.done_at) : "" }))
      : esc(t("notes.extra_action_open")));
  }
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
          el.title = on ? t("notes.unstar") : t("notes.star");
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
  ["auto", "settings.theme_auto", "linear-gradient(90deg, #e9e6e1 50%, #1c1f24 50%)"],
  ["mist", "settings.theme_mist", "linear-gradient(135deg, #f3f1ed, #c9d3dd 60%, #d9c9bd)"],
  ["night", "settings.theme_night", "linear-gradient(135deg, #1c1f24, #2c3a40 60%, #3a3346)"],
  ["celadon", "settings.theme_celadon", "linear-gradient(90deg, #2e3437 30%, #f1efea 30%, #f1efea 80%, #5f8f8b 80%)"],
];

const LANG_OPTIONS = [
  ["auto", "settings.lang_auto"],
  ["zh", "settings.lang_zh"],
  ["en", "settings.lang_en"],
];

async function renderSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    main.innerHTML = `<div class="empty">${esc(t("settings.read_failed", { err: e }))}</div>`;
    return;
  }
  state.focus = s.focus || "";
  main.innerHTML = `
    <div class="settings">
      <h2 class="page-title">${esc(t("settings.title"))}</h2>
      <section>
        <h2>${esc(t("settings.focus_title"))}</h2>
        <p class="muted">${esc(t("settings.focus_desc"))}</p>
        <textarea id="focus-input" class="w-full" rows="2" placeholder="${esc(t("settings.focus_placeholder"))}">${esc(s.focus || "")}</textarea>
        <div class="edit-row">
          <button class="primary" id="focus-save">${esc(t("common.save"))}</button>
          <button id="focus-clear" ${s.focus ? "" : "hidden"}>${esc(t("settings.focus_clear"))}</button>
          <span class="msg grow" id="focus-msg"></span>
        </div>
      </section>
      <section>
        <h2>${esc(t("settings.appearance_title"))}</h2>
        <div class="theme-pick" id="theme-pick">
          ${THEME_OPTIONS.map(([id, key, sw]) => `<button data-theme-id="${id}"><i style="background:${sw}"></i>${esc(t(key))}</button>`).join("")}
        </div>
        <p class="muted">${esc(t("settings.theme_desc"))}</p>
      </section>
      <section>
        <h2>${esc(t("settings.lang_title"))}</h2>
        <div class="lang-pick" id="lang-pick">
          ${LANG_OPTIONS.map(([id, key]) => `<button data-lang-id="${id}">${esc(t(key))}</button>`).join("")}
        </div>
        <p class="muted">${esc(t("settings.lang_desc"))}</p>
      </section>
      <section>
        <h2>${esc(t("settings.hk_capture_title"))}</h2>
        <p class="muted">${esc(t("settings.hk_capture_desc"))}</p>
        <div class="hotkey-box" id="hk" tabindex="0">${esc(prettyHotkey(s.hotkey))}</div>
        <div class="msg ${s.hotkey_error ? "err" : ""}" id="hk-msg">${esc(s.hotkey_error || t("settings.hk_hint"))}</div>
        <ul class="tips">
          <li>${esc(t("settings.hk_tip1"))}</li>
          <li>${esc(t("settings.hk_tip2"))}</li>
          <li>${esc(t("settings.hk_tip3"))}</li>
        </ul>
      </section>
      <div id="search-hk"></div>
      <section>
        <h2>${esc(t("settings.autostart_title"))}</h2>
        <label><input type="checkbox" id="autostart" ${s.autostart ? "checked" : ""}/> ${esc(t("settings.autostart_label"))}</label>
        <div class="msg" id="as-msg"></div>
      </section>
      <section>
        <h2>${esc(t("settings.data_title"))}</h2>
        <p><code>${esc(s.data_dir)}\\synapse.db</code></p>
        <p class="muted">${esc(t("settings.data_desc1"))}</p>
        <p class="muted">${t("settings.data_desc2")}</p>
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
      focusMsg.textContent = saved ? t("settings.focus_saved") : t("settings.focus_cleared");
    } catch (err) {
      focusMsg.className = "msg err";
      focusMsg.textContent = t("common.save_failed", { err });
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

  const langPick = document.getElementById("lang-pick");
  const markLang = () => langPick.querySelectorAll("button").forEach((b) => b.classList.toggle("on", b.dataset.langId === window.synapseI18n.get()));
  langPick.querySelectorAll("button").forEach((b) => b.addEventListener("click", async () => {
    const next = b.dataset.langId;
    window.synapseI18n.set(next);
    try { await invoke("set_language", { language: next }); } catch (e) { console.error(e); }
  }));
  markLang();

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
    if (e.key === "Escape") { box.textContent = prettyHotkey(s.hotkey); return stop(t("settings.hk_cancelled"), ""); }
    const hk = hotkeyFromEvent(e);
    if (!hk) { box.textContent = t("settings.hk_need_key"); return; }
    box.textContent = prettyHotkey(hk);
    try {
      // set_hotkey 会自己注册新键，录制期间的暂停状态要先恢复，避免旧键丢失
      await invoke("pause_hotkey", { paused: false }).catch(() => {});
      const saved = await invoke("set_hotkey", { hotkey: hk });
      s.hotkey = saved;
      recording = false;
      box.classList.remove("recording");
      window.removeEventListener("keydown", onKey, true);
      msg.textContent = t("settings.hk_changed", { hk: prettyHotkey(saved) });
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
    box.textContent = t("settings.hk_press");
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
      m.textContent = on ? t("common.on") : t("common.off");
      m.className = "msg ok";
    } catch (err) {
      m.textContent = t("settings.autostart_failed", { err });
      m.className = "msg err";
    }
  });
}

// ---------- 事件 ----------

// 列表滚动后才给吸顶的搜索栏加底色，平时保持透明
main.addEventListener("scroll", () => document.body.classList.toggle("scrolled", main.scrollTop > 4), { passive: true });

window.synapseI18n.onChange(() => {
  setView(state.view);
  if (typeof refreshReviewBadge === "function") refreshReviewBadge();
});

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
      el.textContent = t("notes.embed_running", { done, total });
    } else if (error) {
      el.hidden = false;
      el.className = "rv-note msg err";
      el.textContent = t("notes.embed_error", { done, total, err: error });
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
