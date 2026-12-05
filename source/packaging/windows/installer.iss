; Instalador Windows (Inno Setup 6.3+) para tn3270-gui.exe e tn3270.exe.
; Gerado normalmente por packaging\windows\build.ps1, que prepara dist\windows\x64 e (opcional) dist\windows\arm64.

#define AppName "TN3270 Terminal Emulator"
#ifndef AppVersion
  #define AppVersion "1.5.0"
#endif

[Setup]
; AppId fixo: permite atualizar e desinstalar versões anteriores. Não alterar.
AppId={{BD131092-9525-48FF-8EB9-ABBC6583937D}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Eduardo Silva
DefaultDirName={autopf}\TN3270
DefaultGroupName={#AppName}
UninstallDisplayIcon={app}\tn3270-gui.exe
SetupIconFile=tn3270.ico
ArchitecturesAllowed=x64compatible or arm64
ArchitecturesInstallIn64BitMode=x64compatible or arm64
MinVersion=10.0.17763
; Instala sem administrador (por utilizador) ou para todos, à escolha
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesEnvironment=yes
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=..\..\dist\windows
OutputBaseFilename=TN3270-Setup-{#AppVersion}

[Languages]
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "PATH: tn3270.exe"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
; Com binários ARM64 (build.ps1 -Arm64) instala os nativos em Windows ARM;
; sem eles, instala os x64, que o Windows 11 ARM executa por emulação.
; (Funções internas do Inno Setup: não redefinir IsX64/IsARM64 em [Code].)
#if FileExists(AddBackslash(SourcePath) + "..\..\dist\windows\arm64\tn3270-gui.exe")
Source: "..\..\dist\windows\x64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs; Check: not IsArm64
Source: "..\..\dist\windows\arm64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs; Check: IsArm64
#else
Source: "..\..\dist\windows\x64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
#endif
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\tn3270-gui.exe"
Name: "{group}\TN3270 (consola)"; Filename: "{cmd}"; Parameters: "/K ""{app}\tn3270.exe"" --help"; WorkingDir: "{userdocs}"; IconFilename: "{app}\tn3270.exe"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\tn3270-gui.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\tn3270-gui.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
function NeedsAddPath(Dir: string): Boolean;
var
  Current: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Current) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Current) + ';') = 0;
end;
