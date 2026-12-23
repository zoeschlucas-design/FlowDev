Unicode true
!include "WinMessages.nsh"

!define FLOW_VERSION "1.0.0"
!define FLOW_PROGID_SOURCE "Flow.SourceFile"
!define FLOW_PROGID_BYTECODE "Flow.BytecodeFile"
!define FLOW_CAPABILITIES "Software\Flow\Capabilities"
!define FLOW_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flow"
!define FLOW_LEGACY_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlowSDK"

Name "Flow SDK ${FLOW_VERSION}"
OutFile "../target/sdk/Flow-${FLOW_VERSION}-Setup.exe"
Icon "icons\flow-app.ico"
UninstallIcon "icons\flow-app.ico"
InstallDir "$LOCALAPPDATA\Programs\FlowSDK"
InstallDirRegKey HKCU "Software\Flow" "InstallDir"
RequestExecutionLevel user

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Flow SDK"
  SetOutPath "$INSTDIR"
  File /r "${STAGE}\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Record install metadata for upgrades.
  WriteRegStr HKCU "Software\Flow" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Flow" "Version" "${FLOW_VERSION}"

  ; Clean up legacy pre-1.0 uninstall entry on upgrade.
  DeleteRegKey HKCU "${FLOW_LEGACY_UNINSTALL_KEY}"

  ; Register dedicated ProgID: Flow.SourceFile (.flow)
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}" "" "Flow Source File"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}" "FriendlyTypeName" "Flow Source File"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\DefaultIcon" "" "$INSTDIR\icons\flow-source.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\open" "" "Open"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\open" "Icon" "$INSTDIR\icons\flow-source.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\open\command" "" '"$INSTDIR\bin\flow-action.cmd" open "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.run" "" "Run with Flow"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.run" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.run\command" "" '"$INSTDIR\bin\flow-action.cmd" run "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.check" "" "Check with Flow"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.check" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.check\command" "" '"$INSTDIR\bin\flow-action.cmd" check "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.compile" "" "Compile to Flow Bytecode (.flowb)"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.compile" "Icon" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_SOURCE}\shell\flow.compile\command" "" '"$INSTDIR\bin\flow-action.cmd" compile "%1"'

  ; Register dedicated ProgID: Flow.BytecodeFile (.flowb)
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}" "" "Flow Bytecode File"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}" "FriendlyTypeName" "Flow Bytecode File"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\DefaultIcon" "" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\open" "" "Run with Flow VM"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\open" "Icon" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\open\command" "" '"$INSTDIR\bin\flow-action.cmd" vm-run "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.run" "" "Run with Flow VM"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.run" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.run\command" "" '"$INSTDIR\bin\flow-action.cmd" vm-run "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.check" "" "Verify Flow Bytecode"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.check" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.check\command" "" '"$INSTDIR\bin\flow-action.cmd" vm-check "%1"'
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.disassemble" "" "Disassemble Flow Bytecode"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.disassemble" "Icon" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}\shell\flow.disassemble\command" "" '"$INSTDIR\bin\flow-action.cmd" disassemble "%1"'

  ; Register OpenWithProgids and respect any existing default handler.
  ; Windows 10/11 default app choices are never overwritten or deleted.
  WriteRegStr HKCU "Software\Classes\.flow\OpenWithProgids" "${FLOW_PROGID_SOURCE}" ""
  ClearErrors
  ReadRegStr $0 HKCU "Software\Classes\.flow" ""
  StrCmp $0 "" 0 skip_flow_default
  WriteRegStr HKCU "Software\Classes\.flow" "" "${FLOW_PROGID_SOURCE}"
  skip_flow_default:

  WriteRegStr HKCU "Software\Classes\.flowb\OpenWithProgids" "${FLOW_PROGID_BYTECODE}" ""
  ClearErrors
  ReadRegStr $0 HKCU "Software\Classes\.flowb" ""
  StrCmp $0 "" 0 skip_flowb_default
  WriteRegStr HKCU "Software\Classes\.flowb" "" "${FLOW_PROGID_BYTECODE}"
  skip_flowb_default:

  ; Register Windows 10/11 Default Apps Capabilities and RegisteredApplications.
  WriteRegStr HKCU "${FLOW_CAPABILITIES}" "ApplicationName" "Flow SDK"
  WriteRegStr HKCU "${FLOW_CAPABILITIES}" "ApplicationDescription" "Flow programming language compiler, virtual machine, and developer tools."
  WriteRegStr HKCU "${FLOW_CAPABILITIES}\FileAssociations" ".flow" "${FLOW_PROGID_SOURCE}"
  WriteRegStr HKCU "${FLOW_CAPABILITIES}\FileAssociations" ".flowb" "${FLOW_PROGID_BYTECODE}"
  WriteRegStr HKCU "Software\RegisteredApplications" "Flow" "${FLOW_CAPABILITIES}"

  ; Register SystemFileAssociations context menu verbs so Flow actions remain
  ; available even when the user keeps another editor as default for .flow/.flowb.
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.run" "" "Run with Flow"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.run" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.run\command" "" '"$INSTDIR\bin\flow-action.cmd" run "%1"'
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.check" "" "Check with Flow"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.check" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.check\command" "" '"$INSTDIR\bin\flow-action.cmd" check "%1"'
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.compile" "" "Compile to Flow Bytecode (.flowb)"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.compile" "Icon" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.compile\command" "" '"$INSTDIR\bin\flow-action.cmd" compile "%1"'

  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.run" "" "Run with Flow VM"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.run" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.run\command" "" '"$INSTDIR\bin\flow-action.cmd" vm-run "%1"'
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.check" "" "Verify Flow Bytecode"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.check" "Icon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.check\command" "" '"$INSTDIR\bin\flow-action.cmd" vm-check "%1"'
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.disassemble" "" "Disassemble Flow Bytecode"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.disassemble" "Icon" "$INSTDIR\icons\flow-bytecode.ico,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.disassemble\command" "" '"$INSTDIR\bin\flow-action.cmd" disassemble "%1"'

  ; Register bin directory in user PATH without duplicates.
  ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1"' $0
  StrCmp $0 0 path_done
  IfSilent path_done
  MessageBox MB_OK "Flow installed. Add $INSTDIR\bin to your user PATH manually if local policies block PowerShell."
  path_done:

  ; Register Add/Remove Programs metadata.
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "DisplayName" "Flow SDK ${FLOW_VERSION}"
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "DisplayVersion" "${FLOW_VERSION}"
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "Publisher" "Lucas John Zoesch"
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\icons\flow-app.ico,0"
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${FLOW_UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${FLOW_UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${FLOW_UNINSTALL_KEY}" "NoRepair" 1

  ; Notify Explorer of association changes and broadcast Environment update.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
SectionEnd

Section "Uninstall"
  ; Remove bin directory from user PATH.
  ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" -Remove'

  ; Remove only Flow-owned ProgIDs, OpenWithProgids values, Capabilities, and verbs.
  DeleteRegKey HKCU "Software\Classes\${FLOW_PROGID_SOURCE}"
  DeleteRegKey HKCU "Software\Classes\${FLOW_PROGID_BYTECODE}"

  DeleteRegValue HKCU "Software\Classes\.flow\OpenWithProgids" "${FLOW_PROGID_SOURCE}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.flow\OpenWithProgids"
  ClearErrors
  ReadRegStr $0 HKCU "Software\Classes\.flow" ""
  StrCmp $0 "${FLOW_PROGID_SOURCE}" 0 keep_flow_default
  DeleteRegValue HKCU "Software\Classes\.flow" ""
  keep_flow_default:
  DeleteRegKey /ifempty HKCU "Software\Classes\.flow"

  DeleteRegValue HKCU "Software\Classes\.flowb\OpenWithProgids" "${FLOW_PROGID_BYTECODE}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.flowb\OpenWithProgids"
  ClearErrors
  ReadRegStr $0 HKCU "Software\Classes\.flowb" ""
  StrCmp $0 "${FLOW_PROGID_BYTECODE}" 0 keep_flowb_default
  DeleteRegValue HKCU "Software\Classes\.flowb" ""
  keep_flowb_default:
  DeleteRegKey /ifempty HKCU "Software\Classes\.flowb"

  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.run"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.check"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flow\shell\flow.compile"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.flow\shell"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.flow"

  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.run"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.check"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flowb\shell\flow.disassemble"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.flowb\shell"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.flowb"

  DeleteRegValue HKCU "Software\RegisteredApplications" "Flow"
  DeleteRegKey HKCU "Software\Flow"
  DeleteRegKey HKCU "${FLOW_UNINSTALL_KEY}"
  DeleteRegKey HKCU "${FLOW_LEGACY_UNINSTALL_KEY}"

  ; Remove installed Flow SDK files while preserving any user-created files.
  Delete "$INSTDIR\bin\flow.exe"
  Delete "$INSTDIR\bin\flowvm.exe"
  Delete "$INSTDIR\bin\flowpkg.exe"
  Delete "$INSTDIR\bin\flow-action.cmd"
  RMDir "$INSTDIR\bin"

  Delete "$INSTDIR\icons\flow-app.ico"
  Delete "$INSTDIR\icons\flow-source.ico"
  Delete "$INSTDIR\icons\flow-bytecode.ico"
  RMDir "$INSTDIR\icons"

  Delete "$INSTDIR\editor\flow-language-1.0.0.vsix"
  Delete "$INSTDIR\editor\server.js"
  Delete "$INSTDIR\editor\ThirdPartyNotices.txt"
  Delete "$INSTDIR\editor\fsv.tsv"
  Delete "$INSTDIR\editor\README.md"
  RMDir "$INSTDIR\editor"

  Delete "$INSTDIR\tools\select-version.flow"
  RMDir "$INSTDIR\tools"

  Delete "$INSTDIR\stdlib\FlowCore.flow"
  Delete "$INSTDIR\stdlib\FlowMath.flow"
  Delete "$INSTDIR\stdlib\FlowPhysics.flow"
  Delete "$INSTDIR\stdlib\FlowSequence.flowtemplate"
  Delete "$INSTDIR\stdlib\README.md"
  Delete "$INSTDIR\stdlib\demos\reverse.flow"
  Delete "$INSTDIR\stdlib\demos\squares.flow"
  Delete "$INSTDIR\stdlib\demos\gauge.flow"
  Delete "$INSTDIR\stdlib\demos\statistics.flow"
  Delete "$INSTDIR\stdlib\demos\trajectory.flow"
  RMDir "$INSTDIR\stdlib\demos"
  Delete "$INSTDIR\stdlib\tasks\invoice.flowtasks"
  Delete "$INSTDIR\stdlib\tasks\labor.flow"
  Delete "$INSTDIR\stdlib\tasks\parts.flow"
  Delete "$INSTDIR\stdlib\tasks\total.flow"
  Delete "$INSTDIR\stdlib\tasks\report.flowtasks"
  Delete "$INSTDIR\stdlib\tasks\report.flow"
  Delete "$INSTDIR\stdlib\tasks\readings.txt"
  RMDir "$INSTDIR\stdlib\tasks"
  RMDir "$INSTDIR\stdlib"

  Delete "$INSTDIR\examples\balance.flow"
  Delete "$INSTDIR\examples\factorial.flow"
  Delete "$INSTDIR\examples\functions.flow"
  Delete "$INSTDIR\examples\hello.flow"
  Delete "$INSTDIR\examples\repetition.flow"
  RMDir "$INSTDIR\examples"

  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\INSTALL.md"
  Delete "$INSTDIR\FLOW_SPEC.md"
  Delete "$INSTDIR\FLOWB.md"
  Delete "$INSTDIR\COLLECTIONS.md"
  Delete "$INSTDIR\PACKAGES.md"
  Delete "$INSTDIR\NATIVE.md"
  Delete "$INSTDIR\TARGETS.md"
  Delete "$INSTDIR\FFI_AND_MEMORY.md"
  Delete "$INSTDIR\WASM.md"
  Delete "$INSTDIR\SELF_HOSTING.md"
  Delete "$INSTDIR\wasm-runner.html"
  Delete "$INSTDIR\FLOW_VISION.md"
  Delete "$INSTDIR\FLOW_CAPABILITIES.md"
  Delete "$INSTDIR\PROJECT_STATE.md"
  Delete "$INSTDIR\SHA256SUMS"
  Delete "$INSTDIR\SHA256SUMS.sig"
  Delete "$INSTDIR\path.ps1"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; Notify Explorer of association removal and broadcast Environment update.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
SectionEnd
