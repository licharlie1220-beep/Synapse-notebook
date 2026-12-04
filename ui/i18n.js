// 多语言支持：跟随系统 / 简体中文 / English。
// 在 <head> 里同步加载（紧跟 theme.js），避免首屏闪烁；通过 localStorage + language-changed 事件在主窗口与取词弹窗间同步。
(function () {
  var KEY = "synapse-lang";
  var PREFS = ["auto", "zh", "en"];
  var listeners = [];

  var DICT = {
    zh: {
      // 应用与导航
      "app.title": "Synapse 笔记",
      "app.capture_title": "保存划词",
      "nav.all": "全部",
      "nav.skills": "找技能",
      "nav.review": "每周回顾",
      "nav.todos": "下周待办",
      "nav.settings": "设置",
      "nav.due": "待做",

      // 分类
      "cat.inspiration": "灵感",
      "cat.skill": "技能",
      "cat.knowledge": "知识",
      "cat.action": "下一个就办",

      // 通用按钮与状态
      "common.save": "保存",
      "common.cancel": "取消",
      "common.edit": "编辑",
      "common.delete": "删除",
      "common.clear": "清除",
      "common.back": "返回",
      "common.next": "下一步",
      "common.loading": "加载中…",
      "common.read_failed": "读取失败：{err}",
      "common.save_failed": "保存失败：{err}",
      "common.on": "已开启。",
      "common.off": "已关闭。",
      "common.on_short": "已开启",
      "common.off_short": "已关闭",

      // 取词弹窗
      "cap.no_text": "没有取到文字",
      "cap.esc_close": "Esc 关闭",
      "cap.from": "来自 {src}",
      "cap.why_placeholder": "按 Tab 写一句为什么记它（可选），Enter 存为「{cat}」",
      "cap.action_full_tip": "已满，先完成或降级一项",
      "cap.hint": "按 1–4 直接保存 · Tab 写原因 · Esc 取消",
      "cap.full_msg": "“下一个就办”已有 5 项没完成。先在主窗口完成或降级一项，或者这次先存为灵感。",
      "cap.save_as_insp": "改存为灵感",
      "cap.saved": "已存为「{cat}」",
      "cap.saved_why": "已存为「{cat}」，附原因",
      "cap.save_failed": "保存失败：{err}",

      // 笔记列表 & 置顶区
      "notes.search_placeholder": "搜索内容、摘要、原因或来源…",
      "notes.sort_title": "列表排序方式",
      "notes.sort_time": "按时间",
      "notes.sort_star": "★ 星标优先",
      "notes.sort_focus": "与主攻方向相关",
      "notes.sort_focus_unset": "与主攻方向相关（未填）",
      "notes.calculating_rel": "正在按主攻方向计算相关度…",
      "notes.no_match": "没有匹配的记录",
      "notes.empty_line1": "还没有记录。",
      "notes.empty_line2": "在任意窗口选中文字，按快捷键即可保存。",
      "notes.pin_head": "🎯 下一个就办",
      "notes.pin_hint": "{open}/{limit} · 勾选即完成",
      "notes.uncheck_done": "取消完成",
      "notes.mark_done": "完成",
      "notes.why_prefix": "为什么：{note}",
      "notes.done_at": "完成于 {time}",
      "notes.demote": "降为灵感",
      "notes.demote_title": "移回灵感，下次周回顾再处理",
      "notes.action_desc": "放必须尽快开动的事，最多 {limit} 项，满了要先完成或降为灵感。不进每周回顾，也不会提醒。采集时按 4 加入；每周回顾里也可以把灵感升级进来。",
      "notes.action_open_head": "🎯 未完成",
      "notes.action_empty": "没有未完成的事项。",
      "notes.action_details": "详情与编辑",
      "notes.action_done_head": "已完成 {count}",
      "notes.action_done_hint": "取消勾选可放回（受上限约束）",
      "notes.note_edit_placeholder": "为什么记它 / 备注（可选）",
      "notes.sum_placeholder": "写一句摘要（Enter 保存，Esc 取消）",
      "notes.sum_clear_title": "清除摘要",
      "notes.sum_click_edit": "点击修改摘要",
      "notes.sum_edit_title": "修改摘要",
      "notes.rel_title": "与当前主攻方向相关",
      "notes.click_collapse": "点击收起",
      "notes.click_expand": "点击展开全文",
      "notes.why_inline_placeholder": "为什么记它？Enter 保存，Esc 取消",
      "notes.click_edit": "点击修改",
      "notes.add_why": "+ 写一句为什么记它",
      "notes.unstar": "取消星标",
      "notes.star": "标为重要",
      "notes.confirm_delete": "确定删除？",
      "notes.promote": "升为就办",
      "notes.promote_title": "放进置顶的“下一个就办”",
      "notes.summary_btn": "摘要",
      "notes.summary_btn_title": "手动写一句摘要",
      "notes.extra_planned": "待办 {week}{plan}",
      "notes.extra_done": "已完成",
      "notes.extra_archived": "已丢弃",
      "notes.extra_kn_cat": "分类：{cat}",
      "notes.extra_action_done": "已完成{time}",
      "notes.extra_action_open": "未完成",
      "notes.embed_running": "正在为历史笔记计算语义向量（{done}/{total}），先按已有数据展示，完成后自动更新…",
      "notes.embed_error": "部分笔记向量计算中断（已保存 {done}/{total} 条进度，下次会从断点继续）：{err}",

      // 设置：主攻方向、外观、语言、快捷键、自启、数据位置
      "settings.title": "设置",
      "settings.read_failed": "读取设置失败：{err}",
      "settings.focus_title": "当前主攻方向",
      "settings.focus_desc": "写下你近期正在推进的任务、项目或学习方向。填写后，笔记列表可选“与主攻方向相关”实时排序，修改后立即生效。",
      "settings.focus_placeholder": "例如：用 Rust 和 Tauri 开发桌面效率工具，关注本地数据库与轻量界面",
      "settings.focus_clear": "清空",
      "settings.focus_saved": "已保存，按主攻方向排序会立即按新内容计算。",
      "settings.focus_cleared": "已清空主攻方向。",
      "settings.appearance_title": "外观",
      "settings.theme_auto": "跟随系统",
      "settings.theme_mist": "雾霭",
      "settings.theme_night": "夜航",
      "settings.theme_celadon": "青瓷",
      "settings.theme_desc": "“跟随系统”时，Windows 浅色模式用雾霭，深色模式用夜航。",
      "settings.lang_title": "语言 / Language",
      "settings.lang_auto": "跟随系统",
      "settings.lang_zh": "简体中文",
      "settings.lang_en": "English",
      "settings.lang_desc": "切换界面与 AI 输出语言，立即生效。备份文件夹名保持兼容不变。",
      "settings.hk_capture_title": "采集快捷键",
      "settings.hk_capture_desc": "选中文字后按下它，会弹出“灵感 / 技能 / 知识 / 下一个就办”四个按钮，按 1–4 直接保存；按 Tab 可以先写一句为什么记它。",
      "settings.hk_hint": "点击上面的框，然后按下新的组合键。Esc 取消。",
      "settings.hk_tip1": "必须包含 Ctrl、Alt 或 Shift；不支持 Win 键。",
      "settings.hk_tip2": "只能检测出被其他程序“全局”占用的组合。如果某个软件只在自己窗口里用这个组合（例如浏览器的 Ctrl+Shift+C），这里检测不到，试用时发现冲突就换一个。",
      "settings.hk_tip3": "推荐 Ctrl+Alt+字母，冲突最少。",
      "settings.hk_cancelled": "已取消。",
      "settings.hk_need_key": "请继续按下一个普通键…",
      "settings.hk_changed": "已改为 {hk}，立即生效。",
      "settings.hk_press": "请按下组合键…",
      "settings.hk_search_title": "检索快捷键",
      "settings.hk_search_desc": "在任何输入框里（比如 AI 对话框）选中你写的任务描述，按下它，直接在“找技能”里检索。",
      "settings.autostart_title": "开机自动启动",
      "settings.autostart_label": "登录 Windows 后自动在托盘运行",
      "settings.autostart_failed": "设置失败：{err}",
      "settings.data_title": "数据位置",
      "settings.data_desc1": "所有记录保存在本机。想备份到云端，在下方“云端备份”里选择 Google Drive、OneDrive 等同步软件的文件夹。",
      "settings.data_desc2": "取词失败时，同目录下的 <code>capture.log</code> 记录了每次取词的步骤（不含选中的正文），把相关几行发给开发者即可定位原因。",

      // 云端备份
      "backup.title": "云端备份",
      "backup.dir_label": "备份到：",
      "backup.last": "上次备份：{time}",
      "backup.never": "还没有备份过。",
      "backup.last_err": "上次备份失败：{err}",
      "backup.not_set": "还没有设置。",
      "backup.change_dir": "换个文件夹",
      "backup.choose_dir": "选择备份文件夹",
      "backup.now": "立即备份",
      "backup.restore": "从备份恢复",
      "backup.restore_confirm": "确认恢复",
      "backup.stop": "停止备份",
      "backup.tip1": "想备份到 Google Drive：安装 Google Drive 桌面版，登录后在这里选择它的同步文件夹（通常是“我的云端硬盘”），程序写进去的备份会自动上传。OneDrive、坚果云等同理。",
      "backup.tip2": "每天自动备份一次，每次完成周回顾后也会备份。<code>备份.json</code> 是全部数据，<code>历史/</code> 保留最近 14 天，<code>知识/</code> 下每个分类一个可直接阅读的文档。",
      "backup.tip3": "换电脑时：装好程序和同步软件，等同步完，选同一个文件夹，点“从备份恢复”。",
      "backup.picking": "请在弹出的窗口里选择文件夹…",
      "backup.running": "正在备份…",
      "backup.done": "已备份 {notes} 条记录、{categories} 个知识分类（{at}）。",
      "backup.restore_hint": "会把备份合并进本机：本机没有的加进来，两边都有的以较新的为准，不会删掉本机较新的内容。",
      "backup.restoring": "正在恢复…",
      "backup.restored": "恢复完成：新增 {inserted} 条，更新 {updated} 条，未变 {skipped} 条。",

      // 找技能
      "skills.title": "找技能",
      "skills.desc": "描述你接下来要做的任务，从收集的技能里找出相关的，挑选后复制给 AI 或自己参考。也可以在任何输入框里选中任务描述，按检索快捷键直接来到这里。",
      "skills.placeholder": "例如：做一个 Windows 托盘小工具，需要全局快捷键和本地数据库",
      "skills.search_btn": "检索（Ctrl+Enter）",
      "skills.empty_query": "先描述一下你要做的任务。",
      "skills.searching": "检索中…（第一次使用 AI 检索时，需要先为所有技能计算向量，会慢一些）",
      "skills.mode_semantic": "语义检索（{provider}）",
      "skills.mode_kw_no_embed": "关键词检索（{provider} 不支持语义检索，按字面和标签匹配）",
      "skills.mode_kw_no_ai": "关键词检索（未配置 AI，按字面和标签匹配）",
      "skills.no_hits1": "没有找到相关技能。",
      "skills.no_hits2": "可以换个说法，或在每周回顾时给技能多打几个标签。",
      "skills.match": "匹配：{reasons}",
      "skills.match_sep": "；",
      "skills.selected": "已选 {count} 条",
      "skills.select_hint": "勾选要用的技能",
      "skills.copy": "复制选中的技能",
      "skills.copied": "已复制，可以粘贴给 AI 了",
      "skills.copy_header": "我接下来要做的任务：{query}\n\n可参考我整理的这些技能：\n",
      "skills.copy_note": "（备注：{note}）",

      // 每周回顾 & 下周待办
      "weekday.0": "周日",
      "weekday.1": "周一",
      "weekday.2": "周二",
      "weekday.3": "周三",
      "weekday.4": "周四",
      "weekday.5": "周五",
      "weekday.6": "周六",
      "review.title": "每周回顾",
      "review.read_failed": "读取回顾失败：{err}",
      "review.status_done": "本期回顾已完成。下次：{next}",
      "review.status_due": "计划时间已到（{period}），把它做完吧。",
      "review.status_upcoming": "下次计划时间：{next}。也可以现在提前做。",
      "review.target_week": "灵感会排进下周：<b>{week}</b>（{range}）",
      "review.snooze": "1 小时后再提醒",
      "review.snoozed": "好的，{time} 再提醒你。",
      "review.no_ai_note": "未配置 AI（可选）。所有步骤都可以手动完成；想要标签和分类建议，可在设置里填写 AI 服务（Gemini / DeepSeek 等）的密钥。",
      "review.tab_finish": "完成",
      "review.step_empty": "这一步没有要处理的{cat}了。",
      "review.insp_desc": "逐条决定：排进下周（排期只是你写给自己的文字，不会提醒）、升为“下一个就办”（置顶，最多 5 项）、先留着、或者丢弃。",
      "review.insp_prev_planned": "上次排期未完成：{week} {plan}",
      "review.insp_plan_placeholder": "排期，例如：周三晚上 / 周末上午",
      "review.insp_plan_btn": "排进下周",
      "review.insp_promote_title": "放进主窗口顶部的置顶区，不进下周待办",
      "review.insp_keep": "先留着",
      "review.insp_done": "已完成",
      "review.insp_archive": "丢弃",
      "review.skill_hint": "给每条技能写上它能用在哪些任务或主题上，多个用逗号分隔。以后描述要做的任务时，就靠这些标签找出相关技能。",
      "review.knowledge_hint": "给每条知识选一个分类。云端备份会按分类整理成 Markdown 文档。",
      "review.ai_suggest_tags": "AI 建议标签",
      "review.ai_suggest_cats": "AI 建议分类",
      "review.save_filled": "保存已填写的",
      "review.existing_tags": "已有标签：",
      "review.existing_cats": "已有分类：",
      "review.tags_placeholder": "标签，如：前端开发, 写周报",
      "review.cat_placeholder": "分类，如：数据库",
      "review.fill_before_save": "先填写再保存。",
      "review.saved_count": "已保存 {count} 条。",
      "review.nothing_filled": "没有已填写的条目。",
      "review.ai_thinking": "{name} 思考中…",
      "review.ai_filled": "已填入 {count} 条建议，请检查修改后保存（空着的框才会被填）。",
      "review.ai_suggest_failed": "AI 建议失败：{err}。可以直接手动填写。",
      "review.already_completed": "本期已经完成过。可以修改小结后再次保存。",
      "review.pending_left": "还有 {count} 条没处理，它们会留到下次回顾。",
      "review.handled_count": "本次处理了 {count} 条",
      "review.summary_title": "本周小结",
      "review.summary_placeholder": "写几句这周的收获和下周的打算（可选）",
      "review.ai_summary": "AI 生成小结",
      "review.finish_btn": "完成回顾",
      "review.summary_not_empty": "小结框里已有内容。清空后再点，避免覆盖你写的。",
      "review.ai_generating": "{name} 生成中…",
      "review.ai_generated": "已生成，可以修改。",
      "review.ai_gen_failed": "生成失败：{err}",
      "review.completed_ok": "回顾完成。",
      "review.history_title": "往期回顾",
      "review.history_line": "{period} · 排期 {planned}{promoted} · 技能 {skills} · 知识 {knowledge}",
      "review.history_promoted": " · 就办 {count}",
      "review.history_no_summary": "（没有写小结）",

      // 下周待办
      "todos.title": "下周待办",
      "todos.empty1": "还没有待办。",
      "todos.empty2": "每周回顾时，把灵感“排进下周”就会出现在这里。",
      "todos.unspecified": "未指定",
      "todos.desc": "排期只是给自己的软计划，不会提醒。没完成的会在下次回顾时再拿出来。",
      "todos.next_week_suffix": "（下周）",
      "todos.plan_placeholder": "排期（可选）",

      // 回顾与 AI 设置
      "review_settings.read_failed": "读取回顾设置失败：{err}",
      "review_settings.schedule_title": "每周回顾时间",
      "review_settings.schedule_desc": "到点会弹出通知并打开回顾页。电脑关着的话，下次开机时补提醒。",
      "review_settings.schedule_saved": "已保存。下次：{next}",
      "ai.title": "AI 助手（可选）",
      "ai.provider_gemini": "Gemini（Google）",
      "ai.provider_deepseek": "DeepSeek",
      "ai.provider_openai": "其他 OpenAI 兼容服务",
      "ai.status_active": "正在使用：<b>{name}</b>，模型 <code>{model}</code>。{embed}",
      "ai.embed_yes": "找技能用语义检索。",
      "ai.embed_no": "找技能用关键词检索。",
      "ai.status_saved_other": "{name} 已保存过密钥。点“测试并使用”切换到它。",
      "ai.status_other_active": "当前使用的是 {name}。在这里配置好后会切换过来。",
      "ai.status_none": "未配置。不配置也能完整使用，只是没有标签、分类和小结的建议。",
      "ai.base_placeholder": "接口地址，如 https://dashscope.aliyuncs.com/compatible-mode/v1",
      "ai.key_saved": "已保存（留空则不修改）",
      "ai.key_gemini": "Google AI Studio 的 API 密钥",
      "ai.key_deepseek": "DeepSeek 开放平台的 API 密钥（sk- 开头）",
      "ai.key_openai": "该服务的 API 密钥",
      "ai.model_placeholder": "模型",
      "ai.embed_placeholder": "向量模型（可选）",
      "ai.test_save": "测试并保存",
      "ai.test_use": "测试并使用",
      "ai.clear_key": "删除密钥",
      "ai.testing": "正在测试连接…",
      "ai.saved_ok": "连接成功，已保存。",
      "ai.tip_gemini_1": "密钥在 aistudio.google.com 的 “Get API key” 里创建。",
      "ai.tip_gemini_2": "模型名默认 <code>gemini-flash-latest</code>，提示找不到模型时可换成 AI Studio 里列出的其他 Flash 模型。",
      "ai.tip_gemini_3": "支持语义检索：找技能时按意思匹配，不只看字面。",
      "ai.tip_deepseek_1": "密钥在 platform.deepseek.com 的 “API keys” 里创建，需要先充值。",
      "ai.tip_deepseek_2": "模型名默认 <code>deepseek-chat</code>。",
      "ai.tip_deepseek_3": "DeepSeek 没有向量接口，找技能只能用关键词检索（按字面和标签匹配）。标签、分类、小结建议都能用。",
      "ai.tip_openai_1": "适用于兼容 OpenAI 接口的服务。例如阿里云百炼：接口地址 <code>https://dashscope.aliyuncs.com/compatible-mode/v1</code>，模型 <code>qwen-plus</code>，向量模型 <code>text-embedding-v4</code>。",
      "ai.tip_openai_2": "接口地址填到 <code>/v1</code> 这一级即可，不用带 <code>/chat/completions</code>。",
      "ai.tip_openai_3": "向量模型可留空；填了才能在找技能时按意思匹配，否则用关键词检索。",
      "ai.tip_privacy_1": "密钥保存在 Windows 凭据管理器，不写入数据文件，也不会进备份。",
      "ai.tip_privacy_2": "开启“自动生成摘要”时，超过 100 字（英文约 300 字符）的正文会在后台发送给当前 AI 服务（不发来源窗口标题）；关闭后不再自动发送摘要请求。",
      "ai.tip_privacy_3": "点 AI 建议、找技能，或把列表切到“与主攻方向相关”排序时，相关笔记的正文、原因和标签也会发送给 AI 服务（向量算一次存在本地）。介意的话不要配置，或不用这些功能。",
      "ai.auto_sum_label": "采集或修改超过 100 字的笔记时，自动在后台生成摘要",
      "ai.bf_running": "正在分批生成摘要：{done} / {total}（已生成 {enriched} 条）…",
      "ai.bf_error": "已停止（{done} / {total}）：{err}",
      "ai.bf_stopped": "已中断：完成 {done} / {total}，生成了 {enriched} 条摘要。",
      "ai.bf_done": "补生成完成：共生成 {enriched} 条摘要。",
      "ai.bf_eligible": "还有 {eligible} 条超过 100 字的旧笔记尚未生成摘要（手动编辑或清除过的不会覆盖）。",
      "ai.bf_all_done": "所有超过 100 字的笔记均已有摘要。",
      "ai.bf_stop": "中断补生成",
      "ai.bf_stopping": "正在中断…",
      "ai.bf_start": "为旧笔记补生成摘要",
      "ai.bf_start_n": "为旧笔记补生成摘要（{count}）",
    },

    en: {
      // App & Navigation
      "app.title": "Synapse Notebook",
      "app.capture_title": "Save Capture",
      "nav.all": "All",
      "nav.skills": "Find Skills",
      "nav.review": "Weekly Review",
      "nav.todos": "Next Week's Todos",
      "nav.settings": "Settings",
      "nav.due": "Due",

      // Categories
      "cat.inspiration": "Idea",
      "cat.skill": "Skill",
      "cat.knowledge": "Knowledge",
      "cat.action": "Next Action",

      // Common
      "common.save": "Save",
      "common.cancel": "Cancel",
      "common.edit": "Edit",
      "common.delete": "Delete",
      "common.clear": "Clear",
      "common.back": "Back",
      "common.next": "Next",
      "common.loading": "Loading…",
      "common.read_failed": "Failed to load: {err}",
      "common.save_failed": "Failed to save: {err}",
      "common.on": "Enabled.",
      "common.off": "Disabled.",
      "common.on_short": "Enabled",
      "common.off_short": "Disabled",

      // Capture popup
      "cap.no_text": "No text captured",
      "cap.esc_close": "Esc to close",
      "cap.from": "From {src}",
      "cap.why_placeholder": "Tab: add a reason (optional) · Enter: save as {cat}",
      "cap.action_full_tip": "Queue is full — complete or demote one first",
      "cap.hint": "1–4 to save · Tab to add a reason · Esc to cancel",
      "cap.full_msg": "Next Action already has 5 open items. Complete or demote one in the main window, or save this as an Idea for now.",
      "cap.save_as_insp": "Save as Idea",
      "cap.saved": "Saved as {cat}",
      "cap.saved_why": "Saved as {cat} with reason",
      "cap.save_failed": "Save failed: {err}",

      // Notes list & pinned queue
      "notes.search_placeholder": "Search text, summaries, reasons, sources…",
      "notes.sort_title": "Sort order",
      "notes.sort_time": "Newest",
      "notes.sort_star": "★ Starred first",
      "notes.sort_focus": "Relevance to Focus",
      "notes.sort_focus_unset": "Relevance to Focus (not set)",
      "notes.calculating_rel": "Calculating relevance to Current Focus…",
      "notes.no_match": "No matching notes",
      "notes.empty_line1": "No notes yet.",
      "notes.empty_line2": "Select text in any window and press your capture hotkey to save.",
      "notes.pin_head": "🎯 Next Action",
      "notes.pin_hint": "{open}/{limit} · Check to complete",
      "notes.uncheck_done": "Mark incomplete",
      "notes.mark_done": "Complete",
      "notes.why_prefix": "Why: {note}",
      "notes.done_at": "Completed {time}",
      "notes.demote": "→ Ideas",
      "notes.demote_title": "Move back to Ideas for the next Weekly Review",
      "notes.action_desc": "For urgent tasks you must start soon. Up to {limit} open items — finish or demote one when full. Not included in Weekly Review and no reminders. Press 4 when capturing, or promote an Idea during Weekly Review.",
      "notes.action_open_head": "🎯 Open",
      "notes.action_empty": "No open actions.",
      "notes.action_details": "Details & edit",
      "notes.action_done_head": "Completed ({count})",
      "notes.action_done_hint": "Uncheck to reopen (subject to queue limit)",
      "notes.note_edit_placeholder": "Reason for saving / remarks (optional)",
      "notes.sum_placeholder": "Write a one-line summary (Enter to save, Esc to cancel)",
      "notes.sum_clear_title": "Clear summary",
      "notes.sum_click_edit": "Click to edit summary",
      "notes.sum_edit_title": "Edit summary",
      "notes.rel_title": "Relevance to Current Focus",
      "notes.click_collapse": "Click to collapse",
      "notes.click_expand": "Click to expand",
      "notes.why_inline_placeholder": "Why did you save this? Enter to save, Esc to cancel",
      "notes.click_edit": "Click to edit",
      "notes.add_why": "+ Add a reason",
      "notes.unstar": "Remove star",
      "notes.star": "Star as important",
      "notes.confirm_delete": "Delete this note?",
      "notes.promote": "→ Next Action",
      "notes.promote_title": "Move to pinned Next Action queue",
      "notes.summary_btn": "Summary",
      "notes.summary_btn_title": "Write a manual summary",
      "notes.extra_planned": "Planned {week}{plan}",
      "notes.extra_done": "Done",
      "notes.extra_archived": "Discarded",
      "notes.extra_kn_cat": "Category: {cat}",
      "notes.extra_action_done": "Done{time}",
      "notes.extra_action_open": "Open",
      "notes.embed_running": "Computing semantic embeddings for existing notes ({done}/{total}). Showing current results; will refresh automatically…",
      "notes.embed_error": "Embedding backfill paused (saved {done}/{total} progress, will resume next time): {err}",

      // Settings
      "settings.title": "Settings",
      "settings.read_failed": "Failed to load settings: {err}",
      "settings.focus_title": "Current Focus",
      "settings.focus_desc": "Describe the task, project, or topic you are focusing on right now. Once set, you can sort notes by “Relevance to Focus” in real time.",
      "settings.focus_placeholder": "e.g. Building a Windows desktop tool with Rust and Tauri",
      "settings.focus_clear": "Clear",
      "settings.focus_saved": "Saved. Relevance sorting will use your updated focus immediately.",
      "settings.focus_cleared": "Current Focus cleared.",
      "settings.appearance_title": "Appearance",
      "settings.theme_auto": "Follow system",
      "settings.theme_mist": "Mist",
      "settings.theme_night": "Night",
      "settings.theme_celadon": "Celadon",
      "settings.theme_desc": "With “Follow system”, Windows light mode uses Mist and dark mode uses Night.",
      "settings.lang_title": "Language / 语言",
      "settings.lang_auto": "Follow system",
      "settings.lang_zh": "简体中文",
      "settings.lang_en": "English",
      "settings.lang_desc": "Changes the UI and AI output language immediately. Backup folder names stay unchanged for compatibility.",
      "settings.hk_capture_title": "Capture hotkey",
      "settings.hk_capture_desc": "Select text anywhere and press this hotkey to open the 4-category popup (Idea / Skill / Knowledge / Next Action). Press 1–4 to save, or Tab to add a reason first.",
      "settings.hk_hint": "Click the box above and press a new key combination. Esc to cancel.",
      "settings.hk_tip1": "Must include Ctrl, Alt, or Shift; the Win key is not supported.",
      "settings.hk_tip2": "Only globally registered conflicts can be detected here. If an app uses the shortcut locally (e.g. Ctrl+Shift+C in a browser), try another combo if it clashes.",
      "settings.hk_tip3": "Ctrl+Alt+Letter is recommended for the fewest conflicts.",
      "settings.hk_cancelled": "Cancelled.",
      "settings.hk_need_key": "Press a regular key to complete…",
      "settings.hk_changed": "Changed to {hk}, active immediately.",
      "settings.hk_press": "Press a key combination…",
      "settings.hk_search_title": "Search hotkey",
      "settings.hk_search_desc": "Select a task description in any input box (such as an AI chat) and press this hotkey to jump straight to Find Skills.",
      "settings.autostart_title": "Launch at startup",
      "settings.autostart_label": "Start automatically in the system tray when signing in to Windows",
      "settings.autostart_failed": "Failed to update: {err}",
      "settings.data_title": "Data location",
      "settings.data_desc1": "All notes are stored locally. For cloud sync, pick your Google Drive or OneDrive folder under Cloud backup below.",
      "settings.data_desc2": "If text capture fails, <code>capture.log</code> in the same folder logs each step (without captured text) to help diagnose issues.",

      // Cloud Backup
      "backup.title": "Cloud backup",
      "backup.dir_label": "Backing up to: ",
      "backup.last": "Last backup: {time}",
      "backup.never": "Not backed up yet.",
      "backup.last_err": "Last backup failed: {err}",
      "backup.not_set": "Not configured yet.",
      "backup.change_dir": "Change folder",
      "backup.choose_dir": "Choose backup folder",
      "backup.now": "Back up now",
      "backup.restore": "Restore from backup",
      "backup.restore_confirm": "Confirm restore",
      "backup.stop": "Stop backup",
      "backup.tip1": "To back up to Google Drive: install Google Drive for Desktop, sign in, and pick its synced folder (e.g. My Drive). OneDrive and similar sync clients work the same way.",
      "backup.tip2": "Backs up automatically once a day and after each Weekly Review. The folder and file names stay in Chinese for compatibility: <code>备份.json</code> (backup) holds all data, <code>历史/</code> (history) keeps the last 14 days, and <code>知识/</code> (knowledge) exports one readable Markdown file per category.",
      "backup.tip3": "On a new PC: install the app and your sync client, wait for sync to finish, select the same folder, and click “Restore from backup”.",
      "backup.picking": "Select a folder in the dialog…",
      "backup.running": "Backing up…",
      "backup.done": "Backed up {notes} notes and {categories} knowledge categories ({at}).",
      "backup.restore_hint": "Merges backup into this device: missing notes are added, and conflicts keep the newer version without deleting newer local edits.",
      "backup.restoring": "Restoring…",
      "backup.restored": "Restore complete: {inserted} added, {updated} updated, {skipped} unchanged.",

      // Find Skills
      "skills.title": "Find Skills",
      "skills.desc": "Describe what you are about to work on to find relevant skills from your collection, then copy selected ones for AI or yourself. You can also select a task description anywhere and press the search hotkey.",
      "skills.placeholder": "e.g. Build a Windows tray utility with global hotkeys and a local SQLite database",
      "skills.search_btn": "Search (Ctrl+Enter)",
      "skills.empty_query": "Describe your task first.",
      "skills.searching": "Searching… (First-time semantic search computes embeddings for all skills, which may take a moment.)",
      "skills.mode_semantic": "Semantic search ({provider})",
      "skills.mode_kw_no_embed": "Keyword search ({provider} does not support embeddings; matching by text and tags)",
      "skills.mode_kw_no_ai": "Keyword search (AI not configured; matching by text and tags)",
      "skills.no_hits1": "No matching skills found.",
      "skills.no_hits2": "Try different wording, or add more tags to your skills during Weekly Review.",
      "skills.match": "Match: {reasons}",
      "skills.match_sep": "; ",
      "skills.selected": "{count} selected",
      "skills.select_hint": "Select skills to copy",
      "skills.copy": "Copy selected skills",
      "skills.copied": "Copied — ready to paste to AI",
      "skills.copy_header": "Task I'm about to work on: {query}\n\nRelevant skills from my notebook:\n",
      "skills.copy_note": " (Note: {note})",

      // Weekly Review & Todos
      "weekday.0": "Sun",
      "weekday.1": "Mon",
      "weekday.2": "Tue",
      "weekday.3": "Wed",
      "weekday.4": "Thu",
      "weekday.5": "Fri",
      "weekday.6": "Sat",
      "review.title": "Weekly Review",
      "review.read_failed": "Failed to load review: {err}",
      "review.status_done": "This week's review is done. Next: {next}",
      "review.status_due": "It's time for your review ({period}) — let's wrap it up.",
      "review.status_upcoming": "Next scheduled review: {next}. You can also start early.",
      "review.target_week": "Planned ideas go into next week: <b>{week}</b> ({range})",
      "review.snooze": "Remind in 1 hour",
      "review.snoozed": "Got it — I'll remind you at {time}.",
      "review.no_ai_note": "AI is not configured (optional). Every step works manually; add an API key (Gemini / DeepSeek / OpenAI-compatible) in Settings for tag, category, and summary suggestions.",
      "review.tab_finish": "Finish",
      "review.step_empty": "No {cat} items left to review in this step.",
      "review.insp_desc": "Decide for each item: schedule for next week (soft plan, no reminders), promote to Next Action (pinned, max 5), keep for later, or discard.",
      "review.insp_prev_planned": "Unfinished from last plan: {week} {plan}",
      "review.insp_plan_placeholder": "Soft plan, e.g. Wed evening / Sat morning",
      "review.insp_plan_btn": "Plan for next week",
      "review.insp_promote_title": "Pin to Next Action at the top of the main window (not Next Week's Todos)",
      "review.insp_keep": "Keep",
      "review.insp_done": "Done",
      "review.insp_archive": "Discard",
      "review.skill_hint": "Add tags describing what tasks or topics each skill applies to (comma-separated). Find Skills uses these tags to surface the right notes.",
      "review.knowledge_hint": "Pick a category for each knowledge note. Cloud Backup exports one readable Markdown file per category.",
      "review.ai_suggest_tags": "Suggest tags with AI",
      "review.ai_suggest_cats": "Suggest categories with AI",
      "review.save_filled": "Save all filled",
      "review.existing_tags": "Existing tags:",
      "review.existing_cats": "Existing categories:",
      "review.tags_placeholder": "Tags, e.g. frontend, weekly report",
      "review.cat_placeholder": "Category, e.g. Databases",
      "review.fill_before_save": "Enter a value before saving.",
      "review.saved_count": "Saved {count} item(s).",
      "review.nothing_filled": "No filled items to save.",
      "review.ai_thinking": "{name} is thinking…",
      "review.ai_filled": "Filled {count} suggestion(s). Review and edit before saving (only empty fields were filled).",
      "review.ai_suggest_failed": "AI suggestion failed: {err}. You can still fill them manually.",
      "review.already_completed": "This review is already completed. You can edit the summary and save again.",
      "review.pending_left": "{count} item(s) still pending — they will carry over to the next review.",
      "review.handled_count": "Processed {count} item(s) this review",
      "review.summary_title": "Weekly summary",
      "review.summary_placeholder": "Jot down key takeaways from this week and plans for next week (optional)",
      "review.ai_summary": "Draft summary with AI",
      "review.finish_btn": "Complete review",
      "review.summary_not_empty": "Summary box is not empty. Clear it first to avoid overwriting your notes.",
      "review.ai_generating": "{name} is generating…",
      "review.ai_generated": "Generated — feel free to edit.",
      "review.ai_gen_failed": "Generation failed: {err}",
      "review.completed_ok": "Review completed.",
      "review.history_title": "Past reviews",
      "review.history_line": "{period} · Planned {planned}{promoted} · Skills {skills} · Knowledge {knowledge}",
      "review.history_promoted": " · Next Action {count}",
      "review.history_no_summary": "(No summary written)",

      // Next Week's Todos
      "todos.title": "Next Week's Todos",
      "todos.empty1": "No todos yet.",
      "todos.empty2": "Schedule ideas for next week during Weekly Review and they will appear here.",
      "todos.unspecified": "Unspecified",
      "todos.desc": "Soft plans for yourself with no reminders. Unfinished items reappear in your next Weekly Review.",
      "todos.next_week_suffix": " (Next Week)",
      "todos.plan_placeholder": "Plan note (optional)",

      // Review & AI Settings
      "review_settings.read_failed": "Failed to load review settings: {err}",
      "review_settings.schedule_title": "Weekly Review schedule",
      "review_settings.schedule_desc": "Shows a notification and opens Weekly Review on schedule. If your PC is off, it reminds you on the next boot.",
      "review_settings.schedule_saved": "Saved. Next: {next}",
      "ai.title": "AI assistant (optional)",
      "ai.provider_gemini": "Gemini (Google)",
      "ai.provider_deepseek": "DeepSeek",
      "ai.provider_openai": "Other OpenAI-compatible",
      "ai.status_active": "Active: <b>{name}</b>, model <code>{model}</code>. {embed}",
      "ai.embed_yes": "Semantic search enabled for Find Skills.",
      "ai.embed_no": "Keyword search used for Find Skills.",
      "ai.status_saved_other": "{name} has a saved key. Click “Test & use” to switch.",
      "ai.status_other_active": "Currently using {name}. Configure below to switch.",
      "ai.status_none": "Not configured. Everything works without AI; add a key for tag, category, summary, and semantic search features.",
      "ai.base_placeholder": "Base URL, e.g. https://api.openai.com/v1",
      "ai.key_saved": "Saved (leave blank to keep unchanged)",
      "ai.key_gemini": "Google AI Studio API key",
      "ai.key_deepseek": "DeepSeek API key (starts with sk-)",
      "ai.key_openai": "API key for this provider",
      "ai.model_placeholder": "Model",
      "ai.embed_placeholder": "Embedding model (optional)",
      "ai.test_save": "Test & save",
      "ai.test_use": "Test & use",
      "ai.clear_key": "Remove key",
      "ai.testing": "Testing connection…",
      "ai.saved_ok": "Connected and saved.",
      "ai.tip_gemini_1": "Create a key via “Get API key” at aistudio.google.com.",
      "ai.tip_gemini_2": "Defaults to <code>gemini-flash-latest</code>; switch to another Flash model listed in AI Studio if needed.",
      "ai.tip_gemini_3": "Supports semantic embeddings for Find Skills and Focus Relevance.",
      "ai.tip_deepseek_1": "Create a key under “API keys” at platform.deepseek.com (requires account credit).",
      "ai.tip_deepseek_2": "Defaults to <code>deepseek-chat</code>.",
      "ai.tip_deepseek_3": "DeepSeek has no embeddings API, so Find Skills uses keyword matching. Tag, category, and summary suggestions all work.",
      "ai.tip_openai_1": "Works with OpenAI-compatible APIs (e.g. OpenAI, OpenRouter, DashScope, Ollama).",
      "ai.tip_openai_2": "Enter the base URL up to <code>/v1</code> (without <code>/chat/completions</code>).",
      "ai.tip_openai_3": "Embedding model is optional; set it to enable semantic matching, otherwise keyword matching is used.",
      "ai.tip_privacy_1": "API keys are stored in Windows Credential Manager — never written to the database or backups.",
      "ai.tip_privacy_2": "When auto-summaries are on, long notes (over about 300 English characters or 100 Chinese characters) are sent to your AI provider in the background (source window titles are never sent). Turn it off to stop automatic requests.",
      "ai.tip_privacy_3": "AI suggestions, Find Skills, and “Relevance to Focus” sorting send the content, reasons, and tags of relevant notes to your AI provider (embeddings are cached locally). Skip AI setup if you prefer strictly local use.",
      "ai.auto_sum_label": "Auto-generate a one-line summary for long notes when capturing or editing",
      "ai.bf_running": "Generating summaries in batches: {done} / {total} ({enriched} generated)…",
      "ai.bf_error": "Stopped ({done} / {total}): {err}",
      "ai.bf_stopped": "Cancelled: {done} / {total} processed, {enriched} summaries generated.",
      "ai.bf_done": "Backfill complete: {enriched} summaries generated.",
      "ai.bf_eligible": "{eligible} older long note(s) have no summary yet (manually edited or cleared summaries are skipped).",
      "ai.bf_all_done": "All long notes already have summaries.",
      "ai.bf_stop": "Stop backfill",
      "ai.bf_stopping": "Stopping…",
      "ai.bf_start": "Backfill summaries for old notes",
      "ai.bf_start_n": "Backfill summaries ({count})",
    },
  };

  function normalize(v) {
    return PREFS.indexOf(v) >= 0 ? v : "auto";
  }

  function pref() {
    try {
      return normalize(localStorage.getItem(KEY));
    } catch (e) {
      return "auto";
    }
  }

  function detect() {
    var nav = (navigator.language || (navigator.languages && navigator.languages[0]) || "zh").toLowerCase();
    return nav.indexOf("zh") === 0 ? "zh" : "en";
  }

  function resolved(p) {
    return p === "auto" ? detect() : p;
  }

  function currentLang() {
    return resolved(pref());
  }

  function t(key, vars) {
    var l = currentLang();
    var s = (DICT[l] && DICT[l][key]) || DICT.zh[key] || key;
    if (vars) {
      Object.keys(vars).forEach(function (k) {
        s = s.split("{" + k + "}").join(String(vars[k] == null ? "" : vars[k]));
      });
    }
    return s;
  }

  function applyStatic() {
    var l = currentLang();
    document.documentElement.lang = l === "en" ? "en" : "zh-CN";
    var isCap = (document.body && document.body.classList.contains("cap")) || document.documentElement.dataset.page === "capture";
    document.title = t(isCap ? "app.capture_title" : "app.title");
    var nodes = document.querySelectorAll("[data-i18n]");
    for (var i = 0; i < nodes.length; i++) {
      nodes[i].textContent = t(nodes[i].getAttribute("data-i18n"));
    }
  }

  function notify() {
    applyStatic();
    for (var i = 0; i < listeners.length; i++) {
      try { listeners[i](currentLang(), pref()); } catch (e) {}
    }
  }

  function setLocal(v, silent) {
    var next = normalize(v);
    var prev = pref();
    try { localStorage.setItem(KEY, next); } catch (e) {}
    if (!silent || next !== prev) notify();
  }

  // 初始同步设置 <html lang>（在 <head> 阶段即可生效，避免样式抖动）
  document.documentElement.lang = currentLang() === "en" ? "en" : "zh-CN";
  document.addEventListener("DOMContentLoaded", applyStatic);
  window.addEventListener("storage", function (e) {
    if (e.key === KEY) notify();
  });

  // 启动后与后端设置对齐，并监听跨窗口语言切换事件
  function initTauriSync() {
    try {
      var core = window.__TAURI__ && window.__TAURI__.core;
      var ev = window.__TAURI__ && window.__TAURI__.event;
      if (core && core.invoke) {
        core.invoke("get_language").then(function (v) {
          var norm = normalize(v);
          if (norm !== pref()) setLocal(norm, false);
        }).catch(function () {});
      }
      if (ev && ev.listen) {
        ev.listen("language-changed", function (e) {
          var v = normalize(e.payload);
          if (v !== pref()) setLocal(v, false);
          else notify();
        });
      }
    } catch (e) {}
  }
  document.addEventListener("DOMContentLoaded", initTauriSync);

  window.t = t;
  window.synapseI18n = {
    get: pref,
    lang: currentLang,
    t: t,
    catLabel: function (cat) { return t("cat." + cat); },
    set: function (v) { setLocal(v, false); },
    applyStatic: applyStatic,
    onChange: function (fn) { listeners.push(fn); },
    _dict: DICT,
  };
})();
