const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const ORDER = ["inspiration", "skill", "knowledge", "action"];
const LAST_KEY = "synapse-last-category";
const app = document.getElementById("app");
let current = null;
let hideTimer = null;
let actionFull = false; // “下一个就办”已满（弹出时查询一次）
let fullPrompt = false; // 正在显示“已满”提示

function catLabel(c) {
  return window.synapseI18n.catLabel(c);
}

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function lastCategory() {
  try {
    const c = localStorage.getItem(LAST_KEY);
    if (ORDER.includes(c)) return c;
  } catch (_) {}
  return "inspiration";
}

function rememberCategory(c) {
  try { localStorage.setItem(LAST_KEY, c); } catch (_) {}
}

function hide() {
  clearTimeout(hideTimer);
  current = null;
  fullPrompt = false;
  invoke("hide_capture");
}

function whyInput() {
  return document.getElementById("why");
}

function render(cap, keepWhy) {
  clearTimeout(hideTimer);
  const why = keepWhy ?? "";
  current = cap;
  fullPrompt = false;
  if (!cap) { app.innerHTML = ""; return; }
  if (!cap.text) {
    app.innerHTML = `<div class="error">${esc(cap.error || t("cap.no_text"))}</div><div class="hint">${esc(t("cap.esc_close"))}</div>`;
    hideTimer = setTimeout(hide, 3500);
    return;
  }
  const src = [cap.source_app, cap.source_title].filter(Boolean).join(" · ");
  const last = catLabel(lastCategory());
  app.innerHTML = `
    <div class="preview">${esc(cap.text)}</div>
    ${src ? `<div class="source" title="${esc(src)}">${esc(t("cap.from", { src }))}</div>` : ""}
    <input id="why" class="why" maxlength="200" tabindex="-1" autocomplete="off"
      placeholder="${esc(t("cap.why_placeholder", { cat: last }))}" value="${esc(why)}" />
    <div class="buttons">
      ${ORDER.map((c, i) => `<button class="b-${c}${c === "action" && actionFull ? " full" : ""}" data-cat="${c}" tabindex="-1"
        title="${c === "action" && actionFull ? esc(t("cap.action_full_tip")) : ""}">${esc(catLabel(c))}<kbd>${i + 1}</kbd></button>`).join("")}
    </div>
    <div class="hint">${esc(t("cap.hint"))}</div>`;
  app.querySelectorAll("button[data-cat]").forEach((b) => b.addEventListener("click", () => save(b.dataset.cat)));
  // 光标默认不在输入框里，数字键照旧直接保存
  if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
}

function showFull(cap, why) {
  fullPrompt = true;
  current = cap;
  app.innerHTML = `
    <div class="full-box">
      <div>${esc(t("cap.full_msg"))}</div>
      <div class="row">
        <button class="primary" id="to-insp">${esc(t("cap.save_as_insp"))}<kbd> 1</kbd></button>
        <button id="back">${esc(t("common.back"))}<kbd> Esc</kbd></button>
      </div>
    </div>`;
  document.getElementById("to-insp").onclick = () => save("inspiration", why);
  document.getElementById("back").onclick = () => render(cap, why);
  app.dataset.why = why;
}

async function save(category, whyOverride) {
  if (!current?.text) return;
  const cap = current;
  const why = (whyOverride ?? whyInput()?.value ?? "").trim();
  if (category === "action" && actionFull) return showFull(cap, why);
  current = null; // 防止连按重复保存
  try {
    await invoke("save_note", {
      category,
      content: cap.text,
      sourceTitle: cap.source_title || "",
      sourceApp: cap.source_app || "",
      note: why,
    });
    rememberCategory(category);
    app.innerHTML = `<div class="saved">${esc(t(why ? "cap.saved_why" : "cap.saved", { cat: catLabel(category) }))}</div>`;
    hideTimer = setTimeout(hide, 600);
  } catch (e) {
    const msg = String(e);
    if (msg.startsWith("ACTION_FULL")) { actionFull = true; return showFull(cap, why); }
    current = cap;
    app.innerHTML = `<div class="error">${esc(t("cap.save_failed", { err: msg }))}</div>`;
    hideTimer = setTimeout(() => render(cap, why), 2000);
  }
}

function digitIndex(e) {
  // 用 e.code，避免 Alt/输入法改变 e.key
  const m = /^(?:Digit|Numpad)([1-4])$/.exec(e.code);
  return m ? Number(m[1]) - 1 : -1;
}

document.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return; // 输入法正在组字
  const i = digitIndex(e);

  if (fullPrompt) {
    if (e.key === "Escape") { e.preventDefault(); render(current, app.dataset.why || ""); }
    else if (i === 0 || e.key === "Enter") { e.preventDefault(); save("inspiration", app.dataset.why || ""); }
    return;
  }

  const why = whyInput();
  const inWhy = why && document.activeElement === why;
  if (inWhy) {
    if (e.key === "Escape") { e.preventDefault(); why.blur(); return; }
    if (e.key === "Enter") { e.preventDefault(); save(lastCategory()); return; }
    if (e.altKey && i >= 0) { e.preventDefault(); save(ORDER[i]); return; }
    if (e.key === "Tab") { e.preventDefault(); why.blur(); return; }
    return; // 其余按键正常输入，包括数字
  }

  if (e.key === "Escape") return hide();
  if (e.key === "Tab" && why) { e.preventDefault(); why.focus(); return; }
  if (i >= 0 && !e.ctrlKey) { e.preventDefault(); save(ORDER[i]); }
});

async function refreshActionFull() {
  try {
    const q = await invoke("list_actions", { doneLimit: 0 });
    actionFull = q.open >= q.limit;
  } catch (_) {
    actionFull = false; // 查不到就交给保存时的校验
  }
}

// 先立刻显示（不让查询拖慢按键），查到“已满”再把第 4 个按钮变灰
async function onCapture(cap) {
  render(cap);
  await refreshActionFull();
  const b = app.querySelector('button[data-cat="action"]');
  if (b) {
    b.classList.toggle("full", actionFull);
    b.title = actionFull ? t("cap.action_full_tip") : "";
  }
}

window.synapseI18n.onChange(() => {
  if (!current) return;
  if (fullPrompt) showFull(current, app.dataset.why || "");
  else render(current, whyInput()?.value ?? "");
});

listen("capture", (ev) => onCapture(ev.payload));
// 窗口刚加载时可能错过了事件，主动取一次
invoke("get_pending_capture").then((cap) => { if (cap && !current) onCapture(cap); });
