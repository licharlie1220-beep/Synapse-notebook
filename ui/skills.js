// 第三期：找技能、检索快捷键、云端备份（写入同步文件夹）设置。
// 依赖 main.js 中的 invoke / listen / esc / main / state / prettyHotkey / hotkeyFromEvent。

const sk = { query: "", result: null, selected: new Set(), busy: false };

// ---------- 找技能 ----------

async function renderSkills(autoQuery) {
  if (autoQuery) sk.query = autoQuery;
  main.innerHTML = `
    <div class="rv">
      <h2 class="page-title">${esc(t("skills.title"))}</h2>
      <p class="muted">${esc(t("skills.desc"))}</p>
      <textarea id="sk-q" class="w-full" rows="4" placeholder="${esc(t("skills.placeholder"))}">${esc(sk.query)}</textarea>
      <div class="edit-row">
        <span class="muted grow" id="sk-mode"></span>
        <button class="primary" id="sk-go">${esc(t("skills.search_btn"))}</button>
      </div>
      <div id="sk-results"></div>
    </div>`;
  const q = document.getElementById("sk-q");
  q.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.ctrlKey) runSkillSearch(); });
  document.getElementById("sk-go").addEventListener("click", runSkillSearch);
  if (autoQuery) runSkillSearch();
  else if (sk.result) renderSkillResults();
  else q.focus();
}

async function runSkillSearch() {
  const q = document.getElementById("sk-q");
  if (!q || sk.busy) return;
  sk.query = q.value.trim();
  const out = document.getElementById("sk-results");
  const mode = document.getElementById("sk-mode");
  if (!sk.query) { mode.textContent = t("skills.empty_query"); return; }
  sk.busy = true;
  mode.className = "muted";
  mode.textContent = t("skills.searching");
  out.innerHTML = "";
  try {
    sk.result = await invoke("search_skills", { query: sk.query });
    sk.selected = new Set();
    renderSkillResults();
  } catch (e) {
    mode.className = "msg err";
    mode.textContent = String(e);
  } finally {
    sk.busy = false;
  }
}

function renderSkillResults() {
  const out = document.getElementById("sk-results");
  const mode = document.getElementById("sk-mode");
  const r = sk.result;
  if (!out || !r) return;
  mode.className = r.warning ? "msg err" : "muted";
  mode.textContent = r.warning || (r.mode === "semantic"
    ? t("skills.mode_semantic", { provider: r.provider })
    : r.provider
      ? t("skills.mode_kw_no_embed", { provider: r.provider })
      : t("skills.mode_kw_no_ai"));
  if (!r.hits.length) {
    out.innerHTML = `<div class="empty">${esc(t("skills.no_hits1"))}<br/>${esc(t("skills.no_hits2"))}</div>`;
    return;
  }
  out.innerHTML = `
    ${r.hits.map((h) => `
      <label class="card sk-hit" data-id="${h.note.id}">
        <div class="todo-row">
          <input type="checkbox" ${sk.selected.has(h.note.id) ? "checked" : ""} />
          <div class="grow">
            <div class="content clamp">${esc(h.note.content)}</div>
            ${h.note.note ? `<div class="remark">${esc(h.note.note)}</div>` : ""}
            <div class="extra">${h.note.tags.map((tg) => `#${esc(tg)}`).join(" ")}</div>
            <div class="why-match">${esc(t("skills.match", { reasons: h.reasons.join(t("skills.match_sep")) }))}</div>
          </div>
        </div>
      </label>`).join("")}
    <div class="sk-bar">
      <span id="sk-count" class="muted grow"></span>
      <button id="sk-copy" class="primary">${esc(t("skills.copy"))}</button>
    </div>`;
  const update = () => {
    document.getElementById("sk-count").textContent = sk.selected.size
      ? t("skills.selected", { count: sk.selected.size })
      : t("skills.select_hint");
    document.getElementById("sk-copy").disabled = !sk.selected.size;
  };
  out.querySelectorAll(".sk-hit").forEach((card) => {
    card.querySelector("input").addEventListener("change", (e) => {
      e.target.checked ? sk.selected.add(card.dataset.id) : sk.selected.delete(card.dataset.id);
      update();
    });
  });
  document.getElementById("sk-copy").addEventListener("click", async () => {
    const chosen = r.hits.filter((h) => sk.selected.has(h.note.id));
    const text = t("skills.copy_header", { query: sk.query }) +
      chosen.map((h, i) => `${i + 1}. ${h.note.content}${h.note.note ? t("skills.copy_note", { note: h.note.note }) : ""}`).join("\n");
    const btn = document.getElementById("sk-copy");
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = Object.assign(document.createElement("textarea"), { value: text });
      document.body.append(ta);
      ta.select();
      document.execCommand("copy");
      ta.remove();
    }
    btn.textContent = t("skills.copied");
    setTimeout(() => { btn.textContent = t("skills.copy"); }, 2000);
  });
  update();
}

