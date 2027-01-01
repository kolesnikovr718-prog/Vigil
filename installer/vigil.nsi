; Установщик Vigil для Windows x64. Ставит программу одному пользователю, права администратора не нужны.
;
;   makensis -DVERSION=1.5.1 -DSOURCE=<папка с Vigil.exe> -DOUT=<Vigil-setup-x64.exe> vigil.nsi
;
; Необязательно:
;   -DBOOTSTRAP=<MicrosoftEdgeWebview2Setup.exe>  вложить загрузчик WebView2 от Microsoft
;   -DSIGN=<команда>                              подписать деинсталлятор, %1 — файл
;   -DAMD64                                       64-битный установщик (есть не во всех сборках NSIS)
Unicode true
!ifdef AMD64
  Target amd64-unicode
!endif
!ifndef VERSION | SOURCE | OUT
  !error "Нужны VERSION, SOURCE и OUT"
!endif
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include nsDialogs.nsh

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Vigil"
!define DATA "$APPDATA\Vigil"
!define CLIENT "Software\Clients\StartMenuInternet\Vigil"
!define URLKEY "Software\Classes\VigilURL"
!define RUNTIME "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define RUNTIME_PAGE "https://developer.microsoft.com/microsoft-edge/webview2/#download-section"

Name "Vigil"
OutFile "${OUT}"
BrandingText "Vigil ${VERSION}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Vigil"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
SetCompressor /SOLID lzma
ManifestDPIAware true
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1049 "ProductName" "Vigil"
VIAddVersionKey /LANG=1049 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1049 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1049 "FileDescription" "Установка Vigil"
VIAddVersionKey /LANG=1049 "LegalCopyright" "Vigil"

!ifdef SIGN
  !uninstfinalize '${SIGN}'
!endif

Var Intro
Var Purge
Var PurgeBox

!define MUI_ICON "..\assets\vigil.ico"
!define MUI_UNICON "..\assets\vigil.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Vigil ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "$Intro"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_TITLE "Vigil установлен"
!define MUI_FINISHPAGE_TEXT "Ярлык лежит в меню «Пуск». Модели локального перевода не входят в установку: их можно скачать в настройках Vigil."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Vigil.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Vigil"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE checkFolder
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
UninstPage custom un.askPage un.askLeave
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

; ---------- общее ----------

; Просит открытый Vigil закрыться. В $0: 0 — закрыт.
!macro CLOSE UN
Function ${UN}closeVigil
  InitPluginsDir
  SetOutPath "$PLUGINSDIR\close"
  !if "${UN}" == ""
    File "${SOURCE}\Vigil.exe"
    !if /FileExists "${SOURCE}\WebView2Loader.dll"
      File "${SOURCE}\WebView2Loader.dll"
    !endif
  !else
    CopyFiles /SILENT "$INSTDIR\Vigil.exe" "$PLUGINSDIR\close"
    CopyFiles /SILENT "$INSTDIR\WebView2Loader.dll" "$PLUGINSDIR\close"
    ClearErrors
  !endif
  ; Имя другое, иначе помощник принял бы сам себя за открытый браузер.
  Delete "$PLUGINSDIR\close\helper.exe"
  Rename "$PLUGINSDIR\close\Vigil.exe" "$PLUGINSDIR\close\helper.exe"
  again:
    DetailPrint "Закрываю Vigil, если он открыт"
    ClearErrors
    ExecWait '"$PLUGINSDIR\close\helper.exe" --close' $0
    ${If} ${Errors}
      ; Помощник не запустился: занятость файлов проверится при замене.
      StrCpy $0 0
    ${EndIf}
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Vigil ещё открыт. Закройте его: возможно, он спрашивает о незаконченных загрузках.$\r$\n$\r$\nПосле этого нажмите «Повтор»." /SD IDCANCEL IDRETRY again
    ${EndIf}
  SetOutPath "$TEMP"
