; Native current-user installation. Updater invocations use /S and /D=<installation directory>.
Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "Sections.nsh"
!include "FileFunc.nsh"

Name "Momark"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\momark"
InstallDirRegKey HKCU "Software\Momark\momark" "InstallDir"
Icon "${SOURCE}\momark.ico"
UninstallIcon "${SOURCE}\momark.ico"
VIProductVersion "${VIVERSION}"
VIAddVersionKey /LANG=1033 "ProductName" "Momark"
VIAddVersionKey /LANG=1033 "FileDescription" "Momark installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Momark Contributors"
!ifdef SIGN_SCRIPT
  !uninstfinalize 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "${SIGN_SCRIPT}" -FilePath "%1"' = 0
!endif
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${SOURCE}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\momark.exe"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

; The default-on section that associates .md and .markdown with Momark, and the optional section
; that lists Momark under the remaining supported file types.
LangString MarkdownSection ${LANG_ENGLISH} "Associate Markdown files (.md, .markdown)"
LangString MarkdownSection ${LANG_SIMPCHINESE} "关联 Markdown 文件 (.md, .markdown)"
LangString MarkdownText ${LANG_ENGLISH} "Sets Momark as the default program for .md and .markdown files and shows the Markdown document icon."
LangString MarkdownText ${LANG_SIMPCHINESE} "将 Momark 设为 .md 和 .markdown 文件的默认打开程序并显示 Markdown 文档图标。"
LangString FileTypesSection ${LANG_ENGLISH} "Associate other file types"
LangString FileTypesSection ${LANG_SIMPCHINESE} "关联其他文件类型"
LangString FileTypesText ${LANG_ENGLISH} "Lists Momark among the programs for other source and text files. A type opened with Momark by default then shows its own document icon. Windows may ask once which program to use for these files."
LangString FileTypesText ${LANG_SIMPCHINESE} "把 Momark 列为其他源代码和文本文件的可选程序。设为默认程序的类型会显示各自的文档图标。Windows 可能会询问一次用哪个程序打开这些文件。"

; Explorer context menu labels, in the installer's language.
LangString OpenFileVerb ${LANG_ENGLISH} "Open with Momark"
LangString OpenFileVerb ${LANG_SIMPCHINESE} "通过 Momark 打开"
LangString OpenFolderVerb ${LANG_ENGLISH} "Open in Momark"
LangString OpenFolderVerb ${LANG_SIMPCHINESE} "在 Momark 中打开"

; Types momark can open, listed under Applications\momark.exe\SupportedTypes: momark appears in
; "Open with" > "Choose another app" for them. Nothing is written under the types themselves unless
; the optional file types section is selected, so Windows keeps their default program and icon and
; does not ask which program to use; scripts still run on double-click. Keep this list the same as
; FileTypes in installer.wxs.
; Registry keys ignore case; upper case gives the "JSON File" name the shell shows for a type.
; The second argument names the type's document icon in the icons folder (release/windows/icons).
!macro ForEachFileType Action
  !insertmacro ${Action} ASTRO markup
  !insertmacro ${Action} BASH script
  !insertmacro ${Action} C c
  !insertmacro ${Action} CC c
  !insertmacro ${Action} CFG config
  !insertmacro ${Action} CJS javascript
  !insertmacro ${Action} CLJ code
  !insertmacro ${Action} CONF config
  !insertmacro ${Action} CPP c
  !insertmacro ${Action} CS code
  !insertmacro ${Action} CSS style
  !insertmacro ${Action} CSV table
  !insertmacro ${Action} CXX c
  !insertmacro ${Action} DART code
  !insertmacro ${Action} ENV config
  !insertmacro ${Action} ERL code
  !insertmacro ${Action} EX code
  !insertmacro ${Action} EXS code
  !insertmacro ${Action} FISH script
  !insertmacro ${Action} FS code
  !insertmacro ${Action} GO go
  !insertmacro ${Action} GQL code
  !insertmacro ${Action} GRADLE code
  !insertmacro ${Action} GRAPHQL code
  !insertmacro ${Action} H c
  !insertmacro ${Action} HH c
  !insertmacro ${Action} HPP c
  !insertmacro ${Action} HS code
  !insertmacro ${Action} HTM markup
  !insertmacro ${Action} HTML markup
  !insertmacro ${Action} INI config
  !insertmacro ${Action} JAVA code
  !insertmacro ${Action} JS javascript
  !insertmacro ${Action} JSON json
  !insertmacro ${Action} JSON5 json
  !insertmacro ${Action} JSONC json
  !insertmacro ${Action} JSX javascript
  !insertmacro ${Action} KT code
  !insertmacro ${Action} KTS code
  !insertmacro ${Action} LESS style
  !insertmacro ${Action} LOG text
  !insertmacro ${Action} LUA code
  !insertmacro ${Action} M code
  !insertmacro ${Action} MARKDOWN markdown
  !insertmacro ${Action} MD markdown
  !insertmacro ${Action} MJS javascript
  !insertmacro ${Action} MM code
  !insertmacro ${Action} PHP code
  !insertmacro ${Action} PL code
  !insertmacro ${Action} PROTO code
  !insertmacro ${Action} PS1 script
  !insertmacro ${Action} PSM1 script
  !insertmacro ${Action} PY python
  !insertmacro ${Action} PYI python
  !insertmacro ${Action} R code
  !insertmacro ${Action} RB code
  !insertmacro ${Action} RS rust
  !insertmacro ${Action} SASS style
  !insertmacro ${Action} SCALA code
  !insertmacro ${Action} SCSS style
  !insertmacro ${Action} SH script
  !insertmacro ${Action} SQL code
  !insertmacro ${Action} SVELTE markup
  !insertmacro ${Action} SWIFT code
  !insertmacro ${Action} TF code
  !insertmacro ${Action} TOML config
  !insertmacro ${Action} TS typescript
  !insertmacro ${Action} TSV table
  !insertmacro ${Action} TSX typescript
  !insertmacro ${Action} TXT text
  !insertmacro ${Action} VUE markup
  !insertmacro ${Action} XML markup
  !insertmacro ${Action} YAML config
  !insertmacro ${Action} YML config
  !insertmacro ${Action} ZIG code
  !insertmacro ${Action} ZSH script
