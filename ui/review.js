// 第二期：每周回顾、下周待办、回顾与 AI 设置。
// 依赖 main.js 中的 invoke / esc / fmtTime / LABELS / main。
// 原则：没有配置 AI 服务时，所有步骤都能手动完成，只是不显示“AI 建议”按钮。

const rv = { step: "inspiration", state: null, review: null, items: [], tags: [], cats: [], busy: false };

function weekdayName(i) {
  return t(`weekday.${i}`);
}

function splitTags(s) {
  return s.split(/[,，、;；\s]+/).map((x) => x.trim()).filter(Boolean);
}

function fmtDue(s) {
  // "2026-11-29 20:00" → "11/29（周日）20:00" / "11/29 (Sun) 20:00"
  const [d, tm] = s.split(" ");
  const dt = new Date(d + "T00:00:00");
  const wd = weekdayName(dt.getDay());
  return window.synapseI18n.lang() === "en"
    ? `${dt.getMonth() + 1}/${dt.getDate()} (${wd}) ${tm}`
    : `${dt.getMonth() + 1}/${dt.getDate()}（${wd}）${tm}`;
}

async function refreshReviewBadge() {
  try {
    const st = await invoke("get_review_state");
    const b = document.getElementById("review-badge");
    b.hidden = !(st.due && !st.completed);
    b.textContent = t("nav.due");
  } catch (e) {
    console.error(e);
  }
}

// ---------- 回顾 ----------

