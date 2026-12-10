// SaveBeforeDeath — painel web (sbdeath web).
// Mesmas telas do app desktop: Repositórios, Atividade, Offline e Configurações,
// com o painel de detalhes, o formulário e a confirmação de remoção.
//
// Segurança: nenhum dado vindo da API é inserido como HTML. Todo texto entra
// por textContent (função h); os únicos SVGs são constantes deste arquivo.
'use strict';

// ───────────────────────── estado ─────────────────────────

const S = {
  auth: null,          // /api/auth/status
  data: null,          // /api/snapshot
  skew: 0,             // relógio do servidor - relógio local (ms)
  view: 'repos',
  query: '',
  filter: 'all',
  list: false,
  drawer: null,        // id do repositório aberto nos detalhes
  modal: null,         // elemento da camada aberta (formulário, confirmação…)
  sidebarOpen: false,
  sig: '',             // assinatura dos dados já desenhados
  pollTimer: null,
  toastTimer: null,
};

const store = {
  get(k, d) { try { const v = localStorage.getItem('sbd.' + k); return v === null ? d : JSON.parse(v); } catch { return d; } },
  set(k, v) { try { localStorage.setItem('sbd.' + k, JSON.stringify(v)); } catch { /* sem armazenamento */ } },
};
S.list = store.get('list', false) === true;

const GREEN = 'green', AMBER = 'amber', RED = 'red', BLUE = 'blue', GRAY = 'gray';
const INTERVALS = [[5, '5 min'], [15, '15 min'], [30, '30 min'], [60, '1 h'], [360, '6 h'], [1440, '24 h']];

// ───────────────────────── DOM ─────────────────────────

/** Cria um elemento. Texto vira nó de texto (nunca HTML). */
function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  if (props) {
    for (const [k, v] of Object.entries(props)) {
      if (v === null || v === undefined || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'style') Object.assign(el.style, v);
      else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2).toLowerCase(), v);
      else if (k === 'value') el.value = v;
      else if (k === 'checked') el.checked = !!v;
      else el.setAttribute(k, v === true ? '' : String(v));
    }
  }
  append(el, kids);
  return el;
}

function append(el, kids) {
  for (const k of kids.flat(Infinity)) {
    if (k === null || k === undefined || k === false) continue;
    el.appendChild(k instanceof Node ? k : document.createTextNode(String(k)));
  }
  return el;
}

function clear(el) { while (el.firstChild) el.removeChild(el.firstChild); return el; }
const $ = (sel) => document.querySelector(sel);

/** SVG a partir de uma constante deste arquivo. */
function svg(markup, size) {
  const el = new DOMParser().parseFromString(markup, 'image/svg+xml').documentElement;
  el.setAttribute('width', size);
  el.setAttribute('height', size);
  return document.importNode(el, true);
}

const STROKE = 'fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"';
const ICONS = {
  github: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8"/></svg>',
  gitlab: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="m15.7 6.3-.02-.06-2.1-5.5a.55.55 0 0 0-1.04.04l-1.42 4.35H4.88L3.46.78A.55.55 0 0 0 2.42.74L.32 6.24l-.02.06a3.9 3.9 0 0 0 1.3 4.5l.01.01 3.2 2.4 1.58 1.2.96.72a.65.65 0 0 0 .78 0l.96-.73 1.59-1.2 3.21-2.4.01-.01a3.9 3.9 0 0 0 1.3-4.49"/></svg>',
  local: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" ${STROKE}><path d="M1.5 4.5a1 1 0 0 1 1-1h3.5l1.5 1.5h6a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/></svg>`,
  git: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" ${STROKE}><circle cx="5" cy="4" r="1.5"/><circle cx="5" cy="12" r="1.5"/><circle cx="11" cy="8" r="1.5"/><path d="M5 5.5v5M6.3 4.8 9.7 7.2"/></svg>`,
  branch: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" ${STROKE}><circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5" r="1.5"/><path d="M4.5 5v6M11.5 6.5c0 3-7 2.5-7 4.5"/></svg>`,
  menu: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" ${STROKE}><path d="M2.5 4h11M2.5 8h11M2.5 12h11"/></svg>`,
};

function badge(provider, size) {
  const b = h('span', { class: 'badge', style: { width: size + 'px', height: size + 'px' } });
  b.appendChild(svg(ICONS[provider] || ICONS.git, Math.round(size * 0.5)));
  return b;
}

const small = (t, cls) => h('span', { class: 'small' + (cls ? ' ' + cls : '') }, t);
const label = (t, cls) => h('span', { class: 'label' + (cls ? ' ' + cls : '') }, t);
const tag = (t) => h('span', { class: 'tag' }, t);
const pill = (t, color) => h('span', { class: 'pill' }, h('span', { class: 'dot c-' + color }), t);
const empty = (msg) => h('div', { class: 'empty' }, msg);

function button(text, kind, onClick, extra) {
  return h('button', Object.assign({ type: 'button', class: 'btn' + (kind ? ' ' + kind : ''), onclick: onClick }, extra || {}), text);
}

// ───────────────────────── API ─────────────────────────

class ApiError extends Error {
  constructor(status, message) { super(message); this.status = status; }
}

async function api(method, path, body) {
  const opts = { method, credentials: 'same-origin', headers: { 'X-SBD-Request': '1', Accept: 'application/json' } };
  if (body !== undefined) {
    opts.headers['Content-Type'] = 'application/json';
    opts.body = JSON.stringify(body);
  }
  let res;
  try {
    res = await fetch('/api' + path, opts);
  } catch {
    throw new ApiError(0, 'Sem conexão com o servidor');
  }
  let data = null;
  try { data = await res.json(); } catch { /* sem corpo */ }
  if (!res.ok) {
    const msg = (data && data.error) || `Erro ${res.status}`;
    if (res.status === 401 && !path.startsWith('/auth/')) {
      stopPolling();
      boot();
    }
    throw new ApiError(res.status, msg);
  }
  return data;
}

// ───────────────────────── formatação (src/ui.rs) ─────────────────────────

const now = () => new Date(Date.now() + S.skew);
const parseDate = (s) => (s ? new Date(s) : null);