FunctionEnd
!macroend
!insertmacro CLOSE ""
!insertmacro CLOSE "un."

; Версия WebView2 Runtime в $0 или пусто. Места указаны в документации Microsoft.
Function runtime
  SetRegView 32
  ReadRegStr $0 HKLM "SOFTWARE\${RUNTIME}" "pv"
  SetRegView 64
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\${RUNTIME}" "pv"
  ${EndIf}
  ${If} $0 == "0.0.0.0"
    StrCpy $0 ""
  ${EndIf}
FunctionEnd

; ---------- установка ----------

Function .onInit
  SetRegView 64
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Vigil работает только в 64-битной Windows." /SD IDOK
    SetErrorLevel 4
    Quit
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${AtLeastBuild} 19041
    MessageBox MB_ICONSTOP "Vigil нужна Windows 10 версии 2004 или новее либо Windows 11." /SD IDOK
    SetErrorLevel 4
    Quit
  ${EndIf}
  ReadRegStr $1 HKCU "${KEY}" "DisplayVersion"
  ${If} $1 != ""
    StrCpy $Intro "Уже установлена версия $1. Она будет заменена на ${VERSION}.$\r$\n$\r$\nНастройки, закладки, история, вкладки, профили и скачанные модели останутся на месте."
  ${ElseIf} ${FileExists} "${DATA}\settings.json"
    StrCpy $Intro "На этом компьютере уже есть данные Vigil: скорее всего, вы пользовались версией из архива.$\r$\n$\r$\nУстановленный Vigil продолжит работать с ними: настройки, закладки, история и модели останутся. Второй профиль не появится. Папку с прежней версией после установки можно удалить."
  ${Else}
    StrCpy $Intro "Vigil установится только для вас, права администратора не нужны.$\r$\n$\r$\nСайты открывает Microsoft Edge WebView2 Runtime. Если его нет, установщик поможет его поставить: для этого нужен интернет."
  ${EndIf}
FunctionEnd

; Папка данных и папка программы не должны совпадать: удаление программы затронуло бы данные.
Function checkFolder
  StrCpy $1 "${DATA}\"
  StrLen $2 $1
  StrCpy $4 "$INSTDIR\" $2
  ${If} $4 == $1
    MessageBox MB_ICONEXCLAMATION "В этой папке Vigil хранит ваши данные. Выберите другую." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; Ставит файл из новой папки на место прежнего. Прежний возвращается, если не вышло.
!macro PLACE NAME
  ${If} ${FileExists} "$INSTDIR\new.tmp\${NAME}"
    Delete "$INSTDIR\${NAME}.old"
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\${NAME}"
      Rename "$INSTDIR\${NAME}" "$INSTDIR\${NAME}.old"
    ${EndIf}
    ${IfNot} ${Errors}
      Rename "$INSTDIR\new.tmp\${NAME}" "$INSTDIR\${NAME}"
    ${EndIf}
    ${If} ${Errors}
      ${IfNot} ${FileExists} "$INSTDIR\${NAME}"
        Rename "$INSTDIR\${NAME}.old" "$INSTDIR\${NAME}"
      ${EndIf}
      StrCpy $9 "${NAME}"
    ${Else}
      Delete "$INSTDIR\${NAME}.old"
    ${EndIf}
  ${EndIf}
!macroend

