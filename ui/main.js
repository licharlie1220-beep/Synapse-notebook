const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const LABELS = { inspiration: "灵感", skill: "技能", knowledge: "知识", action: "下一个就办" };
const STAR_KEY = "synapse-star-first";
const main = document.getElementById("main");
const state = { view: "all", query: "", editing: null, confirmDelete: null, expanded: new Set(), editingWhy: null, starFirst: loadStarFirst() };

function loadStarFirst() {
  try { return localStorage.getItem(STAR_KEY) === "1"; } catch (_) { return false; }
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

function renderNotesShell() {
  main.innerHTML = `
    <div class="toolbar">
      <input id="search" type="search" placeholder="搜索内容、原因或来源…" value="${esc(state.query)}" />
      <button id="star-first" class="${state.starFirst ? "on" : ""}" title="有星标的排在前面">★ 星标优先</button>
    </div>
    <div id="pinq"></div>
    <div id="list"></div>`;
  document.getElementById("star-first").addEventListener("click", (e) => {
    state.starFirst = !state.starFirst;
    try { localStorage.setItem(STAR_KEY, state.starFirst ? "1" : "0"); } catch (_) {}
    e.currentTarget.classList.toggle("on", state.starFirst);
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
      ${n.status === "done" ? "" : `<button data-act="demote" title="移回灵感，下次周回顾再处理">降为灵感</button>`}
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
  loadPinned();
  const list = document.getElementById("list");
  if (!list) return;
  let notes;
  try {
    if (state.view === "action") return loadActionView(list);
    notes = await invoke("list_notes", {
      category: state.view === "all" ? null : state.view,
      query: state.query || null,
      starredFirst: state.starFirst,
    });
  } catch (e) {
    list.innerHTML = `<div class="empty">读取失败：${esc(e)}</div>`;
    return;
  }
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
async function loadActionView(list) {
  if (state.query) {
    const notes = await invoke("list_notes", { category: "action", query: state.query, starredFirst: state.starFirst });
    list.innerHTML = notes.length ? notes.map(renderCard).join("") : `<div class="empty">没有匹配的记录</div>`;
    bindCards();
    return;
  }
  const q = await invoke("list_actions", { doneLimit: 500 });
  const open = q.items.filter((n) => n.status !== "done");
  const done = q.items.filter((n) => n.status === "done");
  list.innerHTML = `
    <p class="muted">放必须尽快开动的事，最多 ${q.limit} 项，满了要先完成或降为灵感。不进每周回顾，也不会提醒。采集时按 4 加入；每周回顾里也可以把灵感升级进来。</p>
    <div class="pinq" id="act-open">
      <div class="pinq-head"><span>🎯 未完成</span><span class="muted">${open.length}/${q.limit}</span></div>
      ${open.length ? open.map(pinRow).join("") : `<div class="muted" style="padding:6px 4px">没有未完成的事项。</div>`}
      <div class="msg err" data-f="pin-err"></div>
    </div>
    ${open.length ? `<h3 style="font-size:14px;margin:14px 0 8px">详情与编辑</h3>${open.map(renderCard).join("")}` : ""}
    ${done.length ? `
      <details class="pinq" id="act-done">
        <summary class="pinq-head" style="cursor:pointer"><span>已完成 ${done.length}</span><span class="muted">取消勾选可放回（受上限约束）</span></summary>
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
        <textarea data-f="note" placeholder="为什么记它 / 备注（可选）" style="min-height:50px;margin-top:6px">${esc(n.note)}</textarea>
        <div class="edit-row">
          <select data-f="category">
            ${Object.entries(LABELS).map(([k, v]) => `<option value="${k}" ${k === n.category ? "selected" : ""}>${v}</option>`).join("")}
          </select>
          <span style="flex:1" class="msg err" data-f="err"></span>
          <button data-act="cancel">取消</button>
          <button class="primary" data-act="save">保存</button>
        </div>
      </div>`;
  }
  const expanded = state.expanded.has(n.id);
  return `
    <div class="card" data-id="${n.id}">
      <div class="content ${expanded ? "" : "clamp"}" data-act="toggle" title="${expanded ? "" : "点击展开"}">${esc(n.content)}</div>
      ${state.editingWhy === n.id
        ? `<input class="why-edit" data-f="why" maxlength="500" placeholder="为什么记它？Enter 保存，Esc 取消" value="${esc(n.note)}" />`
        : n.note
          ? `<div class="remark" data-act="why" title="点击修改">${esc(n.note)}</div>`
          : `<span class="add-why" data-act="why">+ 写一句为什么记它</span>`}
      ${cardExtra(n)}
      <div class="meta">
        <button class="star ${n.starred ? "on" : ""}" data-act="star" title="${n.starred ? "取消星标" : "标为重要"}">${n.starred ? "★" : "☆"}</button>
        <span class="badge ${n.category}">${LABELS[n.category] || n.category}</span>
        <span>${fmtTime(n.created_at)}</span>
        <span class="src" title="${esc(src)}">${esc(src)}</span>
        ${state.confirmDelete === n.id
          ? `<span>确定删除？</span><button class="danger" data-act="del-yes">删除</button><button data-act="del-no">取消</button>`
          : `${n.category === "inspiration" ? `<button data-act="promote" title="放进置顶的“下一个就办”">升为就办</button>` : ""}<button data-act="edit">编辑</button><button class="danger" data-act="del">删除</button>`}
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

function bindCards() {
  document.querySelectorAll("#list .card").forEach((card) => {
    const id = card.dataset.id;
    const why = card.querySelector('[data-f="why"]');
    if (why) {
      why.focus();
      why.setSelectionRange(why.value.length, why.value.length);
      let done = false;
      const finish = async (save) => {
        if (done) return;
        done = true;
        if (save) {
          try { await invoke("set_note_text", { id, note: why.value }); }
          catch (e) { done = false; return cardError(card, e); }
        }
        if (state.editingWhy === id) state.editingWhy = null; // 期间可能已点开了另一张卡
        loadNotes();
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
        if (act === "why") { state.editingWhy = id; state.editing = null; return loadNotes(); }
        if (act === "star") {
          // 就地切换，不重排列表，避免滚动位置跳动
          const on = !el.classList.contains("on");
          try {
            await invoke("set_starred", { id, starred: on });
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
          return loadNotes();
        }
        if (act === "edit") { state.editing = id; state.confirmDelete = null; return loadNotes(); }
        if (act === "cancel") { state.editing = null; return loadNotes(); }
        if (act === "del") { state.confirmDelete = id; return loadNotes(); }
        if (act === "del-no") { state.confirmDelete = null; return loadNotes(); }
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
  });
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
  main.innerHTML = `
    <div class="settings">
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
      <section>
        <h2>开机自动启动</h2>
        <label><input type="checkbox" id="autostart" ${s.autostart ? "checked" : ""}/> 登录 Windows 后自动在托盘运行</label>
        <div class="msg" id="as-msg"></div>
      </section>
      <section>
        <h2>数据位置</h2>
        <p><code>${esc(s.data_dir)}\\synapse.db</code></p>
        <p class="muted">所有记录保存在本机；连接 Google Drive 后可备份到云端。</p>
        <p class="muted">取词失败时，同目录下的 <code>capture.log</code> 记录了每次取词的步骤（不含选中的正文），把相关几行发给开发者即可定位原因。</p>
      </section>
      <div id="phase3-extra"></div>
      <div id="settings-extra"></div>
    </div>`;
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

listen("notes-changed", () => {
  refreshCounts();
  // 回顾、待办页自己负责刷新，避免打断正在填写的内容
  if (NOTE_VIEWS.includes(state.view)) loadNotes();
});
listen("navigate", (ev) => {
  const p = ev.payload;
  if (["settings", "review", "todos", "skills", "action"].includes(p)) setView(p);
  else setView(NOTE_VIEWS.includes(state.view) ? state.view : "all");
});

setView("all");
refreshCounts();
