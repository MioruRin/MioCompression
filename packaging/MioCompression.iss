; MioCompression 安装包 — Inno Setup 7
; 构建：packaging\build.ps1（或 ISCC.exe packaging\MioCompression.iss）
; 默认按用户安装到 %LOCALAPPDATA%\Programs，不需要管理员权限。

#define AppName "MioCompression"
#ifndef AppVersion
#define AppVersion "0.5.1"
#endif
#define ProjectRoot ".."
#define AppExe ProjectRoot + "\packforge\target\release\MioCompression.exe"

[Setup]
; AppId 必须保持不变，覆盖安装 / 卸载才能认成同一个程序
AppId={{8F3B1C7A-5D2E-4A9B-9C61-7E20B4D3A6F1}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=MioCompression
DefaultDirName={localappdata}\Programs\MioCompression
DefaultGroupName=MioCompression
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#ProjectRoot}\dist
OutputBaseFilename=MioCompression-Setup
SetupIconFile={#ProjectRoot}\packforge\res\miocompression.ico
UninstallDisplayIcon={app}\MioCompression.exe
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
AllowNoIcons=yes
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} 安装程序

[Languages]
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "associate"; Description: "关联压缩格式（资源管理器「打开方式」与图标）"; GroupDescription: "集成："; Flags: checkedonce
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\native\x64\7z.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\native\LICENSE-7-Zip.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#ProjectRoot}\menu\target\release\MioCompressionMenu.dll"; DestDir: "{app}\menu"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\res\StoreLogo.png"; DestDir: "{app}\res"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\res\Square150x150Logo.png"; DestDir: "{app}\res"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\res\Square44x44Logo.png"; DestDir: "{app}\res"; Flags: ignoreversion
Source: "{#ProjectRoot}\packforge\res\miocompression.ico"; DestDir: "{app}\res"; Flags: ignoreversion

[Icons]
Name: "{group}\MioCompression"; Filename: "{app}\MioCompression.exe"
Name: "{group}\{cm:UninstallProgram,MioCompression}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\MioCompression"; Filename: "{app}\MioCompression.exe"; Tasks: desktopicon

[Run]
; 文件关联只写 HKCU，勾了「集成」才做
Filename: "{app}\MioCompression.exe"; Parameters: "--register"; Flags: runhidden; Tasks: associate
Filename: "{app}\MioCompression.exe"; Description: "{cm:LaunchProgram,MioCompression}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; 先撤注册表右键动词，再撤文件关联，最后才由卸载器删文件
Filename: "{app}\MioCompression.exe"; Parameters: "--menu-uninstall"; Flags: runhidden; RunOnceId: "MenuUninstall"
Filename: "{app}\MioCompression.exe"; Parameters: "--unregister"; Flags: runhidden; RunOnceId: "AssocUnregister"
