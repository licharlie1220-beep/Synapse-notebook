# Synapse 笔记

Windows 托盘小工具：在任意窗口选中文字，按快捷键，一键存为「灵感 / 技能 / 知识」。

## 第一期功能

- 托盘常驻，可设置开机自启（关闭主窗口只是隐藏到托盘，退出请用托盘菜单）。
- 全局采集快捷键，默认 `Ctrl + Alt + Q`，可在「设置」里重新录制；被其他程序全局占用时会提示。
- 选中文字后按快捷键，鼠标旁弹出三个按钮，点击或按 `1/2/3` 保存，`Esc` 取消。自动记录来源程序和窗口标题。
- 笔记列表：按类别筛选、搜索、展开、编辑（可加备注、改类别）、删除。
- 数据保存在 `%APPDATA%\com.synapse.notebook\synapse.db`（SQLite）。

## 安装

1. 打开仓库的 **Actions** → 最新一次成功的 “Build Windows installer” → 页面底部 **Artifacts** 下载 `synapse-notebook-windows-installer`。
2. 解压后运行 `Synapse 笔记_x.y.z_x64-setup.exe`。安装包未签名，Windows SmartScreen 会提示，点「更多信息」→「仍要运行」。
3. 安装到当前用户目录，不需要管理员权限。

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

- `db.rs` 存储与迁移；字段已为第二期（周回顾、排期）和第三期（技能检索向量、Drive 同步）预留。
- `selection.rs` Windows 取词。
- `lib.rs` 托盘、快捷键、窗口与命令。

## 路线

1. **第一期**（当前）：采集 + 本地存储 + 浏览。
2. **第二期**：每周回顾；灵感转为下周待办，排期为手写文字，不做提醒。
3. **第三期**：在工具内描述任务，用 Gemini 检索相关技能；全部内容备份到 Google Drive，知识分类归档。Drive 需要单独的 OAuth 授权（Gemini API 密钥不能访问 Drive）。
