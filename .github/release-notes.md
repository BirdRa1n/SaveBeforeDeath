## SaveBeforeDeath 1.0

Primeira versão estável. A interface foi reescrita com o [Native Shell](https://nsh.dev/): agora é um app **nativo do Windows**, sem WebView2, rodando em **um único processo** e usando cerca de **60 MB de memória** (antes eram 7 processos e cerca de 300 MB).

### Downloads

- **`SaveBeforeDeath-<versão>-setup.exe`**: instalador. Instala só para o seu usuário (sem pedir administrador) em `%LOCALAPPDATA%\Programs\SaveBeforeDeath`.
- **`SaveBeforeDeath-<versão>-portable.zip`**: versão portátil; descompacte e rode `SaveBeforeDeath.exe`.
- **`SHA256SUMS.txt`**: checksums dos arquivos.

O executável ainda não é assinado digitalmente, então o Windows SmartScreen pode avisar na primeira execução ("Mais informações" → "Executar assim mesmo").

### Vindo da versão 0.x (Tauri)

- Os repositórios cadastrados, o histórico e as configurações são mantidos: a v1 usa a mesma pasta de dados (`%APPDATA%\com.savebeforedeath.desktop`).
- **Desinstale a versão 0.x** em Configurações → Aplicativos antes ou depois de instalar a v1; os dois instaladores são diferentes e a 0.x não é removida automaticamente.
- Se "Iniciar com o Windows" estava ligado, abra a v1 e ligue a opção de novo em Configurações para que ela aponte para o novo executável.

### Requisitos

- Windows 10 (1809+) ou 11, x64.
- [Git](https://git-scm.com/downloads) instalado. Sem ele o app mostra como instalar e fica bloqueado até o Git ser encontrado.