!macroend

; Types earlier versions registered: unregistered on install and uninstall, so upgrading also repairs
; them. Installing over an older version leaves its registry entries for types no longer listed.
!macro ForEachRetiredFileType Action
  !insertmacro ${Action} BAT file
  !insertmacro ${Action} CMD file
!macroend

; Markdown extensions associated by default (controlled by SEC_MARKDOWN).
!macro ForEachMarkdownType Action
  !insertmacro ${Action} MARKDOWN markdown
  !insertmacro ${Action} MD markdown
!macroend

; The momark.<type> ProgID is not listed under any non-Markdown type by default. Earlier versions
; listed it in the type's OpenWithProgids, and a user who then chose momark as the default program
; has a choice that names this ProgID; keeping it keeps that choice working.
; The verb under SystemFileAssociations adds "Open with Momark" to the type's context menu without
; changing its default program. Windows 11 shows it under "Show more options".
; The ProgID carries the type's own document icon. Explorer shows it for a type whose chosen program
; is this ProgID; a choice made through "Open with" names momark.exe instead and shows its icon.
!macro RegisterFileType Type Icon
  WriteRegStr HKCU "Software\Classes\Applications\momark.exe\SupportedTypes" ".${Type}" ""
  WriteRegStr HKCU "Software\Classes\momark.${Type}" "" "${Type} File"
  WriteRegStr HKCU "Software\Classes\momark.${Type}\DefaultIcon" "" "$INSTDIR\icons\${Icon}.ico,0"
  WriteRegStr HKCU "Software\Classes\momark.${Type}\shell\open\command" "" '"$INSTDIR\momark.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${Type}\shell\momark" "" "$(OpenFileVerb)"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${Type}\shell\momark" "Icon" "$INSTDIR\momark.exe,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${Type}\shell\momark\command" "" '"$INSTDIR\momark.exe" "%1"'
!macroend

; Removes the entry earlier versions added to the type's OpenWithProgids. A new handler listed there
; makes Windows ask which program to use the next time such a file is opened.
!macro UnlistFileType Type Icon
  DeleteRegValue HKCU "Software\Classes\.${Type}\OpenWithProgids" "momark.${Type}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${Type}\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${Type}"
!macroend

; Lists the ProgID under the type, on the user's request (the optional "file types" section). The
; type's default program is not changed; choosing momark for it then shows the type's document icon.
!macro ListFileType Type Icon
  WriteRegStr HKCU "Software\Classes\.${Type}\OpenWithProgids" "momark.${Type}" ""
!macroend

; Lists only non-Markdown types under SEC_FILE_TYPES so SEC_MARKDOWN controls .md and .markdown.
!macro ListOtherFileType Type Icon
  !if "${Type}" != "MD"
    !if "${Type}" != "MARKDOWN"
      !insertmacro ListFileType ${Type} ${Icon}
    !endif
  !endif
!macroend

; Sets Momark's ProgID as the default handler and lists it under OpenWithProgids for Markdown files.
!macro AssociateMarkdownType Type Icon
  WriteRegStr HKCU "Software\Classes\.${Type}" "" "momark.${Type}"
  WriteRegStr HKCU "Software\Classes\.${Type}\OpenWithProgids" "momark.${Type}" ""
!macroend

