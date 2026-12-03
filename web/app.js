"use strict";

// ───────────────────────── Estado ─────────────────────────
const ui = {
  repos: [],
  activity: [],
  info: {},
  connected: null,
  view: "repos",
  layout: safeGet("sbd.layout") || "grid",
  filter: "all",
  query: "",
  drawerId: null,
  editingId: null,
  deletingId: null,
  menuRepoId: null,
};

const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

function safeGet(k) { try { return localStorage.getItem(k); } catch { return null; } }
function safeSet(k, v) { try { localStorage.setItem(k, v); } catch { /* ignore */ } }

// Sistema operacional, para textos e instruções (WebView2 → "Windows", WebKitGTK → "Linux").
const OS = /Windows/i.test(navigator.userAgent) ? "windows" : /Mac OS X|Macintosh/i.test(navigator.userAgent) ? "macos" : "linux";
const OS_NAME = { windows: "Windows", macos: "macOS", linux: "Linux" }[OS];

const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

// ───────────────────────── Ícones ─────────────────────────
const I = {
  commit: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="2.5"/><path d="M1 8h4.5M10.5 8H15"/></svg>',
  branch: '<svg viewBox="0 0 16 16"><circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5" r="1.5"/><path d="M4.5 5v6M11.5 6.5c0 3-7 2.5-7 4.5"/></svg>',
  check: '<svg viewBox="0 0 16 16"><path d="M4.5 8.5l2.2 2.2 4.8-5"/></svg>',
  sync: '<svg viewBox="0 0 16 16"><path d="M13.5 8a5.5 5.5 0 0 1-9.9 3.3M2.5 8a5.5 5.5 0 0 1 9.9-3.3M12.5 2v3h-3M3.5 14v-3h3"/></svg>',
  spinner: '<svg viewBox="0 0 16 16"><path d="M8 2a6 6 0 1 1-6 6" /></svg>',
  x: '<svg viewBox="0 0 16 16"><path d="M5 5l6 6M11 5l-6 6"/></svg>',
  offline: '<svg viewBox="0 0 16 16"><path d="M2 2l12 12M5.5 7.2a4 4 0 0 1 5-.1M3 5a7.5 7.5 0 0 1 2.2-1.4M10.8 3.6A7.5 7.5 0 0 1 13 5M8 12h.01"/></svg>',
  pause: '<svg viewBox="0 0 16 16"><path d="M6 4.5v7M10 4.5v7"/></svg>',
  play: '<svg viewBox="0 0 16 16"><path d="M5.5 4l6 4-6 4z"/></svg>',
  clock: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/><path d="M8 5v3l2 1.5"/></svg>',
  more: '<svg viewBox="0 0 16 16"><path d="M8 3.5h.01M8 8h.01M8 12.5h.01" stroke-width="2.2"/></svg>',
  edit: '<svg viewBox="0 0 16 16"><path d="M10.5 2.5l3 3L6 13H3v-3z"/></svg>',
  trash: '<svg viewBox="0 0 16 16"><path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4"/></svg>',
  copy: '<svg viewBox="0 0 16 16"><rect x="5" y="5" width="8.5" height="8.5" rx="1.5"/><path d="M11 5V3.5A1 1 0 0 0 10 2.5H3.5a1 1 0 0 0-1 1V10a1 1 0 0 0 1 1H5"/></svg>',
  bell: '<svg viewBox="0 0 16 16"><path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3zM6.5 14h3"/></svg>',
  plus: '<svg viewBox="0 0 16 16"><path d="M8 3v10M3 8h10"/></svg>',
  activity: '<svg viewBox="0 0 16 16"><path d="M1.5 8h3l2-5 3 10 2-5h3"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M1.5 4.5a1 1 0 0 1 1-1h3.5l1.5 1.5h6a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/></svg>',
  github: '<svg viewBox="0 0 16 16" style="fill:currentColor;stroke:none"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8"/></svg>',
  gitlab: '<svg viewBox="0 0 16 16" style="fill:currentColor;stroke:none"><path d="m15.7 6.3-.02-.06-2.1-5.5a.55.55 0 0 0-1.04.04l-1.42 4.35H4.88L3.46.78A.55.55 0 0 0 2.42.74L.32 6.24l-.02.06a3.9 3.9 0 0 0 1.3 4.5l.01.01 3.2 2.4 1.58 1.2.96.72a.65.65 0 0 0 .78 0l.96-.73 1.59-1.2 3.21-2.4.01-.01a3.9 3.9 0 0 0 1.3-4.49"/></svg>',
  git: '<svg viewBox="0 0 16 16"><circle cx="5" cy="4" r="1.5"/><circle cx="5" cy="12" r="1.5"/><circle cx="11" cy="8" r="1.5"/><path d="M5 5.5v5M6.3 4.8 9.7 7.2"/></svg>',
};

