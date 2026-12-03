# Synapse 笔记

Windows 托盘小工具：在任意窗口选中文字，按快捷键，一键存为「灵感 / 技能 / 知识 / 下一个就办」。

## 第一期功能

- 托盘常驻，可设置开机自启（关闭主窗口只是隐藏到托盘，退出请用托盘菜单）。
- 全局采集快捷键，默认 `Ctrl + Alt + Q`，可在「设置」里重新录制；被其他程序全局占用时会提示。
- 选中文字后按快捷键，鼠标旁弹出三个按钮，点击或按 `1/2/3` 保存，`Esc` 取消。自动记录来源程序和窗口标题。
- 笔记列表：按类别筛选、搜索、展开、编辑（可加备注、改类别）、删除。
- 数据保存在 `%APPDATA%\com.synapse.notebook\synapse.db`（SQLite）。

## 第二期功能（0.2）

- **每周回顾**：默认周日 20:00 弹出通知并打开回顾页（设置里可改）；电脑关着就在下次开机时补提醒，也可以“1 小时后再提醒”。
  1. 灵感：排进下周（自己写排期文字，不提醒）/ 先留着 / 丢弃；上周没完成的待办会再拿出来。
  2. 技能：标上能用在哪些任务或主题上。
  3. 知识：归到一个分类。
  4. 完成：查看本次处理结果，写（或让 AI 生成）本周小结。
- **下周待办**：按周列出已排期的灵感，可勾选完成、修改排期文字。
- **AI 助手（可选）**：可选 Gemini（Google AI Studio）、DeepSeek，或其他兼容 OpenAI 接口的服务（如阿里云百炼）。配置后，技能标签、知识分类、周小结会出现“AI 建议”按钮；建议只填进输入框，由你确认保存。密钥存在 Windows 凭据管理器。**不配置也能完整使用。**

## 第三期功能（0.3）

- **找技能**：描述接下来要做的任务，列出相关技能并说明匹配原因，勾选后一键复制给 AI。所选 AI 服务有向量模型时用语义检索（Gemini 用 `gemini-embedding-001`；OpenAI 兼容服务可填向量模型，如百炼 `text-embedding-v4`；向量算一次存本地，换服务后自动重算）。DeepSeek 没有向量接口，和未配置 AI 时一样用关键词和标签匹配。
- **检索快捷键**（默认 `Ctrl + Alt + S`，设置里可改）：在任何输入框（如 AI 对话框）选中任务描述，按下即检索。
- **云端备份**：选一个文件夹，程序每天、以及每次完成周回顾后把备份写进去。把它设在 Google Drive 桌面版（或 OneDrive、坚果云）的同步文件夹里，就由同步软件上传，**不需要 Google Cloud 配置或任何账号授权**。
  - `Synapse 笔记/备份.json`：全部数据；`历史/`：最近 14 天；`知识/<分类>.md`：每个知识分类一个可直接阅读的文档。
  - 换电脑：装好同步软件并同步完成后，选同一个文件夹，点“从备份恢复”（合并，较新的为准）。

## 0.5：下一个就办、记下原因、星标

- **下一个就办**：采集弹窗第 4 个分类。不进每周回顾，常驻主窗口顶部，勾选完成（记完成时间），最多 5 项未完成；满了时弹窗直接给“改存为灵感”。回顾和灵感卡片上可“升为就办”，置顶区可“降为灵感”。不做提醒。
- **为什么记它**：采集弹窗按 `Tab` 进输入框，`Enter` 存为上次用的分类，`Alt + 1~4` 指定分类；不按 `Tab` 时 `1~4` 照旧直接保存。存在原来的备注字段里，卡片上可随时补写。
- **星标**：手动标重要，列表可“星标优先”排序。全部离线可用。

## 安装

从 [Releases](https://github.com/licharlie1220-beep/Synapse-notebook/releases/latest) 下载 `Synapse-Notebook-x.y.z-setup.exe` 运行即可。浏览器和 SmartScreen 的提示、升级和卸载见 [安装说明](docs/INSTALL.md)。

想试最新的开发版：仓库 **Actions** → 最新一次成功的 “Build Windows installer” → 页面底部 **Artifacts**。

## 发布新版本（维护者）

1. 改 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 里的版本号，写好 `docs/releases/vX.Y.Z.md`，合并到 main。
2. 打开 **Actions → Release → Run workflow**。它会打包并创建一个**草稿** Release。
3. 在 Releases 页面检查草稿，点 **Publish release** 公开，同时生成 `vX.Y.Z` 标签。

## 已知局限

- 取词原理是模拟一次 `Ctrl+C` 再恢复剪贴板：
  - 禁止复制的网页/PDF、以管理员身份运行的窗口取不到字。
  - 原剪贴板只恢复纯文本或图片，富文本格式和复制的文件列表会丢失。
  - 开启了 Win+V 剪贴板历史时，这次复制会留在历史里。
  - 复制失败会自动重试一次；仍失败时改用 UI Automation 直接读取选中文字（浏览器、Word 等支持）。
  - 扫描版或图片型 PDF 没有文字层，任何方式都复制不出文字（以后可考虑接 Gemini 做 OCR）。
  - 每次取词的步骤记录在 `%APPDATA%\com.synapse.notebook\capture.log`，不含正文。
- 快捷键冲突只能检测“全局”占用；某个软件窗口内部自用的组合键检测不到。
- 不记录网页 URL（需要浏览器扩展，暂未做）。

## 开发

需要 Rust（stable）、Node.js 22、Windows 上的 VS Build Tools 和 WebView2。

```
npm ci
npx tauri dev      # 调试运行
npx tauri build    # 打包，产物在 src-tauri/target/release/bundle/nsis/
cd src-tauri && cargo test --lib
```

前端是不经打包的纯 HTML/JS（`ui/`），后端在 `src-tauri/src/`：

- `db.rs` 存储与迁移（`PRAGMA user_version`，v4 为加入 `action` 分类重建了 notes 表并新增 `starred`）。
- `selection.rs` Windows 取词。
- `lib.rs` 托盘、快捷键、窗口与命令。
- `schedule.rs` 回顾时间计算；`review.rs` 回顾、待办、提醒；`ai.rs` 可选的 AI 调用（Gemini / DeepSeek / OpenAI 兼容）。
- `search.rs` 检索打分；`skills.rs` 找技能；`backup.rs` 备份到文件夹与恢复。

## 路线

1. **第一期**：采集 + 本地存储 + 浏览。
2. **第二期**：每周回顾；灵感转为下周待办，排期为手写文字，不做提醒。
3. **第三期**：在工具内描述任务，用 Gemini 检索相关技能；全部内容通过同步文件夹备份到 Google Drive，知识分类归档。
4. **0.5**（当前）：下一个就办、记下原因、星标。
5. **0.6**（待 0.5 试用后决定）：长摘录的 AI 摘要、按“当前主攻方向”的相关度排序（用向量实时计算，不在入库时打分）。