; Removes Momark's default handler (only if it still points to momark.<Type>) and cleans up
; OpenWithProgids and Explorer's FileExts candidate cache.
!macro UnassociateMarkdownType Type Icon
  !define /redef UNASSOC ${__COUNTER__}
  ClearErrors
  ReadRegStr $0 HKCU "Software\Classes\.${Type}" ""
  IfErrors unassoc_default_done_${UNASSOC}
  StrCmp $0 "momark.${Type}" 0 unassoc_default_done_${UNASSOC}
  DeleteRegValue HKCU "Software\Classes\.${Type}" ""
  unassoc_default_done_${UNASSOC}:
  ClearErrors
  !insertmacro UnlistFileType ${Type} ${Icon}
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.${Type}\OpenWithProgids" "momark.${Type}"
  ClearErrors
!macroend

; Registers App Paths so `momark` can be launched from Win+R.
!macro RegisterAppPath
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\momark.exe" "" "$INSTDIR\momark.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\momark.exe" "Path" "$INSTDIR"
!macroend

!macro UnregisterFileType Type Icon
  !insertmacro UnlistFileType ${Type} ${Icon}
  DeleteRegKey HKCU "Software\Classes\momark.${Type}"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.${Type}\shell\momark"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.${Type}\shell"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.${Type}"
!macroend

; "Open in Momark" on a folder and on the empty space inside one (also the desktop); %V is that folder.
!macro RegisterFolderVerb Key
  WriteRegStr HKCU "Software\Classes\${Key}\shell\momark" "" "$(OpenFolderVerb)"
  WriteRegStr HKCU "Software\Classes\${Key}\shell\momark" "Icon" "$INSTDIR\momark.exe,0"
  WriteRegStr HKCU "Software\Classes\${Key}\shell\momark\command" "" '"$INSTDIR\momark.exe" "%V"'
!macroend

!macro UnregisterFolderVerb Key
  DeleteRegKey HKCU "Software\Classes\${Key}\shell\momark"
!macroend

; The momark: URL scheme: momark://file/<absolute path>[:line[:column]] opens a file or folder in momark,
; which receives the whole link as its argument.
!macro RegisterUrlScheme
  WriteRegStr HKCU "Software\Classes\momark" "" "URL:Momark"
  WriteRegStr HKCU "Software\Classes\momark" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\momark\DefaultIcon" "" "$INSTDIR\momark.exe,0"
  WriteRegStr HKCU "Software\Classes\momark\shell\open\command" "" '"$INSTDIR\momark.exe" "%1"'
!macroend

; SHCNE_ASSOCCHANGED: the shell refreshes its icons and "Open with" lists.
!macro NotifyAssociationsChanged
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; Adds the command-line launchers to the user's Path or removes them. A failure leaves momark usable.
!macro UpdateUserPath ACTION
  InitPluginsDir
  File "/oname=$PLUGINSDIR\path.ps1" "${SOURCE}\path.ps1"
  nsExec::Exec 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\path.ps1" -Action ${ACTION} -Directory "$INSTDIR\bin"'
  Pop $0
!macroend

!macro DeleteRetrying NAME
  !define /redef RETRY ${__COUNTER__}
  StrCpy $1 0
  retry_delete_${RETRY}:
    Delete "$INSTDIR\${NAME}"
    IfFileExists "$INSTDIR\${NAME}" 0 retry_deleted_${RETRY}
    IntOp $1 $1 + 1
    IntCmp $1 20 retry_deleted_${RETRY}
    Sleep 250
    Goto retry_delete_${RETRY}
  retry_deleted_${RETRY}:
!macroend

