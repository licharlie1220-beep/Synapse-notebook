<div align="center">

<img src="src-tauri/icons/128x128.png" width="76" height="76" alt="Synapse 笔记" />

# Synapse 笔记

**Windows 轻量划词采集与个人知识流转工具**  
在任意窗口选中文字，一键按快捷键存入「灵感 / 技能 / 知识 / 下一个就办」，用每周回顾把碎片变成行动与资产。

**简体中文** · [English](README.en.md)

[![Release](https://img.shields.io/github/v/release/licharlie1220-beep/Synapse-notebook?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC&color=5f8f8b)](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20(x64)-0078D6?logo=windows)](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest)
[![Stack](https://img.shields.io/badge/Tauri%202-Rust%20%2B%20SQLite-24C8DB?logo=tauri)](src-tauri)
[![Languages](https://img.shields.io/badge/UI-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87%20%7C%20English-6b7280)](README.en.md)
[![License](https://img.shields.io/badge/License-AGPL--3.0--or--later-blue)](LICENSE)

[**⬇ 直接下载最新版安装包 (.exe)**](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest/download/Synapse-Notebook-setup.exe) · [安装说明](docs/INSTALL.md) · [Releases](https://github.com/licharlie1220-beep/Synapse-notebook/releases) · [参与贡献](CONTRIBUTING.md)

</div>

---

## 为什么做 Synapse 笔记？

平时逛网页、读文档、和 AI 对话时，经常遇到好想法、实用技巧和值得记住的知识。复制进传统笔记软件太重，直接收藏又再也不看。

Synapse 笔记把整个流程压缩成闭环：

```text
任意窗口划词 ──▶ Ctrl+Alt+Q 秒存四类 ──▶ 每周日集中回顾整理 ──▶ 做任务时一键「找技能」复用
```

- **本地优先**：全部数据存在本机 SQLite，无需注册账号，断网也能完整使用。
- **AI 完全可选**：不配 AI 也能用齐核心流程；配了 Gemini / DeepSeek / OpenAI 兼容服务后，自动解锁长文摘要、标签/分类建议、周小结和语义检索。
- **轻到无感**：纯 HTML/JS 前端 + Rust 后端，常驻系统托盘，内存与启动开销极低。

---

## 四个分类，各司其职

| 分类 | 快捷键 | 定位 | 后续流转 |
| :--- | :---: | :--- | :--- |
| 🟣 **灵感** | `1` | 闪过的点子、想试的工具、待验证的想法 | 每周回顾时决定：排进下周 / 升为就办 / 先留着 / 丢弃 |
| 🟢 **技能** | `2` | Prompt 技巧、工作流、命令、可复用的方法 | 回顾时打上适用场景标签，做任务时用「找技能」语义召回 |
| 🔵 **知识** | `3` | 概念、原理、长期参考资料 | 回顾时归入分类，云端备份自动按分类导出为 Markdown |
| 🟠 **下一个就办** | `4` | 必须尽快开动的紧要事 | 置顶在「全部」列表顶部（最多 5 项），勾选即完成，不做打扰提醒 |

---

## 核心特性

### ⚡ 极速划词采集与「为什么记它」
- 在任意窗口选中文字，按 `Ctrl + Alt + Q`（可自定义），鼠标旁立刻弹出四分类悬浮窗，按 `1`–`4` 直接保存，`Esc` 取消。
- 自动记录来源程序与窗口标题；按 `Tab` 可随手补一句「为什么记它」，再按 `Enter` 存入上次分类或 `Alt + 1~4` 指定分类。
- 托盘常驻、支持开机自启；关闭主窗口只隐藏到托盘，退出请用托盘菜单。

### 🎯 「下一个就办」与星标
- 强制上限 **5 项**未完成，防止待办清单无限膨胀；队列满时弹窗会直接提供「改存为灵感」。
- 灵感卡片与每周回顾均可一键「升为就办」，置顶区可随时「降为灵感」。
- 支持手动打星标与「★ 星标优先」排序，全部离线可用。

### 🗓️ 每周回顾与下周待办
- 默认每周日 `20:00` 弹出系统通知并打开回顾页（可在设置中修改时间，关机错过会在下次开机补提醒，也支持「1 小时后再提醒」）。
- 4 步引导完成整理：**灵感排期 → 技能打标 → 知识归类 → 写本周小结**（可由 AI 辅助生成草稿）。
- 已排期的灵感进入「下周待办」，排期只是写给自己的软计划（不发提醒），未完成的会在下次回顾时自动带回。

### 🔍 找技能 & 主攻方向相关度排序
- **找技能**：描述接下来要做的任务，按语义相似度（或关键词 + 标签）召回相关技能并说明匹配原因，勾选后一键复制给 AI 或自己参考。也可在任意输入框（如 AI 对话框）选中任务描述，按 `Ctrl + Alt + S` 直接检索。
- **主攻方向相关度排序**：在设置里写下「当前主攻方向」后，笔记列表可按**与主攻方向相关**实时排序（星标优先 → 相关度 → 时间）。向量按小批持久化缓存、后台渐进补算且支持断点续算；未配向量模型或断网时自动退回本地关键词打分。

### ✨ 可选 AI 助手（隐私透明）
- 支持 **Gemini（Google AI Studio）**、**DeepSeek**，以及任意 **OpenAI 兼容服务**（如阿里云百炼、OpenRouter、Ollama 等）。
- **长文一句话摘要**：开启「自动生成摘要」开关后，超过 100 字（英文约 300 字符）的新摘录会在后台异步生成摘要（不阻塞弹窗，**从不发送来源窗口标题或程序名**）；支持手动编辑/清除（不会被覆盖），也支持在设置页一键为旧笔记分批补生成（带进度条、随时中断）。
- AI 给出的标签、分类建议只填进输入框，由你确认后才保存。
- DeepSeek 没有向量接口，用 DeepSeek 时找技能和主攻方向排序走关键词匹配。
- API 密钥仅保存在 **Windows 凭据管理器**，绝不写入数据库文件，也不会进入备份。

### ☁️ 零配置云端备份
- 只需选择一个本地同步文件夹（如 **Google Drive 桌面版**、**OneDrive**、**坚果云**），程序每天及每次完成周回顾后自动写入，无需任何 OAuth 或云端 API 配置：
  - `Synapse 笔记/备份.json`：完整数据备份
  - `Synapse 笔记/历史/`：自动保留最近 14 天快照
  - `Synapse 笔记/知识/<分类>.md`：按分类生成可直接阅读的 Markdown 文档
- 换电脑时等同步完成，选择同一个文件夹点击「从备份恢复」，按较新版本智能合并，不覆盖本机较新内容。

### 🎨 三套主题与中英双语
- 内置 **雾霭（Mist）/ 夜航（Night）/ 青瓷（Celadon）** 三套主题，支持跟随 Windows 深浅色自动切换。
- 支持 **简体中文 / English / 跟随系统** 实时切换（无需重启），界面、托盘菜单、窗口标题、通知与 AI 输出语言自动同步。

---

## 快捷键一览

| 场景 | 快捷键 | 说明 |
| :--- | :--- | :--- |
| 全局采集 | `Ctrl + Alt + Q`（可改） | 采集当前选中的文字并弹出分类窗 |
| 全局找技能 | `Ctrl + Alt + S`（可改） | 用当前选中的任务描述直接检索技能 |
| 采集弹窗 | `1` / `2` / `3` / `4` | 直接保存为 灵感 / 技能 / 知识 / 下一个就办 |
| 采集弹窗 | `Tab` → `Enter` / `Alt+1~4` | 填写「为什么记它」并保存 |
| 采集弹窗 | `Esc` | 取消并关闭弹窗 |
| 找技能 / 主攻方向 | `Ctrl + Enter` | 执行检索 / 保存主攻方向 |

---

## 安装与升级

- **推荐方式**：[直接下载最新版安装包 `Synapse-Notebook-setup.exe`](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest/download/Synapse-Notebook-setup.exe)（永久指向最新正式版），或在 [Releases](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest) 下载带版本号的安装包。
- **系统要求**：Windows 10 / 11（64 位），安装到当前用户目录，**不需要管理员权限**；升级时直接覆盖安装，数据与设置自动保留。
- **数据位置**：`%APPDATA%\com.synapse.notebook\synapse.db`（SQLite），卸载时不会删除。
- 首次安装的浏览器与 SmartScreen 提示、卸载方式详见 [安装说明](docs/INSTALL.md)。
- 体验最新开发构建：前往仓库 **Actions → Build Windows installer → Artifacts** 下载。

<details>
<summary>维护者发布新版本流程</summary>

1. 更新 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json` 中的版本号，并新增 `docs/releases/vX.Y.Z.md`，合并到 `main`。
2. 在 **Actions → Release → Run workflow** 触发打包，自动创建草稿 Release。
3. 在 Releases 页面检查草稿并点击 **Publish release**（同时生成 `vX.Y.Z` 标签）。草稿中包含带版本号和固定名 `Synapse-Notebook-setup.exe` 两份安装包，请一并保留。

</details>

---

## 已知局限

- **取词机制**：通过模拟 `Ctrl+C` 并恢复剪贴板实现（失败时自动重试，仍失败则回退到 Windows UI Automation）：
  - 禁止复制的网页/PDF、以管理员权限运行的窗口、无文字层的扫描版 PDF 无法取字。
  - 恢复剪贴板仅保留纯文本与图片，富文本格式和文件复制列表会丢失；开启 `Win+V` 剪贴板历史时会留下记录。
  - 取词步骤日志位于 `%APPDATA%\com.synapse.notebook\capture.log`（不含正文），便于排查问题。
- **快捷键检测**：仅能检测被其他程序「全局」占用的热键，窗口内部自用快捷键需实际试用确认。
- **来源 URL**：暂不记录网页 URL（需浏览器扩展支持）。

---

## 开发与架构

环境要求：Rust（stable）、Node.js 22、Windows 上的 VS Build Tools 与 WebView2。

```bash
npm ci
npx tauri dev                  # 调试运行
npx tauri build                # 打包（产物在 src-tauri/target/release/bundle/nsis/）
cd src-tauri && cargo test --lib
```

前端采用零打包纯 HTML / CSS / JS（`ui/`），后端位于 `src-tauri/src/`：

| 模块 | 职责 |
| :--- | :--- |
| `db.rs` | SQLite 存储、数据迁移（`PRAGMA user_version = 5`）、备份导入导出 |
| `selection.rs` | Windows 划词采集（剪贴板模拟 + UI Automation 回退） |
| `lib.rs` | 系统托盘、全局快捷键、窗口管理、命令路由与后台摘要任务 |
| `i18n.rs` | 系统语言检测与中英双语偏好管理 |
| `schedule.rs` / `review.rs` | 每周回顾排程、提醒、待办与往期记录 |
| `ai.rs` | 可选 AI 客户端（Gemini / DeepSeek / OpenAI 兼容） |
| `search.rs` / `skills.rs` | 关键词与向量相似度打分、找技能、主攻方向相关度排序 |
| `backup.rs` | 同步文件夹备份、14 天快照轮转与分类 Markdown 导出 |

---

## 版本路线

- **0.1**：划词采集 + 本地 SQLite 存储 + 列表浏览与搜索
- **0.2**：每周回顾流程 + 下周待办 + 可选 Gemini 建议
- **0.3**：语义「找技能」+ 全局检索快捷键 + 零配置云端同步文件夹备份
- **0.4**：AI 服务三选一（Gemini / DeepSeek / OpenAI 兼容）+ 界面重设计
- **0.5**：「下一个就办」置顶队列 + 「为什么记它」+ 星标优先
- **0.6**：长文 AI 摘要与批量补生成 + 「当前主攻方向」相关度排序 + 三套视觉主题 + **中英双语系统（0.6.4）**

---

## 开源协议与商业授权

Synapse 笔记是自由开源软件，以 [GNU AGPL-3.0-or-later](LICENSE) 发布。Copyright (C) 2026 licharlie1220-beep。

- **任何人都可以免费使用**，个人和商业使用都可以，不需要申请或付费。
- 可以自由查看、修改源码，也可以再分发（包括收费分发）；但**修改后分发的版本必须同样以 AGPL-3.0 开源**，并保留原作者的版权声明。通过网络向他人提供修改版时，也要向这些用户提供对应源码。
- **想把本项目代码集成进闭源产品**，或需要 AGPL 以外的授权条款，请联系作者获取商业授权（在本仓库开 Issue 说明来意即可）。
- 安装包附带的第三方组件按各自的原许可证使用，声明见安装目录下的 `THIRD-PARTY-NOTICES.html`。
- 0.6.2 及更早的版本以 MIT 协议发布，已发布的版本仍适用 MIT；此后的版本适用 AGPL-3.0-or-later。

### 名称与图标

「Synapse 笔记」（英文名「Synapse Notebook」）这两个名称和应用图标代表本项目的官方版本，不随开源协议授权。修改后再分发的版本请换用其他名称和图标，避免让用户误以为是官方版本；如实说明「基于 Synapse 笔记修改」没有问题。

## 参与贡献

欢迎提 Issue 和 PR！提交 PR 前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)：首次贡献需要同意其中的贡献者授权条款。