function fmtDate(d) {
  if (!d) return '—';
  const p = (n) => String(n).padStart(2, '0');
  return `${p(d.getDate())}/${p(d.getMonth() + 1)}/${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function timeAgo(d) {
  if (!d) return 'nunca';
  const s = Math.round((now() - d) / 1000);
  const a = Math.abs(s);
  let txt;
  if (a <= 44) return 'agora mesmo';
  if (a < 3600) txt = `${Math.max(1, Math.floor(a / 60))} min`;
  else if (a < 86400) txt = `${Math.floor(a / 3600)} h`;
  else if (a < 2592000) txt = `${Math.floor(a / 86400)} d`;
  else return fmtDate(d);
  return s < 0 ? `em ${txt}` : `há ${txt}`;
}

function fmtInterval(m) {
  if (m % 1440 === 0) return `A cada ${m / 1440} ${m === 1440 ? 'dia' : 'dias'}`;
  if (m % 60 === 0) return `A cada ${m / 60} h`;
  return `A cada ${m} min`;
}

const HEALTH = {
  syncing: ['Sincronizando', BLUE],
  offline: ['Offline', AMBER],
  error: ['Erro', RED],
  paused: ['Pausado', GRAY],
  online: ['Online', GREEN],
  pending: ['Pendente', GRAY],
};
const healthLabel = (r) => (HEALTH[r.health] || HEALTH.pending)[0];
const healthColor = (r) => (HEALTH[r.health] || HEALTH.pending)[1];

const EVENT_COLOR = { clone: GREEN, pull: GREEN, offline: AMBER, error: RED, added: BLUE, removed: GRAY };

function nextRun(r) {
  if (r.paused) return null;
  const t = parseDate(r.last_attempt);
  return t ? new Date(t.getTime() + r.interval_minutes * 60000) : now();
}

const firstLine = (s) => (s || '').split('\n').map((l) => l.trim()).find((l) => l) || '';
const repos = () => (S.data ? S.data.repos : []);
const repoById = (id) => repos().find((r) => r.id === id);

/** Mesmas regras de store::name_from_url e store::folder_name. */
function nameFromUrl(url) {
  const t = url.trim().replace(/\/+$/, '').replace(/\.git$/, '');
  const parts = t.split(/[/:\\]/);
  return parts[parts.length - 1] || 'repositorio';
}
function folderName(name) {
  // eslint-disable-next-line no-control-regex
  let s = name.replace(/[\x00-\x1f\x7f<>:"/\\|?*]/g, '-').replace(/^[.\s]+|[.\s]+$/g, '');
  if (!s) return 'repositorio';
  const stem = s.split('.')[0].trim().toUpperCase();
  if (/^(CON|PRN|AUX|NUL)$/.test(stem) || /^(COM|LPT)\d$/.test(stem)) return '_' + s;
  return s;
}
function joinPath(root, leaf) {
  const sep = root.includes('\\') && !root.includes('/') ? '\\' : '/';
  return root.endsWith('/') || root.endsWith('\\') ? root + leaf : root + sep + leaf;
}

async function copyText(text) {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch { /* tenta o método antigo */ }
  const ta = h('textarea', { readonly: true, style: { position: 'fixed', top: '-1000px', opacity: '0' } });
  ta.value = text;
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch { ok = false; }
  ta.remove();
  return ok;
}

// ───────────────────────── toast ─────────────────────────

function toast(msg, error) {
  let el = $('#toast');
  if (!el) {
    el = h('div', { id: 'toast', role: 'status', 'aria-live': 'polite' });
    document.body.appendChild(el);
  }
  el.className = 'toast' + (error ? ' error' : '');
  el.textContent = msg;
  el.classList.remove('hidden');
  clearTimeout(S.toastTimer);
  S.toastTimer = setTimeout(() => el.classList.add('hidden'), error ? 6000 : 3000);
}

// ───────────────────────── início ─────────────────────────

async function boot() {
  closeModal();
  S.drawer = null;
  const root = $('#app');
  try {
    S.auth = await api('GET', '/auth/status');
  } catch (e) {
    clear(root).appendChild(h('div', { class: 'boot' }, e.message, ' — ', button('Tentar de novo', '', boot)));
    return;
  }
  if (!S.auth.configured) renderSetup();
  else if (!S.auth.authenticated) renderLogin();
  else startApp();
}

// ───────────────────────── configuração do acesso ─────────────────────────

/** Escolha entre "usuário e senha" e "sem senha", com o aviso de segurança. */
function accessFields(opts) {
  const st = { mode: opts.mode || 'password' };
  const user = h('input', { class: 'input', autocomplete: 'username', maxlength: 64, value: opts.username || '', placeholder: 'admin' });
  const pass = h('input', { class: 'input', type: 'password', autocomplete: 'new-password', maxlength: 256 });
  const pass2 = h('input', { class: 'input', type: 'password', autocomplete: 'new-password', maxlength: 256 });
  const risk = h('input', { type: 'checkbox' });

  const optPass = h('button', { type: 'button', class: 'mode-option', onclick: () => setMode('password') },
    h('span', { class: 'radio' }),
    h('span', { class: 'col', style: { gap: '2px' } },
      label('Usuário e senha', 'medium'), small('Recomendado. Só quem souber a senha acessa o painel.')));
  const optOpen = h('button', { type: 'button', class: 'mode-option', onclick: () => setMode('open') },
    h('span', { class: 'radio' }),
    h('span', { class: 'col', style: { gap: '2px' } },
      label('Sem senha', 'medium'), small('Qualquer pessoa que acessar o endereço controla o painel.')));

  const passBox = h('div', { class: 'col', style: { gap: '12px' } },
    h('label', { class: 'field' }, small('Usuário'), user),
    h('div', { class: 'two row', style: { alignItems: 'stretch', gap: '12px' } },
      h('label', { class: 'field grow' }, small('Senha (mín. 8 caracteres)'), pass),
      h('label', { class: 'field grow' }, small('Confirmar senha'), pass2)));

  const openBox = h('div', { class: 'warn-box' },
    h('span', { class: 'title' }, '⚠ Painel sem senha não é seguro'),
    h('ul', null,
      h('li', null, 'Qualquer pessoa que alcance este endereço pode cadastrar, alterar e remover repositórios — inclusive apagar as cópias locais do disco.'),
      h('li', null, 'Também pode fazer o servidor clonar qualquer URL e escolher em que pasta gravar.'),
      h('li', null, 'Use só numa rede isolada e confiável, ou com o servidor escutando em 127.0.0.1 (acesso por túnel SSH).')),
    h('label', { class: 'check' }, risk, h('span', null, 'Entendo os riscos e quero deixar o painel sem senha.')));

  function setMode(m) {
    st.mode = m;
    optPass.classList.toggle('active', m === 'password');
    optOpen.classList.toggle('active', m === 'open');
    optPass.setAttribute('aria-pressed', String(m === 'password'));
    optOpen.setAttribute('aria-pressed', String(m === 'open'));
    passBox.classList.toggle('hidden', m !== 'password');
    openBox.classList.toggle('hidden', m !== 'open');
  }
  setMode(st.mode);

  return {
    el: h('div', { class: 'col', style: { gap: '12px' } },
      h('div', { class: 'col', style: { gap: '8px' } }, optPass, optOpen), passBox, openBox),
    focus: () => (st.mode === 'password' ? user : optOpen).focus(),
    /** Monta o corpo da requisição ou devolve a mensagem de erro. */
    read() {
      if (st.mode === 'open') {
        if (!risk.checked) return { error: 'Marque a confirmação de que entende os riscos.' };
        return { body: { mode: 'open', accept_risk: true } };
      }
      const u = user.value.trim();
      if (!u) return { error: 'Informe o usuário.' };
      if (/\s/.test(u)) return { error: 'O usuário não pode ter espaços.' };
      if ([...pass.value].length < 8) return { error: 'A senha precisa ter pelo menos 8 caracteres.' };
      if (pass.value !== pass2.value) return { error: 'As senhas não conferem.' };
      return { body: { mode: 'password', username: u, password: pass.value } };
    },
  };
}

function authCard(title, sub, body, foot) {
  return h('div', { class: 'auth-screen' },
    h('div', { class: 'auth-card panel' },
      h('div', { class: 'body' },
        h('div', { class: 'brand', style: { padding: '0' } },
          h('span', { class: 'logo' }), h('span', { class: 'name' }, 'SaveBeforeDeath'), tag('Web')),
        h('div', { class: 'col', style: { gap: '4px' } }, h('h1', null, title), small(sub)),
        body),
      h('div', { class: 'foot' }, foot)));
}

function renderSetup() {
  const params = new URLSearchParams(location.search);
  const preset = params.get('code') || '';
  if (preset) history.replaceState(null, '', location.pathname);

  const code = h('input', {
    class: 'input mono', autocomplete: 'one-time-code', spellcheck: 'false', maxlength: 16,
    placeholder: 'XXXX-XXXX', value: preset, style: { textTransform: 'uppercase', letterSpacing: '0.08em' },
  });
  const access = accessFields({ mode: 'password' });
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const submit = button('Salvar e entrar', 'primary', save);

  async function save() {
    err.classList.add('hidden');
    if (!code.value.trim()) return showErr('Informe o código de configuração.');
    const r = access.read();
    if (r.error) return showErr(r.error);
    submit.disabled = true;
    submit.textContent = 'Salvando…';
    try {
      await api('POST', '/auth/setup', Object.assign({ code: code.value }, r.body));
      toast(r.body.mode === 'open' ? 'Painel configurado sem senha' : 'Acesso configurado');
      boot();
    } catch (e) {
      showErr(e.message);
    } finally {
      submit.disabled = false;
      submit.textContent = 'Salvar e entrar';
    }
  }
  function showErr(m) { err.textContent = m; err.classList.remove('hidden'); }

  const body = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save(); } },
    h('label', { class: 'field' },
      small('Código de configuração'), code,
      small('Aparece no terminal onde o servidor foi iniciado (sbdeath web) e no arquivo web-setup-code da pasta de dados.')),
    h('div', { class: 'col', style: { gap: '6px' } }, small('Como proteger o painel'), access.el),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  clear($('#app')).appendChild(authCard('Configurar acesso',
    'Primeiro acesso a este servidor. Defina quem pode gerenciar os repositórios por aqui.', body, submit));
  (preset ? access : { focus: () => code.focus() }).focus();
}

function renderLogin() {
  const user = h('input', { class: 'input', autocomplete: 'username', maxlength: 64 });
  const pass = h('input', { class: 'input', type: 'password', autocomplete: 'current-password', maxlength: 256 });
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const submit = button('Entrar', 'primary', login);

  async function login() {
    err.classList.add('hidden');
    if (!user.value.trim() || !pass.value) {
      err.textContent = 'Informe usuário e senha.';
      err.classList.remove('hidden');
      return;
    }
    submit.disabled = true;
    submit.textContent = 'Entrando…';
    try {
      await api('POST', '/auth/login', { username: user.value.trim(), password: pass.value });
      boot();
    } catch (e) {
      err.textContent = e.message;
      err.classList.remove('hidden');
      pass.value = '';
      pass.focus();
    } finally {
      submit.disabled = false;
      submit.textContent = 'Entrar';
    }
  }

  const body = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); login(); } },
    h('label', { class: 'field' }, small('Usuário'), user),
    h('label', { class: 'field' }, small('Senha'), pass),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  clear($('#app')).appendChild(authCard('Entrar', 'Painel de gerenciamento do SaveBeforeDeath neste servidor.', body, submit));
  user.focus();
}

// ───────────────────────── app ─────────────────────────

async function startApp() {
  S.sig = '';
  renderShell();
  await refresh(true);
  schedulePoll();
}

function schedulePoll() {
  stopPolling();
  S.pollTimer = setTimeout(async () => {
    await refresh(false);
    if (S.pollTimer !== null) schedulePoll();
  }, document.hidden ? 10000 : 2000);
}

function stopPolling() {
  clearTimeout(S.pollTimer);
  S.pollTimer = null;
}

document.addEventListener('visibilitychange', () => {
  if (!document.hidden && S.pollTimer !== null) { refresh(false); schedulePoll(); }
});

async function refresh(force) {
  try {
    const data = await api('GET', '/snapshot');
    S.skew = new Date(data.server.now).getTime() - Date.now();
    S.data = data;
    // Só redesenha quando algo mudou (ou a cada 30 s, para os "há X min").
    const sig = JSON.stringify([data.repos, data.activity.slice(0, 20).map((e) => e.id), data.auth, data.server.git,
      data.settings, Math.floor(Date.now() / 30000)]);
    if (force || sig !== S.sig) {
      S.sig = sig;
      renderDynamic();
    }
  } catch (e) {
    if (e.status !== 401) setOfflineBanner(e.message);
  }
}

function go(view) {
  S.view = view;
  S.drawer = null;
  S.sidebarOpen = false;
  renderShell();
  renderDynamic();
  $('.content').scrollTop = 0;
}

// ── estrutura ──

const TITLES = { repos: 'Todos os repositórios', activity: 'Atividade', offline: 'Offline', settings: 'Configurações' };

function renderShell() {
  const nav = (view, title) => h('button', {
    type: 'button', class: 'nav' + (S.view === view ? ' active' : ''), 'data-view': view,
    'aria-current': S.view === view ? 'page' : null, onclick: () => go(view),
  }, h('span', null, title), view === 'offline' ? h('span', { class: 'count hidden', id: 'offline-count' }) : null);

  const sidebar = h('aside', { class: 'sidebar' + (S.sidebarOpen ? ' open' : ''), id: 'sidebar' },
    h('div', { class: 'brand' }, h('span', { class: 'logo' }), h('span', { class: 'name' }, 'SaveBeforeDeath'), tag('Web')),
    nav('repos', 'Repositórios'),
    nav('activity', 'Atividade'),
    nav('offline', 'Offline'),
    h('div', { class: 'sep' }),
    nav('settings', 'Configurações'),
    h('div', { class: 'spacer' }),
    h('div', { class: 'panel next' },
      small('Próxima sincronização'),
      label('—', 'clamp1'),
      button('Sincronizar tudo', '', syncAll)),
    h('div', { class: 'status' }, h('span', { class: 'dot lg c-green', id: 'status-dot' }), small('')));
  sidebar.querySelector('.next .label').id = 'next-sync';
  sidebar.querySelector('.status .small').id = 'status-text';

  const top = h('header', { class: 'topbar' },
    h('div', { class: 'row' },
      button(svg(ICONS.menu, 16), 'ghost icon menu-btn', () => toggleSidebar(true), { 'aria-label': 'Menu' }),
      h('span', { class: 'title' }, TITLES[S.view])),
    button('+ Adicionar', '', () => openForm(null)));

  const shell = h('div', { class: 'shell' },
    sidebar,
    S.sidebarOpen ? h('div', { class: 'sidebar-scrim', onclick: () => toggleSidebar(false) }) : null,
    h('div', { class: 'main' },
      top,
      h('div', { id: 'banners' }),
      h('main', { class: 'content', id: 'content' }, pageSkeleton())));
  clear($('#app')).appendChild(shell);
}

function toggleSidebar(open) {
  S.sidebarOpen = open;
  $('#sidebar').classList.toggle('open', open);
  const scrim = $('.sidebar-scrim');
  if (open && !scrim) $('.shell').insertBefore(h('div', { class: 'sidebar-scrim', onclick: () => toggleSidebar(false) }), $('.main'));
  if (!open && scrim) scrim.remove();
}

/** Parte fixa de cada página (com campos que não podem perder o foco). */
function pageSkeleton() {
  if (S.view === 'repos') {
    const chip = (f, t) => h('button', {
      type: 'button', class: 'chip' + (S.filter === f ? ' active' : ''), 'aria-pressed': String(S.filter === f),
      onclick: (e) => {
        S.filter = f;
        for (const c of e.target.parentNode.querySelectorAll('.chip')) {
          c.classList.toggle('active', c === e.target);
          c.setAttribute('aria-pressed', String(c === e.target));
        }
        renderDynamic();
      },
    }, t);
    const layout = (list, t) => h('button', {
      type: 'button', class: S.list === list ? 'active' : '', 'aria-pressed': String(S.list === list),
      onclick: (e) => {
        S.list = list;
        store.set('list', list);
        for (const b of e.target.parentNode.children) b.classList.toggle('active', b === e.target);
        renderDynamic();
      },
    }, t);
    return h('div', { class: 'page' },
      h('div', { class: 'toolbar' },
        h('input', {
          class: 'input search', type: 'search', placeholder: 'Buscar repositórios...', value: S.query, 'aria-label': 'Buscar',
          oninput: (e) => { S.query = e.target.value; renderDynamic(); },
        }),
        chip('all', 'Todos'), chip('online', 'Online'), chip('offline', 'Offline'), chip('error', 'Com erro'), chip('paused', 'Pausados'),
        h('div', { class: 'seg' }, layout(false, 'Grade'), layout(true, 'Lista')),
        button('Sincronizar tudo', 'primary', syncAll)),
      h('div', { id: 'page-body' }));
  }
  if (S.view === 'settings') return h('div', { class: 'page narrow', id: 'page-body' });
  return h('div', { class: 'page' + (S.view === 'activity' ? ' narrow' : ''), id: 'page-body' });
}

/** Tudo o que muda com os dados: contadores, faixas, página e detalhes. */
function renderDynamic() {
  if (!S.data || !$('#content')) return;
  const rs = repos();

  const off = rs.filter((r) => r.remote_online === false).length;
  const count = $('#offline-count');
  count.textContent = String(off);
  count.classList.toggle('hidden', off === 0);

  const next = rs.filter((r) => !r.paused).map((r) => [nextRun(r), r.name]).sort((a, b) => a[0] - b[0])[0];
  $('#next-sync').textContent = !S.data.server.scheduler
    ? 'Agendador desligado'
    : next ? `${next[1]} · ${next[0] <= now() ? 'agora' : timeAgo(next[0])}` : '—';
  const syncing = rs.filter((r) => r.health === 'syncing').length;
  $('#status-dot').className = 'dot lg ' + (syncing ? 'c-blue' : 'c-green');
  $('#status-text').textContent = syncing ? `Sincronizando ${syncing}…` : `Monitorando ${rs.length} repositório(s)`;

  renderBanners();

  // Configurações tem campos: só desenha ao entrar na página (ou depois de salvar).
  const body = $('#page-body');
  if (S.view === 'settings') {
    if (!body.firstChild) renderSettings(body);
  } else {
    const scroll = $('#content').scrollTop;
    clear(body);
    if (S.view === 'repos') renderRepos(body);
    else if (S.view === 'activity') renderActivity(body);
    else renderOffline(body);
    $('#content').scrollTop = scroll;
  }
  renderDrawer();
}

function renderBanners() {
  const box = clear($('#banners'));
  if (S.data.auth.mode === 'open') {
    box.appendChild(h('div', { class: 'banner amber' },
      h('span', { class: 'dot lg c-amber' }),
      h('div', { class: 'grow' },
        label('Acesso sem senha', 'strong'),
        small('Qualquer pessoa que alcance este endereço pode gerenciar e apagar os repositórios.')),
      button('Definir senha', 'primary', () => openAccessForm('password'))));
  }
  if (!S.data.server.git) {
    box.appendChild(h('div', { class: 'banner red' },
      h('span', { class: 'dot lg c-red' }),
      h('div', { class: 'grow' },
        label('Git não encontrado no servidor', 'strong'),
        small('Instale o git (ex.: sudo apt install git). As sincronizações ficam paradas até lá.')),
      button('Verificar novamente', '', checkGit)));
  }
}

function setOfflineBanner(msg) {
  const box = $('#banners');
  if (!box || box.querySelector('.conn')) return;
  box.appendChild(h('div', { class: 'banner red conn' },
    h('span', { class: 'dot lg c-red' }),
    h('div', { class: 'grow' }, label('Sem conexão com o servidor', 'strong'), small(msg))));
}

async function checkGit() {
  try {
    const r = await api('POST', '/git/check');
    toast(r.git ? `Git encontrado: ${r.git}` : 'Git ainda não encontrado', !r.git);
    refresh(true);
  } catch (e) { toast(e.message, true); }
}

// ── ações ──

async function syncAll() {
  try {
    const r = await api('POST', '/sync-all');
    toast(r.count === 0 ? 'Nenhum repositório ativo' : `Sincronizando ${r.count} repositório(s)…`);
    setTimeout(() => refresh(false), 400);
  } catch (e) { toast(e.message, true); }
}

async function syncNow(id) {
  const r = repoById(id);
  if (r) { r.status = 'syncing'; r.health = 'syncing'; renderDynamic(); }
  try {
    await api('POST', `/repos/${encodeURIComponent(id)}/sync`);
    setTimeout(() => refresh(false), 400);
  } catch (e) { toast(e.message, true); refresh(true); }
}

async function setPaused(id, paused) {
  try {
    await api('PATCH', `/repos/${encodeURIComponent(id)}`, { paused });
    toast(paused ? 'Sincronização pausada' : 'Sincronização retomada');
    refresh(true);
  } catch (e) { toast(e.message, true); }
}

function openDrawer(id) {
  S.drawer = id;
  renderDrawer();
}

// ── páginas ──

function matches(r) {
  const q = S.query.trim().toLowerCase();
  if (q && !r.name.toLowerCase().includes(q) && !r.url.toLowerCase().includes(q)) return false;
  switch (S.filter) {
    case 'online': return r.remote_online === true;
    case 'offline': return r.remote_online === false;
    case 'error': return r.health === 'error';
    case 'paused': return r.paused;
    default: return true;
  }
}

function renderRepos(body) {
  const rs = repos();
  const filtered = rs.filter(matches);
  const cards = h('div', { class: 'cards' + (S.list ? ' list' : '') }, filtered.map(card));
  if (filtered.length === 0 && rs.length > 0) {
    cards.appendChild(h('div', { class: 'panel', style: { padding: '24px', width: '100%' } }, small('Nenhum repositório corresponde à busca.')));
  }
  if (!S.query.trim() && S.filter === 'all') {
    cards.appendChild(h('button', { type: 'button', class: 'add-card', onclick: () => openForm(null) }, label('+ Adicionar repositório')));
  }
  const recent = S.data.activity.slice(0, 6);
  append(body, [h('div', { class: 'columns' },
    h('div', { class: 'side-col' },
      h('h2', { class: 'section-title' }, 'Visão geral'), overview(),
      h('h2', { class: 'section-title' }, 'Alertas'), alerts(),
      h('h2', { class: 'section-title' }, 'Atividade recente'),
      h('div', { class: 'panel' }, recent.length ? recent.map(feedItem) : empty('Clones e novos commits aparecem aqui.'))),
    h('div', { class: 'main-col' }, h('h2', { class: 'section-title' }, 'Repositórios'), cards))]);
}

function overview() {
  const rs = repos();
  const since = new Date(now().getTime() - 86400000);
  const stat = (t, color, v, total) => {
    const pct = total === null ? (v > 0 ? 1 : 0) : total === 0 ? 0 : Math.min(1, v / total);
    return h('div', { class: 'stat' },
      h('span', { class: 'bar' }, h('span', { class: 'c-' + color, style: { width: (pct * 100).toFixed(1) + '%' } })),
      label(t, 'grow muted'),
      label(total === null ? String(v) : `${v} / ${total}`));
  };
  const pulled = S.data.activity
    .filter((e) => (e.kind === 'pull' || e.kind === 'clone') && new Date(e.at) >= since)
    .reduce((n, e) => n + (e.commits || 0), 0);
  return h('div', { class: 'panel' },
    h('div', { class: 'panel-head' }, small('Últimas 24 horas'), button('Adicionar', 'primary', () => openForm(null))),
    stat('Online', GREEN, rs.filter((r) => r.remote_online === true).length, rs.length),
    stat('Offline', AMBER, rs.filter((r) => r.remote_online === false).length, rs.length),
    stat('Com erro', RED, rs.filter((r) => r.health === 'error').length, rs.length),
    stat('Verificados', BLUE, rs.filter((r) => r.last_attempt && new Date(r.last_attempt) >= since).length, rs.length),
    stat('Commits puxados', BLUE, pulled, null));
}

function alerts() {
  const rs = repos();
  const problems = rs.filter((r) => r.remote_online === false || r.health === 'error');
  if (!problems.length) {
    return h('div', { class: 'panel' }, empty(rs.length
      ? 'Tudo certo — todos os remotos responderam ao último fetch.'
      : 'Você será alertado quando um repositório ficar offline ou falhar.'));
  }
  return h('div', { class: 'panel' }, problems.map((r) => h('button', { type: 'button', class: 'alert-item', onclick: () => openDrawer(r.id) },
    h('span', { class: 'dot c-' + (r.remote_online === false ? AMBER : RED) }),
    h('span', { class: 'body' },
      label(r.name, 'medium'),
      small(r.remote_online === false ? `Offline ${timeAgo(parseDate(r.offline_since))}` : firstLine(r.last_error), 'clamp2')))));
}

function feedItem(e) {
  const known = !!repoById(e.repo_id);
  return h(known ? 'button' : 'div', { type: known ? 'button' : null, class: 'feed-item', onclick: known ? () => openDrawer(e.repo_id) : null, style: known ? null : { cursor: 'default' } },
    h('span', { class: 'dot c-' + (EVENT_COLOR[e.kind] || GRAY) }),
    h('span', { class: 'body' }, label(e.repo_name, 'medium'), small(e.message, 'clamp2')),
    small(timeAgo(parseDate(e.at))));
}

/** Card no estilo do dashboard da Vercel (views::card). */
function card(r) {
  const color = healthColor(r);
  const mark = { syncing: '…', online: '✓', offline: '!', error: '!' }[r.health] || '↻';
  const branch = r.current_branch || r.branch || '—';
  const hash = r.last_commit ? ` · ${r.last_commit.short_hash}` : '';
  const synced = r.last_sync ? `sincronizado ${timeAgo(parseDate(r.last_sync))}` : 'nunca sincronizado';
  const commitMsg = r.last_commit ? r.last_commit.message : r.status === 'syncing' ? 'Clonando repositório…' : 'Aguardando primeira sincronização';

  let problem = null;
  if (r.remote_online === false) {
    const seen = r.last_seen_online ? `último contato ${timeAgo(parseDate(r.last_seen_online))}` : 'remoto nunca respondeu';
    problem = h('span', { class: 'small clamp2 t-amber' }, `Offline ${timeAgo(parseDate(r.offline_since))} · ${seen}`);
  } else if (r.health === 'error') {
    problem = h('span', { class: 'small clamp2 t-red' }, firstLine(r.last_error));
  }

  const el = h('div', {
    class: 'card' + (r.health === 'offline' ? ' offline' : '') + (r.paused ? ' paused' : ''),
    role: 'button', tabindex: '0', 'aria-label': `${r.name}: ${healthLabel(r)}`,
    onclick: () => openDrawer(r.id),
    onkeydown: (e) => { if (e.target === el && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); openDrawer(r.id); } },
  },
    h('div', { class: 'card-head' },
      badge(r.source.provider, 32),
      h('div', { class: 'grow col' },
        h('span', { class: 'clamp1', style: { fontSize: '14px', fontWeight: '600' } }, r.name),
        small(r.source.label, 'clamp1')),
      h('button', {
        type: 'button', class: 'sync-btn t-' + color, title: 'Sincronizar agora', 'aria-label': `Sincronizar ${r.name} agora`,
        onclick: (e) => { e.stopPropagation(); syncNow(r.id); },
      }, mark)),
    label(commitMsg, 'clamp1'),
    h('div', { class: 'meta' }, svg(ICONS.branch, 12), small(`${branch}${hash} · ${synced}`, 'clamp1')),
    problem,
    h('div', { class: 'tags' },
      pill(healthLabel(r), color),
      r.paused && r.health !== 'paused' ? tag('Pausado') : null,
      r.last_commit ? tag(`Último commit ${timeAgo(parseDate(r.last_commit.date))}`) : null,
      tag(fmtInterval(r.interval_minutes))));
  return el;
}

function pageHeader(title, sub) {
  return h('div', { class: 'page-header' }, h('h1', null, title), h('p', null, sub));
}

function renderActivity(body) {
  const items = S.data.activity;
  append(body, [
    pageHeader('Atividade', 'Clones, novos commits puxados, erros e repositórios que ficaram offline.'),
    h('div', { class: 'panel' }, items.length ? items.map(feedItem) : empty('Nenhuma atividade ainda.')),
  ]);
}

function renderOffline(body) {
  const list = repos().filter((r) => r.remote_online === false);
  append(body, [
    pageHeader('Offline', 'Repositórios cujo remoto não respondeu ao último git fetch. A cópia local continua preservada.'),
    h('div', { class: 'cards' + (S.list ? ' list' : '') },
      list.length ? list.map(card) : h('div', { class: 'panel', style: { width: '100%' } }, empty('✓ Nenhum repositório offline.'))),
  ]);
}

// ── configurações ──

function setting(title, desc, actions, extraClass) {
  return h('div', { class: 'setting' + (extraClass ? ' ' + extraClass : '') },
    h('div', { class: 'info' }, label(title, 'medium'), desc),
    actions ? h('div', { class: 'actions' }, actions) : null);
}

function renderSettings(body) {
  const d = S.data;
  const st = d.settings;
  const dirInput = h('input', { class: 'input mono', value: st.repos_dir, spellcheck: 'false', 'aria-label': 'Pasta dos repositórios' });
  const saveDir = async (value) => {
    try {
      await api('PUT', '/settings', { repos_dir: value });
      toast('Configuração salva');
      await refresh(true);
      rerenderSettings();
    } catch (e) { toast(e.message, true); }
  };
  const copyBtn = (text, what) => button('Copiar', '', async () => toast(await copyText(text) ? `${what} copiado` : 'Não foi possível copiar', false));

  const auth = d.auth;
  const accessDesc = auth.mode === 'open'
    ? h('div', { class: 'col', style: { gap: '4px' } },
      h('span', { class: 'small t-amber' }, '⚠ Sem senha: qualquer pessoa que alcance este endereço controla o painel.'),
      small('Recomendado: defina um usuário e uma senha.'))
    : h('div', { class: 'col', style: { gap: '4px' } },
      small(`Protegido por usuário e senha. Conectado como ${auth.username || '—'}.`),
      small('Sessões expiram após 12 h sem uso. Esqueceu a senha? No servidor, rode: sbdeath web reset'));

  append(body, [
    pageHeader('Configurações', 'Este painel controla o SaveBeforeDeath instalado neste servidor. Nada sai daqui além do próprio git fetch.'),
    h('div', { class: 'panel' },
      setting('Pasta dos repositórios',
        h('div', { class: 'col', style: { gap: '8px' } },
          small(`Novos repositórios são clonados aqui. Os já cadastrados continuam onde estão.${st.repos_dir_is_default ? ' (padrão)' : ''}`),
          h('form', { class: 'row', onsubmit: (e) => { e.preventDefault(); saveDir(dirInput.value); } },
            dirInput, h('button', { type: 'submit', class: 'btn primary' }, 'Salvar'),
            st.repos_dir_is_default ? null : button('Usar padrão', '', () => saveDir('')))),
        null, 'stack'),
      setting('Acesso ao painel', accessDesc, [
        auth.mode === 'open'
          ? button('Definir senha', 'primary', () => openAccessForm('password'))
          : button('Alterar acesso…', '', () => openAccessForm('password')),
        auth.mode === 'password' ? button('Sair', '', logout) : null,
      ]),
      setting('Sincronização automática',
        small(d.server.scheduler
          ? 'Ligada: enquanto o sbdeath web estiver rodando, a cada 10 s ele verifica quais repositórios venceram o intervalo e executa git fetch.'
          : 'Desligada (--no-scheduler): os repositórios só sincronizam pelo botão "Sincronizar", pelo app desktop ou por sbdeath sync.'),
        null),
      setting('Dados do aplicativo', h('span', { class: 'mono muted' }, st.data_dir), copyBtn(st.data_dir, 'Caminho')),
      setting('Como funciona',
        small('Se o fetch falhar, o repositório é marcado como offline e a cópia local é preservada. Se funcionar, aplica os commits com git merge --ff-only (nunca sobrescreve mudanças locais).'),
        null),
      setting('Versão',
        small(`SaveBeforeDeath ${d.server.version} · ${d.server.git || 'git não encontrado'}`),
        button('Verificar git', '', checkGit))),
  ]);
}

function rerenderSettings() {
  if (S.view !== 'settings') return;
  renderSettings(clear($('#page-body')));
}

async function logout() {
  try { await api('POST', '/auth/logout'); } catch { /* sai mesmo assim */ }
  stopPolling();
  S.data = null;
  boot();
}

// ───────────────────────── camadas ─────────────────────────

function closeModal() {
  if (S.modal) { S.modal.remove(); S.modal = null; }
}

function showModal(el, focusEl) {
  closeModal();
  S.modal = el;
  document.body.appendChild(el);
  if (focusEl) setTimeout(() => focusEl.focus(), 0);
}

function modalShell(content, foot, sizeClass) {
  return h('div', { class: 'layer', style: { zIndex: '20' } },
    h('div', { class: 'scrim', onclick: closeModal }),
    h('div', { class: 'modal-wrap' },
      h('div', { class: 'modal' + (sizeClass ? ' ' + sizeClass : ''), role: 'dialog', 'aria-modal': 'true' },
        h('div', { class: 'body' }, content),
        h('div', { class: 'foot' }, foot))));
}

document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (S.modal) closeModal();
  else if (S.drawer) { S.drawer = null; renderDrawer(); }
  else if (S.sidebarOpen) toggleSidebar(false);
});

// ── detalhes (dialogs::drawer) ──

function kv(k, v) {
  return h('div', { class: 'kv' }, h('span', { class: 'k' }, k), h('div', { class: 'v' }, v));
}

function renderDrawer() {
  let layer = $('#drawer');
  const r = S.drawer ? repoById(S.drawer) : null;
  if (!r) {
    if (layer) layer.remove();
    if (S.drawer && S.data) S.drawer = null;
    return;
  }
  const scroll = layer ? layer.querySelector('.drawer').scrollTop : 0;
  if (layer) layer.remove();

  const section = (title, ...kids) => h('div', { class: 'section' }, h('div', { class: 'section-label' }, title), kids);
  const next = nextRun(r);
  const nextTxt = next === null ? 'Pausado' : next <= now() ? 'agora' : timeAgo(next);
  const remote = r.remote_online === true ? 'Respondendo ao fetch'
    : r.remote_online === false ? `Inacessível ${timeAgo(parseDate(r.offline_since))}` : 'Ainda não verificado';
  const events = S.data.activity.filter((e) => e.repo_id === r.id).slice(0, 15);
  const c = r.last_commit;

  layer = h('div', { class: 'layer', id: 'drawer' },
    h('div', { class: 'scrim', onclick: () => { S.drawer = null; renderDrawer(); } }),
    h('aside', { class: 'drawer', role: 'dialog', 'aria-modal': 'true', 'aria-label': `Detalhes de ${r.name}` },
      h('div', { class: 'head' },
        badge(r.source.provider, 36),
        h('div', { class: 'grow col' },
          h('span', { style: { fontSize: '17px', fontWeight: '600' } }, r.name),
          small(`${r.source.provider_label} · ${r.source.label}`)),
        button('✕', '', () => { S.drawer = null; renderDrawer(); }, { 'aria-label': 'Fechar' })),
      h('div', { class: 'actions' },
        button('Sincronizar agora', 'primary', () => syncNow(r.id)),
        button(r.paused ? 'Retomar' : 'Pausar', '', () => setPaused(r.id, !r.paused)),
        button('Editar', '', () => openForm(r.id)),
        button('Remover', '', () => openConfirm(r.id))),
      section('STATUS',
        kv('Situação', pill(healthLabel(r), healthColor(r))),
        kv('Remoto', label(remote)),
        kv('Último contato', label(fmtDate(parseDate(r.last_seen_online)))),
        kv('Última sincronização', label(fmtDate(parseDate(r.last_sync)))),
        kv('Próxima', label(`${nextTxt} · ${fmtInterval(r.interval_minutes)}`)),
        kv('Commits puxados', label(String(r.total_pulled))),
        r.last_error ? h('div', { class: 'errbox mono' }, r.last_error) : null),
      section('REPOSITÓRIO',
        r.description ? kv('Descrição', label(r.description)) : null,
        kv('Origin', h('span', { class: 'mono' }, r.url)),
        kv('Branch', label(r.current_branch || r.branch || 'padrão do remoto')),
        kv('Pasta local', h('div', { class: 'col', style: { gap: '4px', alignItems: 'flex-start' } },
          h('span', { class: 'mono' }, r.path),
          button('Copiar', '', async () => toast(await copyText(r.path) ? 'Caminho copiado' : 'Não foi possível copiar')))),
        c ? [kv('Último commit', label(c.message)), kv('Autor', label(`${c.author} · ${timeAgo(parseDate(c.date))}`)),
          kv('Hash', h('span', { class: 'mono' }, c.short_hash))] : null,
        kv('Adicionado', label(fmtDate(parseDate(r.created_at))))),
      h('div', { style: { padding: '16px 0' } },
        h('div', { class: 'section-label', style: { padding: '0 20px' } }, 'ATIVIDADE'),
        events.length ? events.map(feedItem) : empty('Nenhuma atividade.'))));
  document.body.insertBefore(layer, S.modal && S.modal.parentNode === document.body ? S.modal : null);
  layer.querySelector('.drawer').scrollTop = scroll;
}

// ── formulário (dialogs::form) ──

function openForm(id) {
  const editing = id ? repoById(id) : null;
  const isEdit = !!editing;
  const f = {
    url: editing ? editing.url : '',
    name: editing ? editing.name : '',
    nameTouched: isEdit,
    description: editing ? editing.description : null,
    branch: editing ? editing.branch || '' : '',
    parent: '',
    interval: editing ? editing.interval_minutes : 15,
    lookup: { state: 'idle' },
    seq: 0,
    lastUrl: '',
    busy: false,
  };
  const knownIntervals = INTERVALS.map((i) => i[0]);
  if (!knownIntervals.includes(f.interval)) INTERVALS.push([f.interval, fmtInterval(f.interval).replace('A cada ', '')]);

  const urlIn = h('input', { class: 'input mono', placeholder: 'https://github.com/usuario/projeto.git', value: f.url, spellcheck: 'false' });
  const nameIn = h('input', { class: 'input', placeholder: 'Gerado a partir da URL', value: f.name });
  const pathIn = h('input', {
    class: 'input mono', spellcheck: 'false',
    placeholder: isEdit ? '' : 'Pasta padrão', value: isEdit ? editing.path : '', readonly: isEdit,
  });
  const remoteBox = h('div');
  const branchBox = h('div');
  const target = small('');
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const intervalBox = h('div', { class: 'choices' });
  const submit = button(isEdit ? 'Salvar' : 'Adicionar', 'primary', save);

  function renderIntervals() {
    clear(intervalBox);
    for (const [m, t] of INTERVALS) {
      intervalBox.appendChild(h('button', {
        type: 'button', class: 'choice' + (f.interval === m ? ' active' : ''), 'aria-pressed': String(f.interval === m),
        onclick: () => { f.interval = m; renderIntervals(); },
      }, t));
    }
  }

  function renderTarget() {
    if (isEdit) return;
    const root = pathIn.value.trim() || S.data.settings.repos_dir;
    const n = nameIn.value.trim() || nameFromUrl(urlIn.value);
    target.textContent = `Será clonado em: ${joinPath(root, folderName(n))}`;
  }

  function renderBranch() {
    clear(branchBox);
    const info = f.lookup.state === 'done' ? f.lookup.info : null;
    if (info && info.branches.length) {
      const choice = (value, text) => h('button', {
        type: 'button', class: 'choice' + (f.branch === value ? ' active' : ''), 'aria-pressed': String(f.branch === value),
        onclick: () => { f.branch = value; renderBranch(); },
      }, text);
      const list = info.branches.slice(0, 60);
      if (f.branch && !info.branches.includes(f.branch)) list.unshift(f.branch);
      append(branchBox, [h('div', { class: 'choices' },
        choice('', 'Padrão do remoto'),
        list.map((b) => choice(b, b === info.default_branch ? `${b} (padrão)` : b)))]);
      if (info.branches.length > 60) branchBox.appendChild(small(`Mostrando 60 de ${info.branches.length} branches.`));
    } else {
      const input = h('input', {
        class: 'input mono', value: f.branch, placeholder: 'Padrão do remoto', spellcheck: 'false',
        oninput: (e) => { f.branch = e.target.value; },
      });
      branchBox.appendChild(input);
    }
  }

  function renderRemote() {
    clear(remoteBox);
    const l = f.lookup;
    if (l.state === 'idle') return;
    if (l.state === 'loading') { remoteBox.appendChild(h('div', { class: 'remote-box' }, small('Consultando origin…'))); return; }
    if (l.state === 'failed') { remoteBox.appendChild(h('div', { class: 'remote-box' }, h('span', { class: 'small t-red' }, l.error))); return; }
    const i = l.info;
    const tags = [];
    if (i.private === true) tags.push('privado');
    if (i.private === false) tags.push('público');
    if (i.archived) tags.push('arquivado');
    if (i.language) tags.push(i.language);
    if (i.stars !== null && i.stars !== undefined) tags.push(`★ ${i.stars}`);
    const title = i.full_name || i.host || i.name;
    const box = h('div', { class: 'remote-box' },
      h('div', { class: 'row' }, badge(i.provider, 24), label(title, 'medium grow clamp1'), tag(i.provider_label)),
      i.description ? small(i.description) : null,
      tags.length ? h('div', { class: 'row wrap', style: { gap: '6px' } }, tags.map(tag)) : null,
      i.reachable
        ? h('span', { class: 'small t-green' }, `✓ Acessível · ${i.branches.length} branch(es)${i.default_branch ? ` · padrão: ${i.default_branch}` : ''}${i.branches.length === 0 ? ' · repositório vazio' : ''}`)
        : h('span', { class: 'small t-amber' }, `Não respondeu: ${firstLine(i.error || 'erro desconhecido')}. Dá para cadastrar mesmo assim.`),
      !isEdit && i.registered_as ? h('span', { class: 'small t-amber' }, `Essa origin já está cadastrada como "${i.registered_as}".`) : null);
    remoteBox.appendChild(box);
  }

  let timer = null;
  function inspect(value, delay, keepBranch) {
    value = value.trim();
    if (value === f.lastUrl) return;
    const my = ++f.seq;
    clearTimeout(timer);
    if (value.length < 4 || /\s/.test(value)) {
      f.lastUrl = '';
      f.lookup = { state: 'idle' };
      renderRemote(); renderBranch();
      return;
    }
    timer = setTimeout(async () => {
      if (f.seq !== my) return;
      f.lastUrl = value;
      f.lookup = { state: 'loading' };
      renderRemote();
      try {
        const info = await api('POST', '/inspect', { url: value });
        if (f.seq !== my) return;
        if (!f.nameTouched && info.name) { nameIn.value = info.name; renderTarget(); }
        if (!isEdit) f.description = info.description || null;
        if (!keepBranch && !f.branch && info.default_branch) f.branch = info.default_branch;
        f.lookup = { state: 'done', info };
      } catch (e) {
        if (f.seq !== my) return;
        f.lookup = { state: 'failed', error: e.message };
      }
      renderRemote(); renderBranch();
    }, delay);
  }

  urlIn.addEventListener('input', () => { inspect(urlIn.value, 600, false); renderTarget(); });
  nameIn.addEventListener('input', () => { f.nameTouched = true; renderTarget(); });
  pathIn.addEventListener('input', renderTarget);

  async function save() {
    if (f.busy) return;
    err.classList.add('hidden');
    const body = {
      url: urlIn.value.trim(),
      name: nameIn.value.trim() || null,
      branch: f.branch.trim(),
      interval_minutes: f.interval,
    };
    if (!body.url) { err.textContent = 'Informe a URL do repositório'; err.classList.remove('hidden'); return; }
    f.busy = true;
    submit.disabled = true;
    submit.textContent = 'Salvando…';
    try {
      if (isEdit) {
        body.description = f.description === null || f.description === undefined ? undefined : f.description;
        await api('PATCH', `/repos/${encodeURIComponent(editing.id)}`, body);
        toast('Repositório atualizado');
      } else {
        body.description = f.description || null;
        body.parent_dir = pathIn.value.trim() || null;
        if (!body.branch) body.branch = null;
        await api('POST', '/repos', body);
        toast('Repositório adicionado — clonando…');
      }
      closeModal();
      refresh(true);
    } catch (e) {
      err.textContent = e.message;
      err.classList.remove('hidden');
    } finally {
      f.busy = false;
      submit.disabled = false;
      submit.textContent = isEdit ? 'Salvar' : 'Adicionar';
    }
  }

  const field = (title, content, cls) => h('label', { class: 'field' + (cls ? ' ' + cls : '') }, small(title), content);
  const content = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save(); } },
    h('div', { class: 'col', style: { gap: '4px' } },
      h('h2', null, isEdit ? 'Editar repositório' : 'Adicionar repositório'),
      small(isEdit ? 'Altere a origin, branch ou o intervalo de sincronização.'
        : 'Informe a origin do Git. O repositório será clonado e atualizado periodicamente.')),
    field('URL da origin', urlIn),
    remoteBox,
    h('div', { class: 'two' }, field('Nome', nameIn), field(isEdit ? 'Pasta local' : 'Pasta local (pasta-mãe, opcional)', pathIn)),
    isEdit ? null : target,
    h('div', { class: 'field' }, small('Branch'), branchBox),
    h('div', { class: 'field' }, small('Intervalo'), intervalBox),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  renderIntervals(); renderBranch(); renderTarget();
  showModal(modalShell(content, [button('Cancelar', '', closeModal), submit]), urlIn);
  if (isEdit) inspect(editing.url, 0, true);
}

// ── confirmação de remoção (dialogs::confirm) ──

function openConfirm(id) {
  const r = repoById(id);
  if (!r) return;
  const del = h('input', { type: 'checkbox' });
  const go = button('Remover', 'danger', async () => {
    go.disabled = true;
    try {
      const res = await api('DELETE', `/repos/${encodeURIComponent(id)}?delete_files=${del.checked}`);
      closeModal();
      S.drawer = null;
      toast(del.checked
        ? res.files_deleted ? `Removido e pasta apagada: ${r.name}` : `Removido: ${r.name} (a pasta não foi apagada: não existe ou não é um repositório git)`
        : `Removido: ${r.name}`);
      refresh(true);
    } catch (e) { toast(e.message, true); go.disabled = false; }
  });
  const content = h('div', { class: 'col', style: { gap: '12px' } },
    h('h2', null, 'Remover repositório'),
    small(`"${r.name}" deixará de ser sincronizado. Por padrão a pasta local é mantida.`),
    h('label', { class: 'check' }, del,
      h('span', { class: 'col', style: { gap: '2px' } },
        h('span', null, 'Também apagar a pasta local'),
        h('span', { class: 'mono muted' }, r.path))));
  showModal(modalShell(content, [button('Cancelar', '', closeModal), go], 'sm'));
}

// ── acesso (configurações) ──

function openAccessForm(mode) {
  const current = S.data.auth;
  const needCurrent = current.mode === 'password';
  const cur = h('input', { class: 'input', type: 'password', autocomplete: 'current-password', maxlength: 256 });
  const access = accessFields({ mode, username: current.username || '' });
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const save = button('Salvar', 'primary', async () => {
    err.classList.add('hidden');
    const r = access.read();
    if (r.error) { err.textContent = r.error; err.classList.remove('hidden'); return; }
    if (needCurrent && !cur.value) { err.textContent = 'Informe a senha atual.'; err.classList.remove('hidden'); return; }
    save.disabled = true;
    try {
      await api('POST', '/auth/change', Object.assign({ current_password: needCurrent ? cur.value : null }, r.body));
      closeModal();
      toast(r.body.mode === 'open' ? 'Painel agora está SEM senha' : 'Acesso atualizado', r.body.mode === 'open');
      await refresh(true);
      rerenderSettings();
    } catch (e) {
      err.textContent = e.message;
      err.classList.remove('hidden');
    } finally { save.disabled = false; }
  });
  const content = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save.click(); } },
    h('div', { class: 'col', style: { gap: '4px' } },
      h('h2', null, current.mode === 'open' ? 'Proteger o painel' : 'Alterar acesso'),
      small('As outras sessões abertas serão encerradas.')),
    needCurrent ? h('label', { class: 'field' }, small('Senha atual'), cur) : null,
    access.el,
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));
  showModal(modalShell(content, [button('Cancelar', '', closeModal), save]), needCurrent ? cur : null);
}

boot();
