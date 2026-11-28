; 安装 / 卸载前先结束正在运行的 Synapse 笔记（包括它的 WebView2 子进程）。
; 程序关掉主窗口后仍在托盘运行，文件被占用时 Windows 会拒绝覆盖或删除。
; 两个名字都杀：编译产物叫 synapse-notebook.exe，安装后可能按产品名命名。

!macro SYNAPSE_KILL_RUNNING
  nsExec::Exec 'taskkill /F /T /IM "synapse-notebook.exe"'
  Pop $0
  nsExec::Exec 'taskkill /F /T /IM "Synapse 笔记.exe"'
  Pop $0
  ; 给系统一点时间释放文件句柄
  Sleep 800
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro SYNAPSE_KILL_RUNNING
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro SYNAPSE_KILL_RUNNING
!macroend
