Unicode true
Name "Flow SDK 0.1 development"
OutFile "../target/sdk/Flow-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\FlowSDK"
RequestExecutionLevel user
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
 SetOutPath "$INSTDIR"
 File /r "${STAGE}\*"
 WriteUninstaller "$INSTDIR\uninstall.exe"
 ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -File "$INSTDIR\path.ps1"' $0
 StrCmp $0 0 done
 MessageBox MB_OK "Flow installed. Add $INSTDIR\bin to your user PATH manually if local policies block PowerShell."
 done:
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlowSDK" "DisplayName" "Flow SDK"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlowSDK" "UninstallString" '"$INSTDIR\uninstall.exe"'
SectionEnd
Section "Uninstall"
 ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -File "$INSTDIR\path.ps1" -Remove'
 DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlowSDK"
 Delete "$INSTDIR\bin\flow.exe"
 Delete "$INSTDIR\bin\flowvm.exe"
 Delete "$INSTDIR\bin\flowpkg.exe"
 RMDir "$INSTDIR\bin"
 Delete "$INSTDIR\editor\flow-language-0.1.0.vsix"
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
 Delete "$INSTDIR\stdlib\demos\reverse.flow"
 Delete "$INSTDIR\stdlib\demos\squares.flow"
 Delete "$INSTDIR\stdlib\README.md"
 Delete "$INSTDIR\stdlib\demos\gauge.flow"
 Delete "$INSTDIR\stdlib\demos\statistics.flow"
 Delete "$INSTDIR\stdlib\demos\trajectory.flow"
 RMDir "$INSTDIR\stdlib\demos"
 RMDir "$INSTDIR\stdlib"
 Delete "$INSTDIR\examples\balance.flow"
 Delete "$INSTDIR\examples\factorial.flow"
 Delete "$INSTDIR\examples\functions.flow"
 Delete "$INSTDIR\examples\hello.flow"
 Delete "$INSTDIR\examples\repetition.flow"
 RMDir "$INSTDIR\examples"
 Delete "$INSTDIR\README.md"
 Delete "$INSTDIR\INSTALL.md"
 Delete "$INSTDIR\FLOW_SPEC.md"
 Delete "$INSTDIR\FLOWB.md"
 Delete "$INSTDIR\COLLECTIONS.md"
 Delete "$INSTDIR\PACKAGES.md"
 Delete "$INSTDIR\NATIVE.md"
 Delete "$INSTDIR\WASM.md"
 Delete "$INSTDIR\wasm-runner.html"
 Delete "$INSTDIR\FLOW_VISION.md"
 Delete "$INSTDIR\FLOW_CAPABILITIES.md"
 Delete "$INSTDIR\PROJECT_STATE.md"
 Delete "$INSTDIR\SHA256SUMS"
 Delete "$INSTDIR\path.ps1"
 Delete "$INSTDIR\uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd
