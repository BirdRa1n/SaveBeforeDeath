## SaveBeforeDeath 1.3

### What's new

- **Web panel (`sbdeath web`)** (by @BirdRa1n): a management panel in the browser, built for Linux servers without a graphical interface. It has the same screens and look as the desktop app (Repositories, Activity, Offline, Settings, details, add/edit/remove, light and dark themes, mobile layout) and runs the same scheduler, so it keeps the repositories in sync while it runs (`--no-scheduler` turns that off). It uses the same database as the app and the CLI, so all three can run at the same time.
  - `sbdeath web` listens on `http://127.0.0.1:7878` by default; use `--host 0.0.0.0 -p 7878` to reach it from the network.
  - **First access:** the terminal shows a one-time **setup code** (also written to `web-setup-code` in the data folder). Enter it in the panel to choose a user and password, so nobody else can claim the panel before you. Forgot the password? Run `sbdeath web reset` on the server.
  - **Security:** password stored as an Argon2id hash, `HttpOnly`/`SameSite=Strict` session cookie that expires after 12 h without use, login lockout per IP after 5 failures, CSRF protection, strict Content-Security-Policy and DNS rebinding protection in no-password mode. The panel has no HTTPS of its own: on a network, put a reverse proxy with TLS in front of it and use `--secure-cookie`, or use an SSH tunnel.
  - See all options and a systemd service example in the [README](https://github.com/danonep2/SaveBeforeDeath#web-panel-sbdeath-web).
- **Languages: English and Portuguese**: the app, the `sbdeath` CLI and the web panel are now available in **English** and **Portuguese (Brazil)**. Choose it in **Settings → Language** (app or web panel) or with `sbdeath lang en | ptbr | auto`; the choice is shared, and every open window and panel switches live. On **Automatic** (the default) it follows the system language, falling back to English. CLI command and option names do not change, only messages, tables and help. Activity history is shown in the current language, including older entries.
- **Documentation in English**: README, release notes and banner are now in English.

> Users on 1.2 get this version through the app itself (**"Update available"** bar → **Update**). Since the default language is **Automatic**, the app switches to English after the update if your system is not in Portuguese; to keep Portuguese, pick it in **Settings → Language** or run `sbdeath lang ptbr`.

### Downloads

- **`SaveBeforeDeath-1.3.0-setup.exe`**: Windows installer. Installs only for your user (no administrator prompt), adds `sbdeath` to the `PATH` and updates itself in future versions.
- **`SaveBeforeDeath-1.3.0-portable.zip`**: Windows portable version; unzip it and run `SaveBeforeDeath.exe` (`sbdeath.exe` is in the same folder).
- **`SaveBeforeDeath-1.3.0-x86_64.AppImage`**: Linux, runs without installing (`chmod +x` and open it). Ships only the app, without `sbdeath`.
- **`SaveBeforeDeath-1.3.0-linux-x86_64.tar.gz`**: Linux, folder with the executable, `sbdeath` (including the web panel), the `.desktop` file and the AppStream metainfo. To use the CLI from anywhere: `ln -s "$PWD/sbdeath" ~/.local/bin/sbdeath`.
- **`SHA256SUMS.txt`**: checksums of the files.

The Windows executable is not digitally signed yet, so SmartScreen may warn you on first run ("More info" → "Run anyway").

### Requirements

- **Windows**: 10 (1809+) or 11, x64.
- **Linux**: x86_64 with glibc 2.39+ and GTK 4.14+ (Ubuntu 24.04+, Debian 13+, Fedora 40+ or equivalent). GTK 4 and WebKitGTK 6.0 must be installed: `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4` (Ubuntu/Debian) or `sudo dnf install gtk4 webkitgtk6.0` (Fedora). The web panel (`sbdeath web`) does not need a graphical interface.
- [Git](https://git-scm.com/downloads) installed. Without it the app shows how to install it and stays locked until Git is found.