// ───────────────────────── Helpers ─────────────────────────
function parseSource(url) {
  let host = "", path = "";
  const scp = url.match(/^[\w.-]+@([^:]+):(.+)$/); // git@github.com:dono/repo.git
  try {
    if (scp) { host = scp[1]; path = scp[2]; }
    else if (/^[a-z][a-z0-9+.-]*:\/\//i.test(url)) { const u = new URL(url); host = u.host; path = u.pathname; }
    else { path = url; }
  } catch { path = url; }
  path = path.replace(/^\/+/, "").replace(/\.git\/?$/, "").replace(/\/+$/, "");
  const provider = /github/i.test(host) ? "github" : /gitlab/i.test(host) ? "gitlab" : host ? "git" : "folder";
  return { host, path, provider, label: host ? `${host}/${path}` : path };
}

const rtf = new Intl.RelativeTimeFormat("pt-BR", { numeric: "auto" });
function timeAgo(date) {
  if (!date) return "nunca";
  const d = typeof date === "string" ? new Date(date) : date;
  const s = Math.round((d.getTime() - Date.now()) / 1000);
  const a = Math.abs(s);
  if (a < 45) return s <= 0 ? "agora" : "em instantes";
  const units = [["minute", 60], ["hour", 3600], ["day", 86400], ["month", 2592000], ["year", 31536000]];
  let pick = units[0];
  for (const u of units) if (a >= u[1]) pick = u;
  return rtf.format(Math.round(s / pick[1]), pick[0]);
}
function fmtDate(date) {
  if (!date) return "—";
  return new Date(date).toLocaleString("pt-BR", { dateStyle: "medium", timeStyle: "short" });
}
function fmtInterval(min) {
  if (min % 1440 === 0) return min === 1440 ? "a cada 24 h" : `a cada ${min / 1440} dias`;
  if (min % 60 === 0) return `a cada ${min / 60} h`;
  return `a cada ${min} min`;
}

function health(r) {
  if (r.status === "syncing") return "syncing";
  if (r.remote_online === false) return "offline";
  if (r.status === "error") return "error";
  if (r.paused) return "paused";
  if (r.remote_online === true) return "online";
  return "pending";
}
const HEALTH_LABEL = { syncing: "Sincronizando", offline: "Offline", error: "Erro", paused: "Pausado", online: "Online", pending: "Pendente" };

function nextRun(r) {
  if (r.paused) return null;
  if (!r.last_attempt) return new Date();
  return new Date(new Date(r.last_attempt).getTime() + r.interval_minutes * 60000);
}

function repoById(id) { return ui.repos.find((r) => r.id === id); }

// ───────────────────────── Backend (Tauri) ─────────────────────────
const tauri = window.__TAURI__;

async function call(cmd, args) {
  if (!tauri) throw new Error("Abra pelo aplicativo SaveBeforeDeath");
  try {
    return await tauri.core.invoke(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e?.message || String(e));
  }
}

let refreshTimer, refreshing = false, refreshAgain = false;
async function refresh() {
  if (refreshing) { refreshAgain = true; return; }
  refreshing = true;
  clearTimeout(refreshTimer);
  try {
    const data = await call("get_state");
    ui.repos = data.repos;
    ui.activity = data.activity;
    ui.info = data.info;
    ui.connected = true;
  } catch {
    ui.connected = false;
  }
  render();
  refreshing = false;
  if (refreshAgain) { refreshAgain = false; return refresh(); }
  // O backend avisa por evento; isto é só uma rede de segurança.
  refreshTimer = setTimeout(refresh, 30000);
}

tauri?.event.listen("state-changed", () => refresh());

function toast(msg, kind = "") {
  const el = document.createElement("div");
  el.className = `toast ${kind}`;
  el.textContent = msg;
  $("#toasts").append(el);
  setTimeout(() => el.remove(), 3800);
}

// ───────────────────────── Render ─────────────────────────
function render() {
  renderChrome();
  if (ui.view === "repos") renderRepos();
  if (ui.view === "activity") renderActivityPage();
  if (ui.view === "offline") renderOfflinePage();
  if (ui.view === "settings") renderSettings();
  if (ui.drawerId) renderDrawer();
}

function renderChrome() {
  const dot = $("#liveDot");
  dot.className = "dot-live " + (ui.connected ? "on" : ui.connected === false ? "off" : "");
  $("#liveText").textContent = ui.connected ? "Sincronização automática ativa" : ui.connected === false ? "Backend indisponível" : "Iniciando…";

  const offline = ui.repos.filter((r) => r.remote_online === false).length;
  const oc = $("#offlineCount");
  oc.hidden = offline === 0;
  oc.textContent = offline;

  const upcoming = ui.repos.map((r) => [r, nextRun(r)]).filter(([, t]) => t).sort((a, b) => a[1] - b[1])[0];
  $("#nextSync").innerHTML = upcoming
    ? `<b>${esc(upcoming[0].name)}</b> ${upcoming[1] <= Date.now() ? "agora" : timeAgo(upcoming[1])}`
    : ui.repos.length ? "Todos os repositórios estão pausados." : "Nenhum repositório cadastrado.";
}

function filtered() {
  const q = ui.query.trim().toLowerCase();
  return ui.repos.filter((r) => {
    const h = health(r);
    if (ui.filter === "online" && r.remote_online !== true) return false;
    if (ui.filter === "offline" && r.remote_online !== false) return false;
    if (ui.filter === "error" && h !== "error") return false;
    if (ui.filter === "paused" && !r.paused) return false;
    if (!q) return true;
    return [r.name, r.url, r.branch, r.current_branch, r.last_commit?.message].some((v) => v && v.toLowerCase().includes(q));
  });
}

function ring(value, total, color = "var(--blue)") {
  const pct = total ? Math.min(1, value / total) : 0;
  const c = 2 * Math.PI * 6;
  return `<svg class="ring" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" stroke="#333" stroke-width="2"/>
    <circle cx="8" cy="8" r="6" stroke="${color}" stroke-width="2" stroke-dasharray="${(c * pct).toFixed(2)} ${c.toFixed(2)}" transform="rotate(-90 8 8)" stroke-linecap="round"/></svg>`;
}

function renderRepos() {
  const total = ui.repos.length;
  const online = ui.repos.filter((r) => r.remote_online === true).length;
  const offline = ui.repos.filter((r) => r.remote_online === false).length;
  const errors = ui.repos.filter((r) => health(r) === "error").length;
  const since = Date.now() - 86400000;
  const pulled = ui.activity
    .filter((e) => (e.kind === "pull" || e.kind === "clone") && new Date(e.at).getTime() >= since)
    .reduce((n, e) => n + (e.commits || 0), 0);
  const checks = ui.repos.filter((r) => r.last_attempt && new Date(r.last_attempt).getTime() >= since).length;

  setHtml($("#overview"), `
    <div class="stat">${ring(online, total, "var(--green)")}<span class="stat-label">Online</span><span class="stat-value">${online} <small>/ ${total}</small></span></div>
    <div class="stat">${ring(offline, total, "var(--amber)")}<span class="stat-label">Offline</span><span class="stat-value">${offline} <small>/ ${total}</small></span></div>
    <div class="stat">${ring(errors, total, "var(--red)")}<span class="stat-label">Com erro</span><span class="stat-value">${errors} <small>/ ${total}</small></span></div>
    <div class="stat">${ring(checks, total)}<span class="stat-label">Verificados</span><span class="stat-value">${checks} <small>/ ${total}</small></span></div>
    <div class="stat">${ring(pulled ? 1 : 0, 1)}<span class="stat-label">Commits puxados</span><span class="stat-value">${pulled}</span></div>`);

  // Alertas
  const problems = ui.repos.filter((r) => r.remote_online === false || health(r) === "error");
  setHtml($("#alerts"), problems.length
    ? `<ul class="feed">${problems.map((r) => {
        const off = r.remote_online === false;
        return `<li class="is-link" data-open="${r.id}"><span class="feed-dot ${off ? "offline" : "error"}"></span>
          <div class="feed-main"><div class="feed-title">${esc(r.name)}</div>
          <div class="feed-msg">${off ? `Offline ${timeAgo(r.offline_since)}` : esc(firstLine(r.last_error))}</div></div></li>`;
      }).join("")}</ul>`
    : `<div class="empty"><div class="empty-icon">${I.bell}</div>
        <p>${total ? "Tudo certo — todos os remotos responderam ao último fetch." : "Você será alertado quando um repositório ficar offline ou falhar."}</p></div>`);

  // Atividade recente
  setHtml($("#recent"), feedHtml(ui.activity.slice(0, 6), `<div class="empty"><div class="empty-icon">${I.activity}</div><p>Clones e novos commits aparecem aqui.</p></div>`));

  // Cards
  const list = filtered();
  const cards = $("#cards");
  cards.classList.toggle("list", ui.layout === "list");
  $$("[data-layout]").forEach((b) => b.classList.toggle("active", b.dataset.layout === ui.layout));
  let html = list.map(cardHtml).join("");
  if (!list.length && total) html = `<div class="panel empty" style="grid-column:1/-1">Nenhum repositório corresponde à busca.</div>`;
  if (!ui.query && ui.filter === "all") html += `<button class="add-card" data-action="add">${I.plus}<span>Adicionar repositório</span></button>`;
  setHtml(cards, html);
}

// Só troca o DOM quando o conteúdo mudou: re-render periódico (ou por evento do
// backend) entre o mousedown e o mouseup fazia o clique "sumir" do card.
function setHtml(el, html) {
  if (el._html === html) return;
  el._html = html;
  el.innerHTML = html;
}

function firstLine(s) {
  const lines = (s || "").split("\n").map((l) => l.trim()).filter(Boolean);
  return lines.find((l) => /^(fatal|error):/.test(l)) || lines.find((l) => !l.startsWith("Cloning into")) || lines[0] || "";
}

function feedHtml(events, empty, { link = true } = {}) {
  if (!events.length) return empty;
  return `<ul class="feed">${events.map((e) => {
    const linked = link && !!repoById(e.repo_id);
    return `
    <li${linked ? ` class="is-link" data-open="${e.repo_id}"` : ""}><span class="feed-dot ${e.kind}"></span>
      <div class="feed-main">
        <div class="feed-title">${esc(e.repo_name)}</div>
        <div class="feed-msg">${esc(e.message)}</div>
      </div>
      <span class="feed-time" title="${esc(fmtDate(e.at))}">${timeAgo(e.at)}</span>
    </li>`;
  }).join("")}</ul>`;
}

function statusButton(r) {
  const h = health(r);
  const map = {
    syncing: ["syncing", I.spinner, "Sincronizando…"],
    online: ["ok", I.check, "Sincronizar agora"],
    offline: ["offline", I.offline, "Remoto offline — tentar novamente"],
    error: ["error", I.x, "Erro — tentar novamente"],
    paused: ["", I.pause, "Pausado — sincronizar agora"],
    pending: ["", I.sync, "Sincronizar agora"],
  };
  const [cls, icon, title] = map[h];
  return `<button class="status-btn ${cls}" data-sync="${r.id}" title="${title}">${icon}</button>`;
}

function cardHtml(r) {
  const src = parseSource(r.url);
  const h = health(r);
  const icon = I[src.provider] || `<span>${esc((r.name[0] || "?").toUpperCase())}</span>`;
  const branch = r.current_branch || r.branch || "—";
  const c = r.last_commit;

  const commit = c
    ? `<div class="card-commit" title="${esc(c.message)}">${I.commit}<span>${esc(c.message)}</span></div>`
    : `<div class="card-commit muted">${I.commit}<span>${r.status === "syncing" ? "Clonando repositório…" : "Aguardando primeira sincronização"}</span></div>`;

  const lastSync = r.last_sync ? `sincronizado ${timeAgo(r.last_sync)}` : "nunca sincronizado";

  let note = "";
  if (r.remote_online === false) {
    note = `<div class="card-error warn" title="${esc(r.last_error)}">Offline ${timeAgo(r.offline_since)} · ${
      r.last_seen_online ? `último contato ${timeAgo(r.last_seen_online)}` : "remoto nunca respondeu"}</div>`;
  } else if (h === "error") {
    note = `<div class="card-error" title="${esc(r.last_error)}">${esc(firstLine(r.last_error))}</div>`;
  }

  const pills = [`<span class="pill ${h}">${HEALTH_LABEL[h]}</span>`];
  if (r.paused && h !== "paused") pills.push(`<span class="pill">Pausado</span>`);
  if (c?.date) pills.push(`<span class="pill plain" title="Data do último commit">${I.clock} Último commit ${timeAgo(c.date)}</span>`);
  pills.push(`<span class="pill plain">${fmtInterval(r.interval_minutes)}</span>`);

  return `
  <article class="card ${h === "offline" ? "is-offline" : ""} ${r.paused ? "is-paused" : ""}" data-open="${r.id}">
    <div class="card-top">
      <div class="repo-icon">${icon}</div>
      <div class="card-ident">
        <div class="card-name">${esc(r.name)}</div>
        <div class="card-sub" title="${esc(r.url)}">${esc(src.label)}</div>
      </div>
      <div class="card-actions">
        ${statusButton(r)}
        <button class="more-btn" data-menu="${r.id}" aria-label="Mais ações">${I.more}</button>
      </div>
    </div>
    ${commit}
    <div class="card-meta">${I.branch}<span class="src">${esc(branch)}${c ? ` · <span title="${esc(c.hash)}">${esc(c.short_hash)}</span>` : ""} · ${lastSync}</span></div>
    ${note}
    <div class="card-foot">${pills.join("")}</div>
  </article>`;
}

function renderActivityPage() {
  setHtml($("#activityList"), feedHtml(ui.activity, `<div class="empty"><div class="empty-icon">${I.activity}</div><p>Nenhuma atividade ainda.</p></div>`));
}

function renderOfflinePage() {
  const list = ui.repos.filter((r) => r.remote_online === false);
  const el = $("#offlineCards");
  setHtml(el, list.length
    ? list.map(cardHtml).join("")
    : `<div class="panel empty" style="grid-column:1/-1"><div class="empty-icon">${I.check}</div><p>Nenhum repositório offline.</p></div>`);
}

let gitVersion = null;
function renderSettings() {
  const i = ui.info;
  if (!i.data_dir) return;
  if (gitVersion === null) {
    gitVersion = "";
    call("git_version").then((v) => { gitVersion = v; renderSettings(); }, () => { gitVersion = "não encontrado"; renderSettings(); });
  }
  const custom = i.repos_dir !== i.default_repos_dir;
  const panel = $("#settingsPanel");
  // Não re-renderiza enquanto o usuário interage com um controle.
  if (panel.contains(document.activeElement) && document.activeElement.tagName === "INPUT") return;
  panel.innerHTML = `
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Pasta dos repositórios</div>
        <div class="setting-desc">${esc(i.repos_dir)}${custom ? "" : " (padrão)"}</div>
        <div class="setting-desc" style="word-break:normal">Novos repositórios são clonados aqui. Os já cadastrados continuam onde estão.</div>
      </div>
      <div class="setting-actions">
        <button class="btn" data-open-folder="${esc(i.repos_dir)}">Abrir</button>
        ${custom ? `<button class="btn" data-setting-reset>Usar padrão</button>` : ""}
        <button class="btn btn-white" data-setting-pick>Alterar…</button>
      </div>
    </div>
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Iniciar com ${OS === "linux" ? "o sistema" : `o ${OS_NAME}`}</div>
        <div class="setting-desc">Abre minimizado na bandeja ao entrar ${OS === "linux" ? "na sua sessão" : `no ${OS_NAME}`}, para os repositórios continuarem sincronizados.</div>
      </div>
      <label class="switch"><input type="checkbox" data-setting="autostart" ${i.autostart ? "checked" : ""}><span></span></label>
    </div>
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Continuar na bandeja ao fechar</div>
        <div class="setting-desc">Fechar a janela mantém a sincronização rodando. Para encerrar, use “Sair” no ícone da bandeja.${OS === "linux" ? " Se o ícone não aparecer (comum no GNOME sem a extensão AppIndicator), abra o SaveBeforeDeath de novo pelo menu de aplicativos para trazer a janela de volta." : ""}</div>
      </div>
      <label class="switch"><input type="checkbox" data-setting="close_to_tray" ${i.close_to_tray ? "checked" : ""}><span></span></label>
    </div>
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Dados do aplicativo</div>
        <div class="setting-desc">${esc(i.data_dir)}</div>
      </div>
      <div class="setting-actions"><button class="btn" data-open-folder="${esc(i.data_dir)}">Abrir</button></div>
    </div>
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Como funciona</div>
        <div class="setting-desc" style="word-break:normal">A cada 10 s o agendador verifica quais repositórios venceram o intervalo e executa <code>git fetch</code>. Se o fetch falhar, o repositório é marcado como <b>offline</b> e a cópia local é preservada. Se funcionar, aplica os commits com <code>git merge --ff-only</code>.</div>
      </div>
    </div>
    <div class="setting">
      <div class="setting-text">
        <div class="setting-title">Versão</div>
        <div class="setting-desc">SaveBeforeDeath ${esc(i.version)} · ${esc(gitVersion || "verificando git…")}</div>
      </div>
    </div>`;
}

async function saveSetting(input) {
  try {
    await call("set_settings", { input });
    toast("Configuração salva");
  } catch (e) { toast(e.message, "error"); }
  refresh();
}

// ───────────────────────── Drawer ─────────────────────────
function openDrawer(id) {
  ui.drawerId = id;
  renderDrawer();
  $("#drawerOverlay").hidden = false;
  requestAnimationFrame(() => $("#drawer").classList.add("open"));
  $("#drawer").setAttribute("aria-hidden", "false");
}
function closeDrawer() {
  ui.drawerId = null;
  $("#drawer").classList.remove("open");
  $("#drawer").setAttribute("aria-hidden", "true");
  $("#drawerOverlay").hidden = true;
}
function renderDrawer() {
  const r = repoById(ui.drawerId);
  if (!r) return closeDrawer();
  const src = parseSource(r.url);
  const h = health(r);
  const c = r.last_commit;
  const events = ui.activity.filter((e) => e.repo_id === r.id).slice(0, 15);
  const scroll = $("#drawer").scrollTop;
  $("#drawer").innerHTML = `
    <div class="drawer-head">
      <div class="repo-icon">${I[src.provider] || esc(r.name[0])}</div>
      <div class="card-ident"><h3>${esc(r.name)}</h3><div class="card-sub">${esc(src.label)}</div></div>
      <button class="icon-btn" data-close-drawer aria-label="Fechar">${I.x}</button>
    </div>
    <div class="drawer-section">
      <div class="drawer-actions">
        <button class="btn btn-white" data-sync="${r.id}" ${h === "syncing" ? "disabled" : ""}>${I.sync} Sincronizar agora</button>
        <button class="btn" data-toggle-pause="${r.id}">${r.paused ? I.play + " Retomar" : I.pause + " Pausar"}</button>
        <button class="btn" data-open-folder="${esc(r.path)}">${I.folder} Abrir pasta</button>
        <button class="btn" data-edit="${r.id}">${I.edit} Editar</button>
        <button class="btn" data-delete="${r.id}">${I.trash} Remover</button>
      </div>
    </div>
    <div class="drawer-section">
      <h4>Status</h4>
      <div class="kv"><div>Situação</div><div><span class="pill ${h}">${HEALTH_LABEL[h]}</span></div></div>
      <div class="kv"><div>Remoto</div><div>${r.remote_online === true ? "Respondendo ao fetch" : r.remote_online === false ? `Inacessível ${timeAgo(r.offline_since)}` : "Ainda não verificado"}</div></div>
      <div class="kv"><div>Último contato</div><div>${fmtDate(r.last_seen_online)}</div></div>
      <div class="kv"><div>Última sincronização</div><div>${fmtDate(r.last_sync)}</div></div>
      <div class="kv"><div>Próxima</div><div>${r.paused ? "Pausado" : nextRun(r) <= Date.now() ? "agora" : timeAgo(nextRun(r))} · ${fmtInterval(r.interval_minutes)}</div></div>
      <div class="kv"><div>Commits puxados</div><div>${r.total_pulled}</div></div>
      ${r.last_error ? `<div style="margin-top:10px"><pre>${esc(r.last_error)}</pre></div>` : ""}
    </div>
    <div class="drawer-section">
      <h4>Repositório</h4>
      ${r.description ? `<div class="kv"><div>Descrição</div><div>${esc(r.description)}</div></div>` : ""}
      <div class="kv"><div>Origin</div><div><code>${esc(r.url)}</code></div></div>
      <div class="kv"><div>Branch</div><div>${esc(r.current_branch || r.branch || "padrão do remoto")}</div></div>
      <div class="kv"><div>Pasta local</div><div><code>${esc(r.path)}</code> <button class="icon-btn" style="width:24px;height:24px;vertical-align:middle" data-copy="${esc(r.path)}" title="Copiar">${I.copy}</button></div></div>
      ${c ? `
      <div class="kv"><div>Último commit</div><div>${esc(c.message)}</div></div>
      <div class="kv"><div>Autor</div><div>${esc(c.author)} · ${timeAgo(c.date)}</div></div>
      <div class="kv"><div>Hash</div><div><code>${esc(c.short_hash)}</code></div></div>` : ""}
      <div class="kv"><div>Adicionado</div><div>${fmtDate(r.created_at)}</div></div>
    </div>
    <div class="drawer-section" style="border-bottom:0;padding-left:0;padding-right:0">
      <h4 style="padding:0 20px">Atividade</h4>
      ${feedHtml(events, `<div class="empty">Nenhuma atividade.</div>`, { link: false })}
    </div>`;
  $("#drawer").scrollTop = scroll;
}

// ───────────────────────── Ações ─────────────────────────
async function syncNow(id) {
  const r = repoById(id);
  if (r) r.status = "syncing";
  render();
  try { await call("sync_repo", { id }); } catch (e) { toast(e.message, "error"); }
  refresh();
}

async function syncAll() {
  try {
    const queued = await call("sync_all");
    toast(queued ? `Sincronizando ${queued} repositório(s)…` : "Nenhum repositório ativo para sincronizar.");
  } catch (e) { toast(e.message, "error"); }
  refresh();
}

async function togglePause(id) {
  const r = repoById(id);
  if (!r) return;
  try {
    await call("update_repo", { id, input: { paused: !r.paused } });
    toast(r.paused ? `${r.name} retomado` : `${r.name} pausado`);
  } catch (e) { toast(e.message, "error"); }
  refresh();
}

function openForm(id = null) {
  ui.editingId = id;
  const form = $("#repoForm");
  form.reset();
  $("#formError").hidden = true;
  const r = id && repoById(id);
  $("#modalTitle").textContent = r ? "Editar repositório" : "Adicionar repositório";
  $("#modalSub").innerHTML = r
    ? "Altere a origin, branch ou o intervalo de sincronização."
    : "Informe a origin do Git. O repositório será clonado e atualizado periodicamente.";
  $("#submitBtn").textContent = r ? "Salvar" : "Adicionar";
  form.path.disabled = !!r;
  $("#pickPath").hidden = !!r;
  remote.reset();
  if (r) {
    form.url.value = r.url;
    form.name.value = r.name;
    form.branch.value = r.branch || "";
    form.path.value = r.path;
    remote.nameTouched = true;
    remote.description = r.description || null;
    const sel = form.interval_minutes;
    if (![...sel.options].some((o) => +o.value === r.interval_minutes)) sel.add(new Option(fmtInterval(r.interval_minutes), r.interval_minutes));
    sel.value = String(r.interval_minutes);
    remote.inspect(r.url, r.branch);
  }
  $("#modal").hidden = false;
  setTimeout(() => form.url.focus(), 30);
}

// ───────────────────────── Consulta da origin ─────────────────────────
const PROVIDER_ICON = { github: "github", gitlab: "gitlab", local: "folder" };
const remote = {
  seq: 0,
  timer: null,
  info: null,
  lastUrl: "",
  nameTouched: false,
  description: null,

  reset() {
    clearTimeout(this.timer);
    this.seq++;
    this.info = null;
    this.lastUrl = "";
    this.nameTouched = false;
    this.description = null;
    $("#remoteInfo").hidden = true;
    this.showBranches(null);
  },

  schedule(url, delay = 600) {
    clearTimeout(this.timer);
    url = url.trim();
    if (url === this.lastUrl) return;
    if (url.length < 4 || /\s/.test(url)) {
      this.seq++;
      this.lastUrl = "";
      this.info = null;
      $("#remoteInfo").hidden = true;
      this.showBranches(null);
      return;
    }
    this.timer = setTimeout(() => this.inspect(url), delay);
  },

  async inspect(url, keepBranch) {
    const seq = ++this.seq;
    this.lastUrl = url;
    const box = $("#remoteInfo");
    box.hidden = false;
    box.innerHTML = `<div class="ri-loading">${I.spinner} Consultando origin…</div>`;
    let info;
    try {
      info = await call("inspect_remote", { url });
    } catch (e) {
      if (seq !== this.seq) return;
      box.innerHTML = `<div class="ri-foot warn">${I.x}<span>${esc(e.message)}</span></div>`;
      this.showBranches(null);
      return;
    }
    if (seq !== this.seq) return; // chegou uma resposta mais nova
    this.info = info;
    const form = $("#repoForm");
    if (!this.nameTouched && info.name) form.name.value = info.name;
    if (!ui.editingId) this.description = info.description || null;
    box.innerHTML = this.render(info);
    const wanted = keepBranch !== undefined ? keepBranch : form.branch.value.trim() || null;
    this.showBranches(info.branches.length ? info : null, wanted);
  },

  render(info) {
    const icon = I[PROVIDER_ICON[info.provider]] || I.git;
    const title = info.full_name || info.host || info.name;
    const pills = [];
    if (info.private === true) pills.push(`<span class="pill plain">🔒 Privado</span>`);
    if (info.private === false) pills.push(`<span class="pill plain">Público</span>`);
    if (info.archived) pills.push(`<span class="pill offline">Arquivado</span>`);
    if (info.language) pills.push(`<span class="pill plain">${esc(info.language)}</span>`);
    if (info.stars != null) pills.push(`<span class="pill plain">★ ${info.stars}</span>`);
    if (info.forks != null) pills.push(`<span class="pill plain">${I.branch} ${info.forks} forks</span>`);
    if (info.updated_at) pills.push(`<span class="pill plain">${I.clock} Atualizado ${timeAgo(info.updated_at)}</span>`);

    let foot;
    if (info.reachable) {
      const n = info.branches.length;
      foot = `<div class="ri-foot ok">${I.check}<span>Origin acessível · ${n} ${n === 1 ? "branch" : "branches"}${
        info.default_branch ? ` · padrão: <b>${esc(info.default_branch)}</b>` : ""}${n === 0 ? " · repositório vazio" : ""}</span></div>`;
    } else {
      const m = (info.error || "erro desconhecido").match(/^([\s\S]*?) \[([\s\S]*)\]$/);
      const [hint, raw] = m ? [m[1], m[2]] : [info.error || "erro desconhecido", ""];
      foot = `<div class="ri-foot warn">${I.offline}<span><b>Não foi possível acessar a origin.</b> ${esc(hint)}
        ${raw ? `<br><code>${esc(raw)}</code>` : ""}
        <br>Informe a branch manualmente, se quiser. O repositório aparecerá como <b>offline</b> até a origin responder.</span></div>`;
    }
    if (info.registered_as && !ui.editingId) {
      foot += `<div class="ri-foot warn">${I.copy}<span>Essa origin já está cadastrada como <b>${esc(info.registered_as)}</b>.</span></div>`;
    }

    return `
      <div class="ri-head">
        <div class="repo-icon">${icon}</div>
        <div class="ri-title">
          <div class="ri-provider">${esc(info.provider_label)}${info.host && info.provider !== "local" ? ` · ${esc(info.host)}` : ""}</div>
          <div class="ri-name" title="${esc(title)}">${esc(title)}</div>
        </div>
      </div>
      ${info.description ? `<div class="ri-desc">${esc(info.description)}</div>` : ""}
      ${pills.length ? `<div class="ri-pills">${pills.join("")}</div>` : ""}
      ${foot}`;
  },

  /** Com branches → select; sem → campo de texto livre (comportamento original). */
  showBranches(info, wanted = null) {
    const form = $("#repoForm");
    const input = form.branch, select = form.branchSelect;
    if (!info) {
      select.hidden = true;
      input.hidden = false;
      $("#branchHint").textContent = "";
      return;
    }
    const list = [...info.branches];
    if (wanted && !list.includes(wanted)) list.push(wanted); // ex.: branch removida do remoto
    select.innerHTML = list.map((b) => {
      const tags = [b === info.default_branch && "padrão", !info.branches.includes(b) && "não existe no remoto"].filter(Boolean);
      return `<option value="${esc(b)}">${esc(b)}${tags.length ? ` (${tags.join(", ")})` : ""}</option>`;
    }).join("");
    select.value = wanted && list.includes(wanted) ? wanted : info.default_branch || list[0];
    select.hidden = false;
    input.hidden = true;
    $("#branchHint").textContent = `· ${info.branches.length} no remoto`;
  },

  selectedBranch() {
    const form = $("#repoForm");
    return (form.branchSelect.hidden ? form.branch.value : form.branchSelect.value).trim();
  },
};

async function submitForm(ev) {
  ev.preventDefault();
  const form = ev.target;
  const body = {
    url: form.url.value.trim(),
    name: form.name.value.trim() || null,
    description: remote.description,
    branch: remote.selectedBranch(),
    interval_minutes: Number(form.interval_minutes.value),
  };
  const btn = $("#submitBtn");
  btn.disabled = true;
  try {
    if (ui.editingId) {
      await call("update_repo", { id: ui.editingId, input: body });
      toast("Repositório atualizado");
    } else {
      body.path = form.path.value.trim() || null;
      if (!body.branch) body.branch = null;
      const repo = await call("create_repo", { input: body });
      toast(`Clonando ${repo.name}…`);
    }
    $("#modal").hidden = true;
    refresh();
  } catch (e) {
    $("#formError").textContent = e.message;
    $("#formError").hidden = false;
  } finally {
    btn.disabled = false;
  }
}

function askDelete(id) {
  const r = repoById(id);
  if (!r) return;
  ui.deletingId = id;
  $("#confirmName").textContent = r.name;
  $("#confirmPath").textContent = r.path;
  $("#confirmFiles").checked = false;
  $("#confirm").hidden = false;
}

async function confirmDelete() {
  const id = ui.deletingId;
  const files = $("#confirmFiles").checked;
  try {
    const deleted = await call("delete_repo", { id, deleteFiles: files });
    toast(files && !deleted ? "Removido. A pasta local não pôde ser apagada (não é um repositório git ou está em uso)." : "Repositório removido");
    $("#confirm").hidden = true;
    if (ui.drawerId === id) closeDrawer();
  } catch (e) { toast(e.message, "error"); }
  refresh();
}

function openMenu(id, anchor) {
  const r = repoById(id);
  if (!r) return;
  ui.menuRepoId = id;
  const m = $("#cardMenu");
  m.innerHTML = `
    <button data-sync="${id}">${I.sync} Sincronizar agora</button>
    <button data-toggle-pause="${id}">${r.paused ? I.play + " Retomar" : I.pause + " Pausar"}</button>
    <button data-edit="${id}">${I.edit} Editar</button>
    <button data-open-folder="${esc(r.path)}">${I.folder} Abrir pasta</button>
    <button data-copy="${esc(r.path)}">${I.copy} Copiar caminho local</button>
    <hr>
    <button class="danger" data-delete="${id}">${I.trash} Remover</button>`;
  m.hidden = false;
  const rect = anchor.getBoundingClientRect();
  const w = m.offsetWidth, hgt = m.offsetHeight;
  let left = Math.min(rect.right - w, innerWidth - w - 8);
  let top = rect.bottom + 6;
  if (top + hgt > innerHeight - 8) top = rect.top - hgt - 6;
  m.style.left = `${Math.max(8, left)}px`;
  m.style.top = `${Math.max(8, top)}px`;
}
function closeMenus() {
  $("#cardMenu").hidden = true;
  $("#filterMenu").hidden = true;
}

function setView(view) {
  ui.view = view;
  $$(".nav a").forEach((a) => a.classList.toggle("active", a.dataset.view === view));
  $$(".view").forEach((v) => (v.hidden = v.id !== `view-${view}`));
  $("#crumbTitle").textContent = { repos: "Todos os repositórios", activity: "Atividade", offline: "Offline", settings: "Configurações" }[view];
  $("#sidebar").classList.remove("open");
  render();
}

// ───────────────────────── Eventos ─────────────────────────
document.addEventListener("click", (ev) => {
  const t = ev.target.closest("[data-sync],[data-menu],[data-toggle-pause],[data-edit],[data-delete],[data-copy],[data-open-folder],[data-setting-pick],[data-setting-reset],[data-action],[data-open],[data-close],[data-close-drawer],[data-layout],[data-filter],#filterBtn,#menuBtn,.nav a");
  const insideMenu = ev.target.closest(".menu, #filterBtn");
  if (!insideMenu || t?.closest("#cardMenu")) closeMenus();
  if (!t) return;
  const d = t.dataset;

  if (d.sync) { ev.stopPropagation(); return syncNow(d.sync); }
  if (d.menu) { ev.stopPropagation(); return openMenu(d.menu, t); }
  if (d.togglePause) return togglePause(d.togglePause);
  if (d.edit) return openForm(d.edit);
  if (d.delete) return askDelete(d.delete);
  if (d.copy !== undefined) {
    navigator.clipboard?.writeText(d.copy).then(() => toast("Caminho copiado"), () => toast(d.copy));
    return;
  }
  if (d.openFolder) { call("open_folder", { path: d.openFolder }).catch((e) => toast(e.message, "error")); return; }
  if (d.settingPick !== undefined) {
    call("pick_folder", { title: "Pasta onde os repositórios serão clonados" })
      .then((dir) => dir && saveSetting({ repos_dir: dir }))
      .catch((e) => toast(e.message, "error"));
    return;
  }
  if (d.settingReset !== undefined) return saveSetting({ repos_dir: "" });
  if (d.action === "add") return openForm();
  if (d.action === "sync-all") return syncAll();
  if (d.closeDrawer !== undefined) return closeDrawer();
  if (d.close !== undefined) { t.closest(".overlay").hidden = true; return; }
  if (d.layout) { ui.layout = d.layout; safeSet("sbd.layout", ui.layout); return render(); }
  if (d.filter) {
    ui.filter = d.filter;
    $$("#filterMenu button").forEach((b) => b.classList.toggle("checked", b.dataset.filter === ui.filter));
    $("#filterBtn").classList.toggle("active", ui.filter !== "all");
    return render();
  }
  if (t.id === "filterBtn") { $("#filterMenu").hidden = !$("#filterMenu").hidden; return; }
  if (t.id === "menuBtn") { $("#sidebar").classList.toggle("open"); return; }
  if (t.matches(".nav a")) { ev.preventDefault(); location.hash = t.dataset.view; return; }
  if (d.open) { ev.preventDefault(); return openDrawer(d.open); }
});

$("#drawerOverlay").addEventListener("click", closeDrawer);
$("#settingsPanel").addEventListener("change", (e) => {
  const key = e.target.dataset.setting;
  if (key) saveSetting({ [key]: e.target.checked });
});
$("#pickPath").addEventListener("click", async () => {
  try {
    const dir = await call("pick_folder", { title: "Pasta para este repositório" });
    if (dir) $("#repoForm").path.value = dir;
  } catch (e) { toast(e.message, "error"); }
});
$("#repoForm").addEventListener("submit", submitForm);
$("#confirmBtn").addEventListener("click", confirmDelete);
$$(".overlay").forEach((o) => o.addEventListener("mousedown", (e) => { if (e.target === o) o.hidden = true; }));

$("#repoForm").url.addEventListener("input", (e) => {
  const form = e.target.form;
  const name = parseSource(e.target.value).path.split("/").pop() || "";
  form.name.placeholder = name || "Gerado a partir da URL";
  remote.schedule(e.target.value);
});
$("#repoForm").url.addEventListener("paste", (e) => setTimeout(() => remote.schedule(e.target.value, 0)));
$("#repoForm").url.addEventListener("blur", (e) => remote.schedule(e.target.value, 0));
$("#repoForm").name.addEventListener("input", (e) => { remote.nameTouched = e.target.value.trim() !== ""; });

function setQuery(q) {
  ui.query = q;
  if ($("#search").value !== q) $("#search").value = q;
  if ($("#find").value !== q) $("#find").value = q;
  if (ui.view !== "repos") location.hash = "repos";
  render();
}
$("#search").addEventListener("input", (e) => setQuery(e.target.value));
$("#find").addEventListener("input", (e) => setQuery(e.target.value));

document.addEventListener("keydown", (e) => {
  if (gitGate.blocked) { if (e.key !== "Tab") e.preventDefault(); return; }
  const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName);
  if (e.key === "Escape") {
    closeMenus();
    $$(".overlay").forEach((o) => (o.hidden = true));
    if (ui.drawerId) closeDrawer();
    if (typing) document.activeElement.blur();
    return;
  }
  if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "/") { e.preventDefault(); if (ui.view !== "repos") location.hash = "repos"; $("#search").focus(); }
  else if (e.key.toLowerCase() === "f") { e.preventDefault(); $("#find").focus(); }
  else if (e.key.toLowerCase() === "n") { e.preventDefault(); openForm(); }
});

window.addEventListener("hashchange", () => setView(location.hash.slice(1) || "repos"));
// Atualiza os textos relativos ("há 3 min") mesmo sem eventos novos.
setInterval(() => { if (!$("#modal").hidden || !$("#confirm").hidden) return; render(); }, 20000);
// Sem menu de contexto do navegador dentro do app (exceto em campos de texto).
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("input, textarea, pre, code")) e.preventDefault(); });

// ───────────────────────── Git obrigatório ─────────────────────────
// Sem o git instalado nada funciona: a interface fica bloqueada com instruções.
const gitGate = {
  blocked: false,
  checking: false,
  async check(manual = false) {
    if (!tauri || this.checking) return;
    this.checking = true;
    const retry = $("#gitGateRetry");
    retry.disabled = true;
    retry.textContent = "Verificando…";
    let res;
    try { res = await call("check_git"); } catch { res = { installed: false }; }
    this.checking = false;
    retry.disabled = false;
    retry.textContent = "Verificar novamente";
    this.set(!res.installed);
    if (res.installed) {
      gitVersion = res.version || gitVersion;
      if (manual) toast("Git encontrado. Tudo pronto!");
      refresh();
    } else {
      const err = $("#gitGateError");
      err.hidden = !manual;
      err.textContent = "O Git ainda não foi encontrado. Se acabou de instalar, aguarde a instalação terminar ou reinicie o SaveBeforeDeath.";
    }
  },
  set(blocked) {
    this.blocked = blocked;
    $("#gitGate").hidden = !blocked;
    $(".app").inert = blocked;
    if (blocked) {
      $$(".overlay").forEach((o) => { o.hidden = true; });
      if (ui.drawerId) closeDrawer();
      closeMenus();
      $("#gitGateDownload").focus();
    }
  },
};
if (OS === "linux") {
  // No Linux o Git vem do gerenciador de pacotes da distribuição.
  $("#gitGateSteps").innerHTML = `
    <li>Instale o Git pelo gerenciador de pacotes da sua distribuição, por exemplo:
      <code>sudo apt install git</code> (Ubuntu/Debian), <code>sudo dnf install git</code> (Fedora) ou <code>sudo pacman -S git</code> (Arch).</li>
    <li>Volte aqui e clique em <b>Verificar novamente</b>.</li>`;
  $("#gitGateDownload").textContent = "Ver instruções";
}
$("#repoForm").path.placeholder = OS === "windows" ? "Pasta padrão\\<nome>" : "Pasta padrão/<nome>";
$("#gitGateRetry").addEventListener("click", () => gitGate.check(true));
$("#gitGateDownload").addEventListener("click", async () => {
  try { await call("open_git_download"); } catch (e) { toast(e.message, "error"); }
});
// Ao voltar do instalador do Git, verifica de novo automaticamente.
window.addEventListener("focus", () => { if (gitGate.blocked) gitGate.check(); });
gitGate.check();

setView(["repos", "activity", "offline", "settings"].includes(location.hash.slice(1)) ? location.hash.slice(1) : "repos");
refresh();
