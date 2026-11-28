; 安装 / 卸载前的处理。
;
; 问题：程序运行过之后，Windows 资源管理器（explorer.exe）会把主程序 exe 映射在内存里（读取图标等资源），
; 直到重启才释放。Tauri 安装器用 Restart Manager 检查“程序是否在运行”时会把资源管理器算进去，
; 又无权关闭它，于是提示“权限不足，无法关闭 / 正在运行”，导致无法卸载或升级。
;
; 解决：被映射的文件不能删除或覆盖，但可以改名。在检查之前先把旧 exe 改名挪开，检查就只会看到
; 真正在运行的本程序（已用 taskkill 结束）。挪开的旧文件能删就立即删，删不掉就登记为重启后删除。

!macro SYNAPSE_KILL_RUNNING
  nsExec::Exec 'taskkill /F /T /IM "${MAINBINARYNAME}.exe"'
  Pop $0
  nsExec::Exec 'taskkill /F /T /IM "synapse-notebook.exe"'
  Pop $0
  ; 给系统一点时间释放文件句柄
  Sleep 800
!macroend

!macro SYNAPSE_MOVE_EXE_ASIDE
  ; 清理以前留下的旧文件
  Delete /REBOOTOK "$INSTDIR\*.old"
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    System::Call 'kernel32::GetTickCount()i.R9'
    Rename "$INSTDIR\${MAINBINARYNAME}.exe" "$INSTDIR\${MAINBINARYNAME}.$R9.old"
    Delete /REBOOTOK "$INSTDIR\${MAINBINARYNAME}.$R9.old"
  ${EndIf}
  ; 删不掉的文件已登记为下次开机删除，不需要为此提示用户重启
  SetRebootFlag false
!macroend

; 覆盖 Tauri 自带的“程序是否在运行”检查。
; 自带检查用 Restart Manager 查“谁在使用这个 exe”，资源管理器读取图标后也会被算进去，
; 于是弹出“正在运行，点击确定以终止”，终止失败后中止卸载（任务管理器里其实看不到本程序）。
; 这里改为只按进程名结束本程序自身，不再管其他进程。
!macroundef CheckIfAppIsRunning
!macro CheckIfAppIsRunning executablePath productName
  !insertmacro SYNAPSE_KILL_RUNNING
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro SYNAPSE_KILL_RUNNING
  !insertmacro SYNAPSE_MOVE_EXE_ASIDE
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro SYNAPSE_KILL_RUNNING
  !insertmacro SYNAPSE_MOVE_EXE_ASIDE
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete /REBOOTOK "$INSTDIR\*.old"
  RMDir /REBOOTOK "$INSTDIR"
  SetRebootFlag false
!macroend