Section "Vigil" MAIN
  SectionIn RO
  Call checkFolder
  Call closeVigil
  ${If} $0 != 0
    SetErrorLevel 3
    Abort "Vigil остался открытым, ничего не изменено"
  ${EndIf}

  ; Сначала рядом кладётся всё новое. Если места не хватит, прежняя версия останется рабочей.
  ClearErrors
  RMDir /r "$INSTDIR\new.tmp"
  ClearErrors
  SetOverwrite try
  SetOutPath "$INSTDIR\new.tmp"
  File /r "${SOURCE}\*.*"
  WriteUninstaller "$INSTDIR\new.tmp\Uninstall.exe"
  ${If} ${Errors}
    SetOutPath "$TEMP"
    RMDir /r "$INSTDIR\new.tmp"
    MessageBox MB_ICONSTOP "Не удалось записать файлы в папку$\r$\n$INSTDIR$\r$\n$\r$\nПроверьте, что на диске есть место и папка доступна для записи. Прежняя версия и ваши данные не изменились." /SD IDOK
    SetErrorLevel 2
    Abort "Файлы не записались"
  ${EndIf}
  SetOutPath "$TEMP"
  StrCpy $9 ""
  !insertmacro PLACE "Vigil.exe"
  ${If} $9 == ""
    ${IfNot} ${FileExists} "$INSTDIR\new.tmp\WebView2Loader.dll"
      Delete "$INSTDIR\WebView2Loader.dll"
    ${EndIf}
    !insertmacro PLACE "WebView2Loader.dll"
    !insertmacro PLACE "README.md"
    !insertmacro PLACE "CHANGELOG.md"
    !insertmacro PLACE "Uninstall.exe"
    RMDir /r "$INSTDIR\licenses"
    Rename "$INSTDIR\new.tmp\licenses" "$INSTDIR\licenses"
  ${EndIf}
  RMDir /r "$INSTDIR\new.tmp"
  ${If} $9 != ""
    MessageBox MB_ICONSTOP "Файл $9 занят другой программой и не заменился. Перезагрузите компьютер и запустите установку ещё раз. Ваши данные не изменились." /SD IDOK
    SetErrorLevel 2
    Abort "Файл $9 занят"
  ${EndIf}

  CreateShortcut "$SMPROGRAMS\Vigil.lnk" "$INSTDIR\Vigil.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Vigil"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Vigil.exe,0"
  WriteRegStr HKCU "${KEY}" "Publisher" "Vigil"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $1 $2 $3
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $1

  ; Если Vigil из архива был основным браузером, ссылки должны открывать установленную версию.
  ReadRegStr $1 HKCU "${URLKEY}\shell\open\command" ""
  ${If} $1 != ""
    WriteRegStr HKCU "${URLKEY}\shell\open\command" "" '"$INSTDIR\Vigil.exe" "%1"'
    WriteRegStr HKCU "${CLIENT}\shell\open\command" "" '"$INSTDIR\Vigil.exe"'
    WriteRegStr HKCU "${CLIENT}\DefaultIcon" "" "$INSTDIR\Vigil.exe,0"
  ${EndIf}

  Call runtime
  ${If} $0 == ""
    !ifdef BOOTSTRAP
      MessageBox MB_YESNO|MB_ICONQUESTION "Не найден Microsoft Edge WebView2 Runtime: без него Vigil не может показывать сайты.$\r$\n$\r$\nСкачать и установить его сейчас с серверов Microsoft? Нужен интернет, права администратора не требуются." /SD IDYES IDNO noRuntime
      InitPluginsDir
      File "/oname=$PLUGINSDIR\webview2.exe" "${BOOTSTRAP}"
      DetailPrint "Устанавливаю WebView2 Runtime, это может занять несколько минут"
      ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install' $2
      Call runtime
      ${If} $0 == ""
        MessageBox MB_ICONEXCLAMATION "WebView2 Runtime не установился (код $2). Скорее всего, нет связи с серверами Microsoft.$\r$\n$\r$\nVigil уже установлен. Подключитесь к интернету и запустите его: он подскажет, где взять WebView2." /SD IDOK
      ${EndIf}
      noRuntime:
    !else
      MessageBox MB_YESNO|MB_ICONEXCLAMATION "Не найден Microsoft Edge WebView2 Runtime: без него Vigil не может показывать сайты.$\r$\n$\r$\nОткрыть страницу загрузки на сайте Microsoft? Нужен интернет. Выберите «Evergreen Bootstrapper»." /SD IDNO IDNO noRuntime
      ExecShell "open" "${RUNTIME_PAGE}"
      noRuntime:
    !endif
  ${EndIf}
