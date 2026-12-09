; Acrescentado pelo package.ps1 ao .iss que o `nsh package` gera.
;
; O sbdeath.exe já entra pelo [Files] do nsh (tudo da pasta do app vai junto);
; aqui só colocamos a pasta de instalação no PATH do usuário, para o comando
; `sbdeath` funcionar em qualquer terminal novo, e tiramos ao desinstalar.
;
; Quem edita o PATH é o próprio sbdeath (Rust): lê o valor cru do registro,
; sem expandir %VARIÁVEIS%, e não tem limite de tamanho. Instalar por cima de
; uma versão antiga só roda o path-add de novo, que não duplica a entrada.

[Run]
Filename: "{app}\sbdeath.exe"; Parameters: "__installer path-add --dir ""{app}"""; StatusMsg: "Adicionando o sbdeath ao PATH..."; Flags: runhidden waituntilterminated

[UninstallRun]
Filename: "{app}\sbdeath.exe"; Parameters: "__installer path-remove --dir ""{app}"""; Flags: runhidden waituntilterminated; RunOnceId: "SbdeathPath"