listen("skill-query", (ev) => {
  state.view = "skills";
  document.querySelectorAll("nav a").forEach((a) => a.classList.toggle("active", a.dataset.view === "skills"));
  renderSkills(ev.payload);
});

// 主窗口刚启动时可能错过了事件，主动取一次
invoke("take_pending_query").then((q) => { if (q) { setView("skills"); renderSkills(q); } }).catch(() => {});

// ---------- 设置：检索快捷键 + Google Drive ----------

function setupRecorder(box, msg, kind, current) {
  let recording = false;
  let cur = current;
  const stop = async (text, cls) => {
    recording = false;
    box.classList.remove("recording");
    window.removeEventListener("keydown", onKey, true);
    try { await invoke("pause_hotkey", { paused: false }); } catch (e) { text = String(e); cls = "err"; }
    if (text !== undefined) { msg.textContent = text; msg.className = "msg " + (cls || ""); }
  };
  const onKey = async (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") { box.textContent = prettyHotkey(cur); return stop(t("settings.hk_cancelled"), ""); }
    const hk = hotkeyFromEvent(e);
    if (!hk) { box.textContent = t("settings.hk_need_key"); return; }
    box.textContent = prettyHotkey(hk);
    await invoke("pause_hotkey", { paused: false }).catch(() => {});
    try {
      cur = await invoke("set_hotkey", { hotkey: hk, kind });
      recording = false;
      box.classList.remove("recording");
      window.removeEventListener("keydown", onKey, true);
      msg.textContent = t("settings.hk_changed", { hk: prettyHotkey(cur) });
      msg.className = "msg ok";
    } catch (err) {
      box.textContent = prettyHotkey(cur);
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
  box.addEventListener("blur", () => { if (recording) { box.textContent = prettyHotkey(cur); stop(); } });
}

async function renderPhase3Settings(el) {
  let s, b;
  try {
    [s, b] = await Promise.all([invoke("get_settings"), invoke("backup_status")]);
  } catch (e) {
    el.innerHTML = `<section><div class="msg err">${esc(t("settings.read_failed", { err: e }))}</div></section>`;
    return;
  }
  // 检索快捷键紧挨着采集快捷键显示（设置页里预留了 #search-hk）；找不到位置时放在备份前面
  const hkHtml = `
    <section>
      <h2>${esc(t("settings.hk_search_title"))}</h2>
      <p class="muted">${esc(t("settings.hk_search_desc"))}</p>
      <div class="hotkey-box" id="hk2" tabindex="0">${esc(prettyHotkey(s.search_hotkey))}</div>
      <div class="msg" id="hk2-msg">${esc(t("settings.hk_hint"))}</div>
    </section>`;
  const hkSlot = document.getElementById("search-hk");
  if (hkSlot) hkSlot.innerHTML = hkHtml;
  el.innerHTML = `${hkSlot ? "" : hkHtml}
    <section>
      <h2>${esc(t("backup.title"))}</h2>
      ${b.dir
        ? `<p>${esc(t("backup.dir_label"))}<code>${esc(b.dir)}\\Synapse 笔记</code></p>
           <p>${b.last ? esc(t("backup.last", { time: b.last })) : esc(t("backup.never"))}</p>
           ${b.last_error ? `<p class="msg err">${esc(t("backup.last_err", { err: b.last_error }))}</p>` : ""}`
        : `<p class="muted">${esc(t("backup.not_set"))}</p>`}
      <div class="edit-row">
        <button class="${b.dir ? "" : "primary"}" id="bk-choose">${esc(t(b.dir ? "backup.change_dir" : "backup.choose_dir"))}</button>
        ${b.dir ? `<button class="primary" id="bk-now">${esc(t("backup.now"))}</button><button id="bk-restore">${esc(t("backup.restore"))}</button><button class="danger" id="bk-off">${esc(t("backup.stop"))}</button>` : ""}
        <span class="msg grow" id="bk-msg"></span>
      </div>
      <ul class="tips">
        <li>${t("backup.tip1")}</li>
        <li>${t("backup.tip2")}</li>
        <li>${t("backup.tip3")}</li>
      </ul>
    </section>`;

  setupRecorder(document.getElementById("hk2"), document.getElementById("hk2-msg"), "search", s.search_hotkey);

  const msg = () => document.getElementById("bk-msg");
  const busy = (btn, text) => { btn.disabled = true; msg().className = "msg"; msg().textContent = text; };
  const fail = (btn, e) => { btn.disabled = false; msg().className = "msg err"; msg().textContent = String(e); };

  document.getElementById("bk-choose").addEventListener("click", async (e) => {
    const btn = e.target;
    busy(btn, t("backup.picking"));
    try {
      const dir = await invoke("backup_choose_dir");
      if (!dir) { btn.disabled = false; msg().textContent = ""; return; }
      msg().textContent = t("backup.running");
      await invoke("backup_now");
      renderPhase3Settings(el);
    } catch (err) { fail(btn, err); }
  });
  document.getElementById("bk-now")?.addEventListener("click", async (e) => {
    const btn = e.target;
    busy(btn, t("backup.running"));
    try {
      const r = await invoke("backup_now");
      btn.disabled = false;
      msg().className = "msg ok";
      msg().textContent = t("backup.done", { notes: r.notes, categories: r.categories, at: r.at });
    } catch (err) { fail(btn, err); }
  });
  document.getElementById("bk-restore")?.addEventListener("click", async (e) => {
    const btn = e.target;
    if (btn.dataset.confirm !== "1") {
      btn.dataset.confirm = "1";
      btn.textContent = t("backup.restore_confirm");
      msg().className = "msg";
      msg().textContent = t("backup.restore_hint");
      return;
    }
    busy(btn, t("backup.restoring"));
    try {
      const r = await invoke("backup_restore");
      btn.disabled = false;
      btn.dataset.confirm = "";
      btn.textContent = t("backup.restore");
      msg().className = "msg ok";
      msg().textContent = t("backup.restored", { inserted: r.inserted, updated: r.updated, skipped: r.skipped });
      refreshCounts();
      invoke("get_focus").then((f) => {
        state.focus = f || "";
        const fi = document.getElementById("focus-input");
        const fc = document.getElementById("focus-clear");
        if (fi) fi.value = state.focus;
        if (fc) fc.hidden = !state.focus;
      }).catch(() => {});
    } catch (err) { fail(btn, err); }
  });
  document.getElementById("bk-off")?.addEventListener("click", async (e) => {
    try { await invoke("backup_clear_dir"); renderPhase3Settings(el); } catch (err) { fail(e.target, err); }
  });
}

listen("backup-done", (ev) => {
  if (!ev.payload.ok) console.warn("Auto backup failed", ev.payload.error);
});