SectionEnd

Section /o "Ярлык на рабочем столе" DESKTOP
  CreateShortcut "$DESKTOP\Vigil.lnk" "$INSTDIR\Vigil.exe"
SectionEnd

; ---------- удаление ----------

Function un.onInit
  SetRegView 64
  StrCpy $Purge 0
  ; Для управления без окон: Uninstall.exe /S /PURGE
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/PURGE" $1
  ${IfNot} ${Errors}
    StrCpy $Purge 1
  ${EndIf}
FunctionEnd

Function un.askPage
  !insertmacro MUI_HEADER_TEXT "Удаление Vigil" "Ваши данные по умолчанию остаются"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 30u "Программа будет удалена из папки$\r$\n$INSTDIR"
  Pop $0
  ${NSD_CreateCheckbox} 0 38u 100% 12u "Удалить и мои данные Vigil"
  Pop $PurgeBox
  ${NSD_CreateLabel} 12u 54u 95% 66u "Без возможности вернуть удалятся: настройки, закладки, история, открытые вкладки, игровые профили, список игр и интересы, входы на сайты, сохранённые пароли, ключи облака и Steam, скачанные модели и движки перевода.$\r$\n$\r$\nПапка: ${DATA}$\r$\nВерсия Vigil из архива пользуется той же папкой."
  Pop $0
  ${NSD_CreateLabel} 0 124u 100% 14u "Файлы, скачанные через Vigil, останутся в любом случае."
  Pop $0
  nsDialogs::Show
FunctionEnd

Function un.askLeave
  ${NSD_GetState} $PurgeBox $0
  StrCpy $Purge 0
  ${If} $0 == ${BST_CHECKED}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "Удалить все данные Vigil? Вернуть их будет нельзя." IDYES +2
    Abort
    StrCpy $Purge 1
  ${EndIf}
FunctionEnd

Section "Uninstall"
  Call un.closeVigil
  ${If} $0 != 0
    SetErrorLevel 3
    Abort "Vigil остался открытым, ничего не удалено"
  ${EndIf}
  ClearErrors
  Delete "$INSTDIR\Vigil.exe"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "Vigil.exe занят другой программой. Перезагрузите компьютер и повторите удаление. Ваши данные не изменились." /SD IDOK
    SetErrorLevel 2
    Abort "Файл занят"
  ${EndIf}
  ; Удаляется только то, что ставилось: в папке могли оказаться чужие файлы.
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\*.old"
  RMDir /r "$INSTDIR\licenses"
  RMDir /r "$INSTDIR\new.tmp"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Vigil.lnk"
  Delete "$DESKTOP\Vigil.lnk"
  ReadRegStr $1 HKCU "${URLKEY}\shell\open\command" ""
  ; Папку берём из записи установщика: сам путь запуска может быть записан иначе.
  ReadRegStr $2 HKCU "${KEY}" "InstallLocation"
  ${If} $2 != ""
  ${AndIf} $1 == '"$2\Vigil.exe" "%1"'
    DeleteRegKey HKCU "${CLIENT}"
    DeleteRegKey HKCU "${URLKEY}"
    DeleteRegValue HKCU "Software\RegisteredApplications" "Vigil"
  ${EndIf}
  DeleteRegKey HKCU "${KEY}"
  ${If} $Purge == 1
    DetailPrint "Удаляю данные"
    ClearErrors
    RMDir /r "${DATA}"
    ${If} ${FileExists} "${DATA}\*.*"
      MessageBox MB_ICONEXCLAMATION "Часть данных занята другой программой и осталась в папке$\r$\n${DATA}$\r$\nЕё можно удалить вручную." /SD IDOK
    ${EndIf}
  ${EndIf}
SectionEnd
