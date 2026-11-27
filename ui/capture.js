const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const LABELS = { inspiration: "灵感", skill: "技能", knowledge: "知识" };
const ORDER = ["inspiration", "skill", "knowledge"];
const app = document.getElementById("app");
let current = null;
let hideTimer = null;

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function hide() {
  clearTimeout(hideTimer);
  current = null;
  invoke("hide_capture");
}

function render(cap) {
  clearTimeout(hideTimer);
  current = cap;
  if (!cap) { app.innerHTML = ""; return; }
  if (!cap.text) {
    app.innerHTML = `<div class="error">${esc(cap.error || "没有取到文字")}</div><div class="hint">Esc 关闭</div>`;
    hideTimer = setTimeout(hide, 3500);
    return;
  }
  const src = [cap.source_app, cap.source_title].filter(Boolean).join(" · ");
  app.innerHTML = `
    <div class="preview">${esc(cap.text)}</div>
    ${src ? `<div class="source" title="${esc(src)}">来自 ${esc(src)}</div>` : ""}
    <div class="buttons">
      ${ORDER.map((c, i) => `<button class="b-${c}" data-cat="${c}">${LABELS[c]}<kbd>${i + 1}</kbd></button>`).join("")}
    </div>
    <div class="hint">按 1 / 2 / 3 快速保存，Esc 取消</div>`;
  app.querySelectorAll("button[data-cat]").forEach((b) => b.addEventListener("click", () => save(b.dataset.cat)));
}

async function save(category) {
  if (!current?.text) return;
  const cap = current;
  current = null; // 防止连按重复保存
  try {
    await invoke("save_note", {
      category,
      content: cap.text,
      sourceTitle: cap.source_title || "",
      sourceApp: cap.source_app || "",
    });
    app.innerHTML = `<div class="saved">已存为「${LABELS[category]}」</div>`;
    hideTimer = setTimeout(hide, 600);
  } catch (e) {
    current = cap;
    app.innerHTML = `<div class="error">保存失败：${esc(e)}</div>`;
    hideTimer = setTimeout(() => render(cap), 2000);
  }
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") return hide();
  const i = ["1", "2", "3"].indexOf(e.key);
  if (i >= 0) save(ORDER[i]);
});

listen("capture", (ev) => render(ev.payload));
// 窗口刚加载时可能错过了事件，主动取一次
invoke("get_pending_capture").then((cap) => { if (cap && !current) render(cap); });
