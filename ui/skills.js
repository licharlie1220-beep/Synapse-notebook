// 第三期：找技能、检索快捷键、云端备份（写入同步文件夹）设置。
// 依赖 main.js 中的 invoke / listen / esc / main / state / prettyHotkey / hotkeyFromEvent。

const sk = { query: "", result: null, selected: new Set(), busy: false };

// ---------- 找技能 ----------

async function renderSkills(autoQuery) {
  if (autoQuery) sk.query = autoQuery;
  main.innerHTML = `
    <div class="rv">
      <h2 class="page-title">找技能</h2>
      <p class="muted">描述你接下来要做的任务，从收集的技能里找出相关的，挑选后复制给 AI 或自己参考。也可以在任何输入框里选中任务描述，按检索快捷键直接来到这里。</p>
      <textarea id="sk-q" class="w-full" rows="4" placeholder="例如：做一个 Windows 托盘小工具，需要全局快捷键和本地数据库">${esc(sk.query)}</textarea>
      <div class="edit-row">
        <span class="muted grow" id="sk-mode"></span>
        <button class="primary" id="sk-go">检索（Ctrl+Enter）</button>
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
  if (!sk.query) { mode.textContent = "先描述一下你要做的任务。"; return; }
  sk.busy = true;
  mode.className = "muted";
  mode.textContent = "检索中…（第一次使用 AI 检索时，需要先为所有技能计算向量，会慢一些）";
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
  mode.textContent = r.warning || (r.mode === "semantic" ? `语义检索（${r.provider}）` : r.provider ? `关键词检索（${r.provider} 不支持语义检索，按字面和标签匹配）` : "关键词检索（未配置 AI，按字面和标签匹配）");
  if (!r.hits.length) {
    out.innerHTML = `<div class="empty">没有找到相关技能。<br/>可以换个说法，或在每周回顾时给技能多打几个标签。</div>`;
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
            <div class="extra">${h.note.tags.map((t) => `#${esc(t)}`).join(" ")}</div>
            <div class="why-match">匹配：${esc(h.reasons.join("；"))}</div>
          </div>
        </div>
      </label>`).join("")}
    <div class="sk-bar">
      <span id="sk-count" class="muted grow"></span>
      <button id="sk-copy" class="primary">复制选中的技能</button>
    </div>`;
  const update = () => {
    document.getElementById("sk-count").textContent = sk.selected.size ? `已选 ${sk.selected.size} 条` : "勾选要用的技能";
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
    const text = `我接下来要做的任务：${sk.query}\n\n可参考我整理的这些技能：\n` +
      chosen.map((h, i) => `${i + 1}. ${h.note.content}${h.note.note ? `（备注：${h.note.note}）` : ""}`).join("\n");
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
    btn.textContent = "已复制，可以粘贴给 AI 了";
    setTimeout(() => { btn.textContent = "复制选中的技能"; }, 2000);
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
    if (e.key === "Escape") { box.textContent = prettyHotkey(cur); return stop("已取消。", ""); }
    const hk = hotkeyFromEvent(e);
    if (!hk) { box.textContent = "请继续按下一个普通键…"; return; }
    box.textContent = prettyHotkey(hk);
    await invoke("pause_hotkey", { paused: false }).catch(() => {});
    try {
      cur = await invoke("set_hotkey", { hotkey: hk, kind });
      recording = false;
      box.classList.remove("recording");
      window.removeEventListener("keydown", onKey, true);
      msg.textContent = `已改为 ${prettyHotkey(cur)}，立即生效。`;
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
    box.textContent = "请按下组合键…";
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
    el.innerHTML = `<section><div class="msg err">读取设置失败：${esc(e)}</div></section>`;
    return;
  }
  // 检索快捷键紧挨着采集快捷键显示（设置页里预留了 #search-hk）；找不到位置时放在备份前面
  const hkHtml = `
    <section>
      <h2>检索快捷键</h2>
      <p class="muted">在任何输入框里（比如 AI 对话框）选中你写的任务描述，按下它，直接在“找技能”里检索。</p>
      <div class="hotkey-box" id="hk2" tabindex="0">${esc(prettyHotkey(s.search_hotkey))}</div>
      <div class="msg" id="hk2-msg">点击上面的框，然后按下新的组合键。Esc 取消。</div>
    </section>`;
  const hkSlot = document.getElementById("search-hk");
  if (hkSlot) hkSlot.innerHTML = hkHtml;
  el.innerHTML = `${hkSlot ? "" : hkHtml}
    <section>
      <h2>云端备份</h2>
      ${b.dir
        ? `<p>备份到：<code>${esc(b.dir)}\\Synapse 笔记</code></p>
           <p>${b.last ? `上次备份：${esc(b.last)}` : "还没有备份过。"}</p>
           ${b.last_error ? `<p class="msg err">上次备份失败：${esc(b.last_error)}</p>` : ""}`
        : `<p class="muted">还没有设置。</p>`}
      <div class="edit-row">
        <button class="${b.dir ? "" : "primary"}" id="bk-choose">${b.dir ? "换个文件夹" : "选择备份文件夹"}</button>
        ${b.dir ? `<button class="primary" id="bk-now">立即备份</button><button id="bk-restore">从备份恢复</button><button class="danger" id="bk-off">停止备份</button>` : ""}
        <span class="msg grow" id="bk-msg"></span>
      </div>
      <ul class="tips">
        <li>想备份到 Google Drive：安装 Google Drive 桌面版，登录后在这里选择它的同步文件夹（通常是“我的云端硬盘”），程序写进去的备份会自动上传。OneDrive、坚果云等同理。</li>
        <li>每天自动备份一次，每次完成周回顾后也会备份。<code>备份.json</code> 是全部数据，<code>历史/</code> 保留最近 14 天，<code>知识/</code> 下每个分类一个可直接阅读的文档。</li>
        <li>换电脑时：装好程序和同步软件，等同步完，选同一个文件夹，点“从备份恢复”。</li>
      </ul>
    </section>`;

  setupRecorder(document.getElementById("hk2"), document.getElementById("hk2-msg"), "search", s.search_hotkey);

  const msg = () => document.getElementById("bk-msg");
  const busy = (btn, text) => { btn.disabled = true; msg().className = "msg"; msg().textContent = text; };
  const fail = (btn, e) => { btn.disabled = false; msg().className = "msg err"; msg().textContent = String(e); };

  document.getElementById("bk-choose").addEventListener("click", async (e) => {
    const btn = e.target;
    busy(btn, "请在弹出的窗口里选择文件夹…");
    try {
      const dir = await invoke("backup_choose_dir");
      if (!dir) { btn.disabled = false; msg().textContent = ""; return; }
      msg().textContent = "正在备份…";
      await invoke("backup_now");
      renderPhase3Settings(el);
    } catch (err) { fail(btn, err); }
  });
  document.getElementById("bk-now")?.addEventListener("click", async (e) => {
    const btn = e.target;
    busy(btn, "正在备份…");
    try {
      const r = await invoke("backup_now");
      btn.disabled = false;
      msg().className = "msg ok";
      msg().textContent = `已备份 ${r.notes} 条记录、${r.categories} 个知识分类（${r.at}）。`;
    } catch (err) { fail(btn, err); }
  });
  document.getElementById("bk-restore")?.addEventListener("click", async (e) => {
    const btn = e.target;
    if (btn.dataset.confirm !== "1") {
      btn.dataset.confirm = "1";
      btn.textContent = "确认恢复";
      msg().className = "msg";
      msg().textContent = "会把备份合并进本机：本机没有的加进来，两边都有的以较新的为准，不会删掉本机较新的内容。";
      return;
    }
    busy(btn, "正在恢复…");
    try {
      const r = await invoke("backup_restore");
      btn.disabled = false;
      btn.dataset.confirm = "";
      btn.textContent = "从备份恢复";
      msg().className = "msg ok";
      msg().textContent = `恢复完成：新增 ${r.inserted} 条，更新 ${r.updated} 条，未变 ${r.skipped} 条。`;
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
  if (!ev.payload.ok) console.warn("自动备份失败", ev.payload.error);
});