async function renderReview() {
  main.innerHTML = `<div class="empty">${esc(t("common.loading"))}</div>`;
  try {
    rv.state = await invoke("get_review_state");
    const prog = await invoke("begin_review");
    rv.review = prog.review;
    rv.handled = prog.handled;
  } catch (e) {
    main.innerHTML = `<div class="empty">${esc(t("review.read_failed", { err: e }))}</div>`;
    return;
  }
  const st = rv.state;
  const status = st.completed
    ? t("review.status_done", { next: fmtDue(st.next_due) })
    : st.due
      ? t("review.status_due", { period: st.period })
      : t("review.status_upcoming", { next: fmtDue(st.next_due) });
  main.innerHTML = `
    <div class="rv">
      <div class="page-head">
        <div>
          <h2 class="page-title">${esc(t("review.title"))}</h2>
          <div class="muted">${esc(status)}</div>
          <div class="muted">${t("review.target_week", { week: esc(st.target_week), range: esc(st.target_range) })}</div>
        </div>
        ${st.due && !st.completed ? `<button id="snooze">${esc(t("review.snooze"))}</button>` : ""}
      </div>
      ${st.ai.configured ? "" : `<div class="rv-note">${esc(t("review.no_ai_note"))}</div>`}
      <div class="rv-tabs" id="rv-tabs"></div>
      <div id="rv-body"></div>
      <div id="rv-history"></div>
    </div>`;
  document.getElementById("snooze")?.addEventListener("click", async (e) => {
    try {
      const tm = await invoke("snooze_review", { minutes: 60 });
      e.target.replaceWith(Object.assign(document.createElement("span"), { className: "muted", textContent: t("review.snoozed", { time: tm }) }));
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
    ["inspiration", `${catLabel("inspiration")} ${st.pending.inspiration || ""}`],
    ["skill", `${catLabel("skill")} ${st.pending.skill || ""}`],
    ["knowledge", `${catLabel("knowledge")} ${st.pending.knowledge || ""}`],
    ["finish", t("review.tab_finish")],
  ];
  document.getElementById("rv-tabs").innerHTML = tabs
    .map(([k, label], i) => `<a data-step="${k}" class="${rv.step === k ? "active" : ""}">${i + 1}. ${esc(label.trim())}</a>`)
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
    body.innerHTML = `<div class="empty">${esc(t("common.read_failed", { err: e }))}</div>`;
    return;
  }
  // “先留着”的条目本次已处理，不再显示
  rv.items = items.filter((n) => !(n.status === "inbox" && n.reviewed_at && n.reviewed_at >= rv.review.created_at));
  if (!rv.items.length) {
    const next = { inspiration: "skill", skill: "knowledge", knowledge: "finish" }[rv.step];
    body.innerHTML = `<div class="empty">${esc(t("review.step_empty", { cat: catLabel(rv.step) }))}<br/><br/><button class="primary" id="next">${esc(t("common.next"))}</button></div>`;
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
    <p class="muted">${esc(t("review.insp_desc"))}</p>
    ${rv.items.map((n) => `
      <div class="card" data-id="${n.id}">
        ${n.status === "planned" ? `<div class="extra">${esc(t("review.insp_prev_planned", { week: n.review_week || "", plan: n.plan_text || "" }))}</div>` : ""}
        <div class="content clamp">${esc(n.content)}</div>
        ${n.note ? `<div class="remark">${esc(n.note)}</div>` : ""}
        ${srcLine(n)}
        <div class="edit-row">
          <input data-f="plan" placeholder="${esc(t("review.insp_plan_placeholder"))}" value="${esc(n.status === "planned" ? n.plan_text || "" : "")}" />
          <button class="primary" data-act="plan">${esc(t("review.insp_plan_btn"))}</button>
          <button data-act="promote" title="${esc(t("review.insp_promote_title"))}">${esc(t("notes.promote"))}</button>
          <button data-act="keep">${esc(t("review.insp_keep"))}</button>
          ${n.status === "planned" ? `<button data-act="done">${esc(t("review.insp_done"))}</button>` : ""}
          <button class="danger" data-act="archive">${esc(t("review.insp_archive"))}</button>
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
        card.querySelector('[data-f="err"]').textContent = errText(e);
      }
    }));
  });
}

function renderClassify(body, cat) {
  const isSkill = cat === "skill";
  const options = isSkill ? rv.tags : rv.cats;
  const hint = isSkill ? t("review.skill_hint") : t("review.knowledge_hint");
  body.innerHTML = `
    <p class="muted">${esc(hint)}</p>
    <div class="edit-row spaced">
      ${rv.state.ai.configured ? `<button id="ai-suggest">${esc(t(isSkill ? "review.ai_suggest_tags" : "review.ai_suggest_cats"))}</button>` : ""}
      <span class="msg grow" id="ai-msg"></span>
      <button class="primary" id="save-all">${esc(t("review.save_filled"))}</button>
    </div>
    <datalist id="opts">${options.map((o) => `<option value="${esc(o)}"></option>`).join("")}</datalist>
    ${options.length ? `<div class="chips">${esc(t(isSkill ? "review.existing_tags" : "review.existing_cats"))}${options.slice(0, 30).map((o) => `<span class="chip">${esc(o)}</span>`).join("")}</div>` : ""}
    ${rv.items.map((n) => `
      <div class="card" data-id="${n.id}">
        <div class="content clamp">${esc(n.content)}</div>
        ${n.note ? `<div class="remark">${esc(n.note)}</div>` : ""}
        ${srcLine(n)}
        <div class="edit-row">
          <input data-f="val" list="opts" placeholder="${esc(t(isSkill ? "review.tags_placeholder" : "review.cat_placeholder"))}" value="${esc(isSkill ? (n.tags || []).join(", ") : n.knowledge_category || "")}" />
          <button data-act="save">${esc(t("common.save"))}</button>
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
      if (!input.value.trim()) { card.querySelector('[data-f="err"]').textContent = t("review.fill_before_save"); return; }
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
    document.getElementById("ai-msg").textContent = n ? t("review.saved_count", { count: n }) : t("review.nothing_filled");
    after();
  });

  document.getElementById("ai-suggest")?.addEventListener("click", async (e) => {
    const btn = e.target;
    const msg = document.getElementById("ai-msg");
    const cards = [...body.querySelectorAll(".card")];
    const ids = cards.map((c) => c.dataset.id);
    btn.disabled = true;
    msg.className = "msg";
    msg.textContent = t("review.ai_thinking", { name: rv.state.ai.name });
    try {
      const out = await invoke(isSkill ? "ai_suggest_tags" : "ai_suggest_categories", { ids });
      let filled = 0;
      cards.forEach((c, i) => {
        const input = c.querySelector('[data-f="val"]');
        const v = isSkill ? (out[i] || []).join(", ") : out[i] || "";
        if (v && !input.value.trim()) { input.value = v; input.classList.add("suggested"); filled++; }
      });
      msg.textContent = t("review.ai_filled", { count: filled });
    } catch (err) {
      msg.className = "msg err";
      msg.textContent = t("review.ai_suggest_failed", { err });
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
    ${rv.state.completed ? `<div class="rv-note">${esc(t("review.already_completed"))}</div>` : ""}
    ${pendingLeft ? `<div class="rv-note">${esc(t("review.pending_left", { count: pendingLeft }))}</div>` : ""}
    <h3>${esc(t("review.handled_count", { count: rv.handled.length }))}</h3>
    ${Object.entries(groups).map(([cat, rows]) => `
      <div class="card">
        <b>${esc(cat)}</b>
        <ul class="handled">${rows.map(([c, o]) => `<li><span class="muted">${esc(o)}</span> · ${esc(c.slice(0, 80))}${c.length > 80 ? "…" : ""}</li>`).join("")}</ul>
      </div>`).join("")}
    <h3>${esc(t("review.summary_title"))}</h3>
    <textarea id="summary" class="w-full" rows="6" placeholder="${esc(t("review.summary_placeholder"))}">${esc(rv.review.summary || "")}</textarea>
    <div class="edit-row">
      ${rv.state.ai.configured ? `<button id="ai-summary">${esc(t("review.ai_summary"))}</button>` : ""}
      <span class="msg grow" id="sum-msg"></span>
      <button class="primary" id="finish">${esc(t("review.finish_btn"))}</button>
    </div>`;
  document.getElementById("ai-summary")?.addEventListener("click", async (e) => {
    const msg = document.getElementById("sum-msg");
    const ta = document.getElementById("summary");
    if (ta.value.trim()) { msg.className = "msg"; msg.textContent = t("review.summary_not_empty"); return; }
    e.target.disabled = true;
    msg.className = "msg";
    msg.textContent = t("review.ai_generating", { name: rv.state.ai.name });
    try {
      ta.value = await invoke("ai_summary");
      msg.textContent = t("review.ai_generated");
    } catch (err) {
      msg.className = "msg err";
      msg.textContent = t("review.ai_gen_failed", { err });
    } finally {
      e.target.disabled = false;
    }
  });
  document.getElementById("finish").addEventListener("click", async () => {
    const msg = document.getElementById("sum-msg");
    try {
      await invoke("complete_review", { summary: document.getElementById("summary").value });
      msg.className = "msg ok";
      msg.textContent = t("review.completed_ok");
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
    el.innerHTML = `<h3>${esc(t("review.history_title"))}</h3>` + list.map((r) => `
      <details class="card">
        <summary>${esc(t("review.history_line", {
          period: r.period,
          planned: r.stats.planned ?? 0,
          promoted: r.stats.promoted ? t("review.history_promoted", { count: r.stats.promoted }) : "",
          skills: r.stats.skills ?? 0,
          knowledge: r.stats.knowledge ?? 0,
        }))}</summary>
        <div class="content history-summary">${esc(r.summary || t("review.history_no_summary"))}</div>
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
    main.innerHTML = `<div class="empty">${esc(t("common.read_failed", { err: e }))}</div>`;
    return;
  }
  if (!todos.length) {
    main.innerHTML = `<div class="empty">${esc(t("todos.empty1"))}<br/>${esc(t("todos.empty2"))}</div>`;
    return;
  }
  const byWeek = {};
  for (const item of todos) (byWeek[item.review_week || t("todos.unspecified")] ||= []).push(item);
  main.innerHTML = `
    <h2 class="page-title">${esc(t("todos.title"))}</h2>
    <p class="muted">${esc(t("todos.desc"))}</p>
    ${Object.entries(byWeek).map(([week, items]) => `
      <h3>${esc(week)}${week === st.target_week ? esc(t("todos.next_week_suffix")) : ""}</h3>
      ${items.map((n) => `
        <div class="card todo ${n.status === "done" ? "done" : ""}" data-id="${n.id}">
          <label class="todo-row">
            <input type="checkbox" ${n.status === "done" ? "checked" : ""} />
            <span class="content clamp">${esc(n.content)}</span>
          </label>
          <input class="plan" data-f="plan" placeholder="${esc(t("todos.plan_placeholder"))}" value="${esc(n.plan_text || "")}" />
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
    el.innerHTML = `<section><div class="msg err">${esc(t("review_settings.read_failed", { err: e }))}</div></section>`;
    return;
  }
  el.innerHTML = `
    <section>
      <h2>${esc(t("review_settings.schedule_title"))}</h2>
      <div class="edit-row">
        <select id="rv-day">${[0, 1, 2, 3, 4, 5, 6].map((i) => `<option value="${i}" ${i === st.day ? "selected" : ""}>${esc(weekdayName(i))}</option>`).join("")}</select>
        <input id="rv-time" type="time" value="${esc(st.time)}" />
        <button id="rv-save">${esc(t("common.save"))}</button>
        <span class="msg" id="rv-msg"></span>
      </div>
      <p class="muted">${esc(t("review_settings.schedule_desc"))}</p>
    </section>
    <section id="ai-section"></section>`;

  document.getElementById("rv-save").addEventListener("click", async () => {
    const m = document.getElementById("rv-msg");
    try {
      await invoke("set_review_schedule", { day: Number(document.getElementById("rv-day").value), time: document.getElementById("rv-time").value });
      const s2 = await invoke("get_review_state");
      m.className = "msg ok";
      m.textContent = t("review_settings.schedule_saved", { next: fmtDue(s2.next_due) });
    } catch (e) {
      m.className = "msg err";
      m.textContent = String(e);
    }
  });
  renderAiSection(document.getElementById("ai-section"), st.ai);
}

function aiHelpFor(id) {
  return {
    keyHint: t(`ai.key_${id}`),
    tips: [t(`ai.tip_${id}_1`), t(`ai.tip_${id}_2`), t(`ai.tip_${id}_3`)],
  };
}

function renderAiSection(sec, ai, pick) {
  const id = pick || ai.provider;
  const p = ai.providers.find((x) => x.id === id);
  const help = aiHelpFor(id);
  const isCurrent = id === ai.provider;
  let status;
  if (isCurrent && ai.configured) {
    status = t("ai.status_active", {
      name: esc(p.name),
      model: esc(p.model),
      embed: esc(p.can_embed ? t("ai.embed_yes") : t("ai.embed_no")),
    });
  } else if (!isCurrent && p.configured) {
    status = esc(t("ai.status_saved_other", { name: p.name }));
  } else {
    status = ai.configured
      ? esc(t("ai.status_other_active", { name: ai.name }))
      : esc(t("ai.status_none"));
  }
  sec.innerHTML = `
    <h2>${esc(t("ai.title"))}</h2>
    <div class="edit-row">
      <select id="ai-provider">
        <option value="gemini">${esc(t("ai.provider_gemini"))}</option>
        <option value="deepseek">${esc(t("ai.provider_deepseek"))}</option>
        <option value="openai">${esc(t("ai.provider_openai"))}</option>
      </select>
      <span class="muted grow">${status}</span>
    </div>
    ${id === "openai" ? `
    <div class="edit-row">
      <input id="ai-base" placeholder="${esc(t("ai.base_placeholder"))}" value="${esc(p.base_url)}" />
    </div>` : ""}
    <div class="edit-row">
      <input id="ai-key" type="password" placeholder="${esc(p.configured ? t("ai.key_saved") : help.keyHint)}" autocomplete="off" />
      <input id="ai-model" class="ai-model" placeholder="${esc(t("ai.model_placeholder"))}" value="${esc(p.model)}" />
      ${id === "openai" ? `<input id="ai-embed" placeholder="${esc(t("ai.embed_placeholder"))}" class="ai-model" value="${esc(p.embed_model)}" />` : ""}
    </div>
    <div class="edit-row">
      <button class="primary" id="ai-save">${esc(t(isCurrent && ai.configured ? "ai.test_save" : "ai.test_use"))}</button>
      ${p.configured ? `<button class="danger" id="ai-clear">${esc(t("ai.clear_key"))}</button>` : ""}
      <span class="msg grow" id="ai-msg2"></span>
    </div>
    <ul class="tips">
      ${help.tips.map((tip) => `<li>${tip}</li>`).join("")}
      <li>${t("ai.tip_privacy_1")}</li>
      <li>${t("ai.tip_privacy_2")}</li>
      <li>${t("ai.tip_privacy_3")}</li>
    </ul>
    ${isCurrent && ai.configured ? `
      <div class="ai-backfill">
        <label>
          <input type="checkbox" id="ai-auto-sum" ${ai.auto_summarize ? "checked" : ""} />
          <span>${esc(t("ai.auto_sum_label"))}</span>
          <span class="msg row-msg" id="ai-auto-msg"></span>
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
    m.textContent = t("ai.testing");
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
      m2.textContent = t("ai.saved_ok");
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
      m.textContent = on ? t("common.on_short") : t("common.off_short");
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
    msg = t("ai.bf_running", { done: st.done, total: st.total, enriched: st.enriched });
  } else if (st.error) {
    msg = t("ai.bf_error", { done: st.done, total: st.total, err: st.error });
    cls = "msg err";
  } else if (st.stopped) {
    msg = t("ai.bf_stopped", { done: st.done, total: st.total, enriched: st.enriched });
  } else if (st.total > 0 && st.done >= st.total) {
    msg = t("ai.bf_done", { enriched: st.enriched });
    cls = "msg ok";
  } else {
    msg = st.eligible
      ? t("ai.bf_eligible", { eligible: st.eligible })
      : t("ai.bf_all_done");
  }
  box.innerHTML = `
    <div class="edit-row flush">
      ${st.running
        ? `<button id="bf-stop">${esc(t("ai.bf_stop"))}</button>`
        : `<button id="bf-start" ${st.eligible ? "" : "disabled"}>${esc(st.eligible ? t("ai.bf_start_n", { count: st.eligible }) : t("ai.bf_start"))}</button>`}
      <span class="${cls} grow row-msg">${esc(msg)}</span>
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
    e.target.textContent = t("ai.bf_stopping");
    try { await invoke("stop_summary_backfill"); } catch (_) {}
  });
}

listen("summary-backfill-progress", (ev) => {
  refreshBackfillBox(ev.payload);
});

refreshReviewBadge();