Section "Momark" SEC_MAIN
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${SOURCE}\momark.exe"
  File "${SOURCE}\momark-cli.exe"
  File "${SOURCE}\momark.ico"
  File "${SOURCE}\LICENSE"
  File "${SOURCE}\LICENSE-APACHE"
  File "${SOURCE}\NOTICE.md"
  File "${SOURCE}\nsis\momark-installation"
  SetOutPath "$INSTDIR\bin"
  File "${SOURCE}\bin\momark"
  File "${SOURCE}\bin\momark.cmd"
  SetOutPath "$INSTDIR\icons"
  File "${SOURCE}\icons\*.ico"
  SetOutPath "$INSTDIR"
  !insertmacro UpdateUserPath "Add"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Momark\momark" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "DisplayName" "Momark"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "Publisher" "Momark"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "DisplayIcon" "$INSTDIR\momark.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "QuietUninstallString" '$\"$INSTDIR\uninstall.exe$\" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark" "NoRepair" 1
  ; The Start menu shows a shortcut's file name, and creating Momark.lnk over an existing momark.lnk
  ; keeps the existing file name, so any shortcut of that name is removed first.
  Delete "$SMPROGRAMS\momark.lnk"
  CreateShortcut "$SMPROGRAMS\Momark.lnk" "$INSTDIR\momark.exe" "" "$INSTDIR\momark.ico"
  WriteRegStr HKCU "Software\Classes\Applications\momark.exe" "FriendlyAppName" "Momark"
  WriteRegStr HKCU "Software\Classes\Applications\momark.exe\DefaultIcon" "" "$INSTDIR\momark.exe,0"
  WriteRegStr HKCU "Software\Classes\Applications\momark.exe\shell\open\command" "" '"$INSTDIR\momark.exe" "%1"'
  !insertmacro ForEachRetiredFileType UnregisterFileType
  !insertmacro ForEachMarkdownType UnassociateMarkdownType
  !insertmacro ForEachFileType UnlistFileType
  !insertmacro ForEachFileType RegisterFileType
  !insertmacro RegisterFolderVerb "Directory"
  !insertmacro RegisterFolderVerb "Directory\Background"
  !insertmacro RegisterUrlScheme
  !insertmacro RegisterAppPath
  ; The optional sections below record the choices again when selected.
  WriteRegDWORD HKCU "Software\Momark\momark" "Markdown" 0
  DeleteRegValue HKCU "Software\Momark\momark" "FileTypes"
  !insertmacro NotifyAssociationsChanged
SectionEnd

; On by default: associates .md and .markdown with Momark and shows the Markdown document icon.
Section "$(MarkdownSection)" SEC_MARKDOWN
  !insertmacro ForEachMarkdownType AssociateMarkdownType
  WriteRegDWORD HKCU "Software\Momark\momark" "Markdown" 1
  !insertmacro NotifyAssociationsChanged
SectionEnd

; Off by default: a handler listed under a type makes Windows ask which program to use.
Section /o "$(FileTypesSection)" SEC_FILE_TYPES
  !insertmacro ForEachFileType ListOtherFileType
  WriteRegDWORD HKCU "Software\Momark\momark" "FileTypes" 1
  !insertmacro NotifyAssociationsChanged
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_MARKDOWN} "$(MarkdownText)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_FILE_TYPES} "$(FileTypesText)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Earlier choices are kept: updates run silently and show no page. /MARKDOWN=0|1 and /FILETYPES=0|1
; on the command line, before /D, set them for a silent installation.
Function .onInit
  ${GetParameters} $1
  ClearErrors
  ReadRegDWORD $0 HKCU "Software\Momark\momark" "Markdown"
  IfErrors 0 markdown_from_reg
  StrCpy $0 "1"
  markdown_from_reg:
  ClearErrors
  ${GetOptions} $1 "/MARKDOWN=" $2
  IfErrors markdown_decided
  StrCpy $0 $2
  markdown_decided:
  StrCmp $0 "0" 0 markdown_done
  !insertmacro UnselectSection ${SEC_MARKDOWN}
  markdown_done:
  ClearErrors
  StrCpy $0 ""
  ReadRegDWORD $0 HKCU "Software\Momark\momark" "FileTypes"
  ClearErrors
  ${GetOptions} $1 "/FILETYPES=" $2
  IfErrors file_types_decided
  StrCpy $0 $2
  file_types_decided:
  StrCmp $0 "1" 0 file_types_done
  !insertmacro SelectSection ${SEC_FILE_TYPES}
  file_types_done:
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\Momark.lnk"
  Delete "$INSTDIR\momark.exe"
  Delete "$INSTDIR\momark-cli.exe"
  Delete "$INSTDIR\momark-pty.exe"
  !insertmacro DeleteRetrying "OpenConsole.exe"
  !insertmacro DeleteRetrying "conpty.dll"
  Delete "$INSTDIR\momark.ico"
  Delete "$INSTDIR\momark-installation"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\LICENSE-APACHE"
  Delete "$INSTDIR\NOTICE.md"
  Delete "$INSTDIR\uninstall.exe"
  !insertmacro UpdateUserPath "Remove"
  Delete "$INSTDIR\bin\momark"
  Delete "$INSTDIR\bin\momark.cmd"
  RMDir "$INSTDIR\bin"
  Delete "$INSTDIR\icons\*.ico"
  RMDir "$INSTDIR\icons"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Momark\momark"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\momark"
  !insertmacro ForEachMarkdownType UnassociateMarkdownType
  !insertmacro ForEachFileType UnregisterFileType
  !insertmacro ForEachRetiredFileType UnregisterFileType
  !insertmacro UnregisterFolderVerb "Directory"
  !insertmacro UnregisterFolderVerb "Directory\Background"
  DeleteRegKey HKCU "Software\Classes\Applications\momark.exe"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\momark.exe"
  DeleteRegKey HKCU "Software\Classes\momark"
  !insertmacro NotifyAssociationsChanged
SectionEnd
