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
const INTERVALS = [5, 15, 30, 60, 360, 1440];

// ───────────────────────── idioma ─────────────────────────
// Os textos vêm do servidor (/api/i18n), do mesmo catálogo do app e do CLI
// (crates/sbd-core/locales). Mesmas regras do `t!` do Rust: `{nome}` é
// preenchido pelos argumentos, `{{`/`}}` são chaves literais e um objeto
// {one, other…} é um plural escolhido por `count`.

const I = { code: '', iso: 'en', texts: {}, plural: new Intl.PluralRules('en'), datetime: '%Y-%m-%d %H:%M', preference: 'auto', system: '', languages: [] };

async function loadTexts() {
  const d = await api('GET', '/i18n');
  Object.assign(I, {
    code: d.code, iso: d.iso, texts: d.texts, datetime: d.datetime_format,
    preference: d.preference, system: d.system, languages: d.languages,
    plural: new Intl.PluralRules(d.iso),
  });
  document.documentElement.lang = d.iso;
}

/** Traduz `key`; `fallback` só vale antes de os textos carregarem. */
function t(key, args, fallback) {
  let v = I.texts[key];
  if (v === undefined) return fallback !== undefined ? fallback : key;
  if (typeof v === 'object') {
    const n = args && args.count !== undefined ? Number(args.count) : 0;
    v = v[I.plural.select(n)] !== undefined ? v[I.plural.select(n)] : v.other;
  }
  return v.replace(/\{\{|\}\}|\{(\w+)\}/g, (m, name) => {
    if (m === '{{') return '{';
    if (m === '}}') return '}';
    return args && Object.prototype.hasOwnProperty.call(args, name) ? String(args[name]) : m;
  });
}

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
    throw new ApiError(0, t('web.err.offline', null, 'No connection to the server'));
  }
  let data = null;
  try { data = await res.json(); } catch { /* sem corpo */ }
  if (!res.ok) {
    const msg = (data && data.error) || t('web.err.status', { status: res.status }, `Error ${res.status}`);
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

/** Data e hora no formato do idioma (o mesmo `strftime` do app: %d %m %Y %H %M). */
function fmtDate(d) {
  if (!d) return '—';
  const p = (n) => String(n).padStart(2, '0');
  const parts = { d: p(d.getDate()), m: p(d.getMonth() + 1), Y: String(d.getFullYear()), H: p(d.getHours()), M: p(d.getMinutes()) };
  return I.datetime.replace(/%([dmYHM])/g, (_, k) => parts[k]);
}

function timeAgo(d) {
  if (!d) return t('time.never');
  const s = Math.round((now() - d) / 1000);
  const a = Math.abs(s);
  let txt;
  if (a <= 44) return t('time.just_now');
  if (a < 3600) txt = t('time.minutes', { count: Math.max(1, Math.floor(a / 60)) });
  else if (a < 86400) txt = t('time.hours', { count: Math.floor(a / 3600) });
  else if (a < 2592000) txt = t('time.days_short', { count: Math.floor(a / 86400) });
  else return fmtDate(d);
  return s < 0 ? t('time.in', { time: txt }) : t('time.ago', { time: txt });
}

function fmtInterval(m) {
  if (m % 1440 === 0) return t('interval.days', { count: m / 1440 });
  if (m % 60 === 0) return t('interval.hours', { count: m / 60 });
  return t('interval.minutes', { count: m });
}

/** Rótulo curto de um intervalo nos botões do formulário: "15 min", "6 h". */
const intervalChoice = (m) => (m % 60 === 0 ? t('time.hours', { count: m / 60 }) : t('time.minutes', { count: m }));

const HEALTH = {
  syncing: ['health.syncing', BLUE],
  offline: ['health.offline', AMBER],
  error: ['health.error', RED],
  paused: ['health.paused', GRAY],
  online: ['health.online', GREEN],
  pending: ['health.pending', GRAY],
};
const healthLabel = (r) => t((HEALTH[r.health] || HEALTH.pending)[0]);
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
    await loadTexts();
    S.auth = await api('GET', '/auth/status');
  } catch (e) {
    clear(root).appendChild(h('div', { class: 'boot' }, e.message, ' — ', button(t('web.retry', null, 'Retry'), '', boot)));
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
      label(t('web.access.password'), 'medium'), small(t('web.access.password_desc'))));
  const optOpen = h('button', { type: 'button', class: 'mode-option', onclick: () => setMode('open') },
    h('span', { class: 'radio' }),
    h('span', { class: 'col', style: { gap: '2px' } },
      label(t('web.access.open'), 'medium'), small(t('web.access.open_desc'))));

  const passBox = h('div', { class: 'col', style: { gap: '12px' } },
    h('label', { class: 'field' }, small(t('web.form.user')), user),
    h('div', { class: 'two row', style: { alignItems: 'stretch', gap: '12px' } },
      h('label', { class: 'field grow' }, small(t('web.form.password_min', { min: 8 })), pass),
      h('label', { class: 'field grow' }, small(t('web.form.password_confirm')), pass2)));

  const openBox = h('div', { class: 'warn-box' },
    h('span', { class: 'title' }, '⚠ ' + t('web.access.warn_title')),
    h('ul', null,
      h('li', null, t('web.access.warn_1')),
      h('li', null, t('web.access.warn_2')),
      h('li', null, t('web.access.warn_3'))),
    h('label', { class: 'check' }, risk, h('span', null, t('web.access.accept'))));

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
        if (!risk.checked) return { error: t('web.form.err_accept') };
        return { body: { mode: 'open', accept_risk: true } };
      }
      const u = user.value.trim();
      if (!u) return { error: t('web.form.err_user') };
      if (/\s/.test(u)) return { error: t('web.form.err_user_spaces') };
      if ([...pass.value].length < 8) return { error: t('web.form.err_password_short', { min: 8 }) };
      if (pass.value !== pass2.value) return { error: t('web.form.err_mismatch') };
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
  const submit = button(t('web.setup.submit'), 'primary', save);

  async function save() {
    err.classList.add('hidden');
    if (!code.value.trim()) return showErr(t('web.setup.err_code'));
    const r = access.read();
    if (r.error) return showErr(r.error);
    submit.disabled = true;
    submit.textContent = t('form.saving');
    try {
      await api('POST', '/auth/setup', Object.assign({ code: code.value }, r.body));
      toast(r.body.mode === 'open' ? t('web.setup.done_open') : t('web.setup.done'));
      boot();
    } catch (e) {
      showErr(e.message);
    } finally {
      submit.disabled = false;
      submit.textContent = t('web.setup.submit');
    }
  }
  function showErr(m) { err.textContent = m; err.classList.remove('hidden'); }

  const body = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save(); } },
    h('label', { class: 'field' },
      small(t('web.setup.code')), code,
      small(t('web.setup.code_hint'))),
    h('div', { class: 'col', style: { gap: '6px' } }, small(t('web.setup.protect')), access.el),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  clear($('#app')).appendChild(authCard(t('web.setup.title'), t('web.setup.subtitle'), body, submit));
  (preset ? access : { focus: () => code.focus() }).focus();
}

function renderLogin() {
  const user = h('input', { class: 'input', autocomplete: 'username', maxlength: 64 });
  const pass = h('input', { class: 'input', type: 'password', autocomplete: 'current-password', maxlength: 256 });
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const submit = button(t('web.login.submit'), 'primary', login);

  async function login() {
    err.classList.add('hidden');
    if (!user.value.trim() || !pass.value) {
      err.textContent = t('web.login.err_empty');
      err.classList.remove('hidden');
      return;
    }
    submit.disabled = true;
    submit.textContent = t('web.login.busy');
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
      submit.textContent = t('web.login.submit');
    }
  }

  const body = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); login(); } },
    h('label', { class: 'field' }, small(t('web.form.user')), user),
    h('label', { class: 'field' }, small(t('web.form.password')), pass),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  clear($('#app')).appendChild(authCard(t('web.login.submit'), t('web.login.subtitle'), body, submit));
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
    // O idioma foi trocado (pelo app, pelo `sbdeath lang` ou por outra aba): refaz tudo.
    if (data.language && data.language.code !== I.code) {
      await loadTexts();
      renderShell();
      force = true;
    }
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

const TITLES = { repos: 'topbar.all_repos', activity: 'nav.activity', offline: 'nav.offline', settings: 'nav.settings' };

function renderShell() {
  const nav = (view, title) => h('button', {
    type: 'button', class: 'nav' + (S.view === view ? ' active' : ''), 'data-view': view,
    'aria-current': S.view === view ? 'page' : null, onclick: () => go(view),
  }, h('span', null, title), view === 'offline' ? h('span', { class: 'count hidden', id: 'offline-count' }) : null);

  const sidebar = h('aside', { class: 'sidebar' + (S.sidebarOpen ? ' open' : ''), id: 'sidebar' },
    h('div', { class: 'brand' }, h('span', { class: 'logo' }), h('span', { class: 'name' }, 'SaveBeforeDeath'), tag('Web')),
    nav('repos', t('nav.repos')),
    nav('activity', t('nav.activity')),
    nav('offline', t('nav.offline')),
    h('div', { class: 'sep' }),
    nav('settings', t('nav.settings')),
    h('div', { class: 'spacer' }),
    h('div', { class: 'panel next' },
      small(t('sidebar.next_sync')),
      label('—', 'clamp1'),
      button(t('action.sync_all'), '', syncAll)),
    h('div', { class: 'status' }, h('span', { class: 'dot lg c-green', id: 'status-dot' }), small('')));
  sidebar.querySelector('.next .label').id = 'next-sync';
  sidebar.querySelector('.status .small').id = 'status-text';

  const top = h('header', { class: 'topbar' },
    h('div', { class: 'row' },
      button(svg(ICONS.menu, 16), 'ghost icon menu-btn', () => toggleSidebar(true), { 'aria-label': 'Menu' }),
      h('span', { class: 'title' }, t(TITLES[S.view]))),
    button(t('topbar.add'), '', () => openForm(null)));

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
          class: 'input search', type: 'search', placeholder: t('repos.search'), value: S.query, 'aria-label': t('web.search'),
          oninput: (e) => { S.query = e.target.value; renderDynamic(); },
        }),
        chip('all', t('filter.all')), chip('online', t('filter.online')), chip('offline', t('filter.offline')),
        chip('error', t('filter.error')), chip('paused', t('filter.paused')),
        h('div', { class: 'seg' }, layout(false, t('repos.grid')), layout(true, t('repos.list'))),
        button(t('action.sync_all'), 'primary', syncAll)),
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
    ? t('web.scheduler_off')
    : next ? `${next[1]} · ${next[0] <= now() ? t('time.now') : timeAgo(next[0])}` : '—';
  const syncing = rs.filter((r) => r.health === 'syncing').length;
  $('#status-dot').className = 'dot lg ' + (syncing ? 'c-blue' : 'c-green');
  $('#status-text').textContent = syncing ? t('sidebar.syncing', { count: syncing }) : t('sidebar.watching', { count: rs.length });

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
        label(t('web.open_banner.title'), 'strong'),
        small(t('web.open_banner.desc'))),
      button(t('web.set_password'), 'primary', () => openAccessForm('password'))));
  }
  if (!S.data.server.git) {
    box.appendChild(h('div', { class: 'banner red' },
      h('span', { class: 'dot lg c-red' }),
      h('div', { class: 'grow' },
        label(t('web.err.no_git'), 'strong'),
        small(t('web.git_missing_desc'))),
      button(t('gate.retry'), '', checkGit)));
  }
}

function setOfflineBanner(msg) {
  const box = $('#banners');
  if (!box || box.querySelector('.conn')) return;
  box.appendChild(h('div', { class: 'banner red conn' },
    h('span', { class: 'dot lg c-red' }),
    h('div', { class: 'grow' }, label(t('web.err.offline'), 'strong'), small(msg))));
}

async function checkGit() {
  try {
    const r = await api('POST', '/git/check');
    toast(r.git ? t('web.git_found', { version: r.git }) : t('web.git_still_missing'), !r.git);
    refresh(true);
  } catch (e) { toast(e.message, true); }
}

// ── ações ──

async function syncAll() {
  try {
    const r = await api('POST', '/sync-all');
    toast(r.count === 0 ? t('toast.no_active_repos') : t('toast.syncing_repos', { count: r.count }));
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
    toast(paused ? t('toast.paused') : t('toast.resumed'));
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
    cards.appendChild(h('div', { class: 'panel', style: { padding: '24px', width: '100%' } }, small(t('repos.no_match'))));
  }
  if (!S.query.trim() && S.filter === 'all') {
    cards.appendChild(h('button', { type: 'button', class: 'add-card', onclick: () => openForm(null) }, label(t('repos.add_card'))));
  }
  const recent = S.data.activity.slice(0, 6);
  append(body, [h('div', { class: 'columns' },
    h('div', { class: 'side-col' },
      h('h2', { class: 'section-title' }, t('repos.overview')), overview(),
      h('h2', { class: 'section-title' }, t('repos.alerts')), alerts(),
      h('h2', { class: 'section-title' }, t('repos.recent_activity')),
      h('div', { class: 'panel' }, recent.length ? recent.map(feedItem) : empty(t('repos.recent_activity_empty')))),
    h('div', { class: 'main-col' }, h('h2', { class: 'section-title' }, t('nav.repos')), cards))]);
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
    h('div', { class: 'panel-head' }, small(t('overview.last_24h')), button(t('action.add'), 'primary', () => openForm(null))),
    stat(t('health.online'), GREEN, rs.filter((r) => r.remote_online === true).length, rs.length),
    stat(t('health.offline'), AMBER, rs.filter((r) => r.remote_online === false).length, rs.length),
    stat(t('filter.error'), RED, rs.filter((r) => r.health === 'error').length, rs.length),
    stat(t('overview.checked'), BLUE, rs.filter((r) => r.last_attempt && new Date(r.last_attempt) >= since).length, rs.length),
    stat(t('overview.pulled'), BLUE, pulled, null));
}

function alerts() {
  const rs = repos();
  const problems = rs.filter((r) => r.remote_online === false || r.health === 'error');
  if (!problems.length) {
    return h('div', { class: 'panel' }, empty(rs.length
      ? t('alerts.all_good')
      : t('alerts.empty_no_repos')));
  }
  return h('div', { class: 'panel' }, problems.map((r) => h('button', { type: 'button', class: 'alert-item', onclick: () => openDrawer(r.id) },
    h('span', { class: 'dot c-' + (r.remote_online === false ? AMBER : RED) }),
    h('span', { class: 'body' },
      label(r.name, 'medium'),
      small(r.remote_online === false ? t('card.offline_since', { time: timeAgo(parseDate(r.offline_since)) }) : firstLine(r.last_error), 'clamp2')))));
}

function feedItem(e) {
  const known = !!repoById(e.repo_id);
  return h(known ? 'button' : 'div', { type: known ? 'button' : null, class: 'feed-item', onclick: known ? () => openDrawer(e.repo_id) : null, style: known ? null : { cursor: 'default' } },
    h('span', { class: 'dot c-' + (EVENT_COLOR[e.kind] || GRAY) }),
    h('span', { class: 'body' }, label(e.repo_name, 'medium'), small(e.text || e.message, 'clamp2')),
    small(timeAgo(parseDate(e.at))));
}

/** Card no estilo do dashboard da Vercel (views::card). */
function card(r) {
  const color = healthColor(r);
  const mark = { syncing: '…', online: '✓', offline: '!', error: '!' }[r.health] || '↻';
  const branch = r.current_branch || r.branch || '—';
  const hash = r.last_commit ? ` · ${r.last_commit.short_hash}` : '';
  const synced = r.last_sync ? t('card.synced', { time: timeAgo(parseDate(r.last_sync)) }) : t('card.never_synced');
  const commitMsg = r.last_commit ? r.last_commit.message : r.status === 'syncing' ? t('card.cloning') : t('card.waiting_first_sync');

  let problem = null;
  if (r.remote_online === false) {
    const seen = r.last_seen_online ? t('card.last_contact', { time: timeAgo(parseDate(r.last_seen_online)) }) : t('card.never_responded');
    problem = h('span', { class: 'small clamp2 t-amber' }, `${t('card.offline_since', { time: timeAgo(parseDate(r.offline_since)) })} · ${seen}`);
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
        type: 'button', class: 'sync-btn t-' + color, title: t('drawer.sync_now'), 'aria-label': t('web.sync_repo_now', { name: r.name }),
        onclick: (e) => { e.stopPropagation(); syncNow(r.id); },
      }, mark)),
    label(commitMsg, 'clamp1'),
    h('div', { class: 'meta' }, svg(ICONS.branch, 12), small(`${branch}${hash} · ${synced}`, 'clamp1')),
    problem,
    h('div', { class: 'tags' },
      pill(healthLabel(r), color),
      r.paused && r.health !== 'paused' ? tag(t('health.paused')) : null,
      r.last_commit ? tag(t('card.last_commit', { time: timeAgo(parseDate(r.last_commit.date)) })) : null,
      tag(fmtInterval(r.interval_minutes))));
  return el;
}

function pageHeader(title, sub) {
  return h('div', { class: 'page-header' }, h('h1', null, title), h('p', null, sub));
}

function renderActivity(body) {
  const items = S.data.activity;
  append(body, [
    pageHeader(t('nav.activity'), t('activity.subtitle')),
    h('div', { class: 'panel' }, items.length ? items.map(feedItem) : empty(t('activity.empty'))),
  ]);
}

function renderOffline(body) {
  const list = repos().filter((r) => r.remote_online === false);
  append(body, [
    pageHeader(t('nav.offline'), t('offline.subtitle')),
    h('div', { class: 'cards' + (S.list ? ' list' : '') },
      list.length ? list.map(card) : h('div', { class: 'panel', style: { width: '100%' } }, empty(t('offline.empty')))),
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
  const dirInput = h('input', { class: 'input mono', value: st.repos_dir, spellcheck: 'false', 'aria-label': t('settings.repos_dir') });
  const saveDir = async (value) => {
    try {
      await api('PUT', '/settings', { repos_dir: value });
      toast(t('toast.saved'));
      await refresh(true);
      rerenderSettings();
    } catch (e) { toast(e.message, true); }
  };
  const copyBtn = (text) => button(t('drawer.copy'), '', async () => toast(await copyText(text) ? t('toast.path_copied') : t('web.copy_failed'), false));

  // Idioma: a mesma configuração do app e do `sbdeath lang` (fica no banco).
  const langSelect = h('select', {
    class: 'input', 'aria-label': t('settings.language'),
    onchange: async (e) => {
      try {
        await api('PUT', '/settings', { language: e.target.value });
        await loadTexts();
        toast(t('toast.saved'));
        renderShell();
        await refresh(true);
      } catch (err) { toast(err.message, true); }
    },
  },
  h('option', { value: 'auto' }, t('settings.language_auto', { language: I.system })),
  I.languages.map((l) => h('option', { value: l.code }, l.name)));
  langSelect.value = I.preference;

  const auth = d.auth;
  const accessDesc = auth.mode === 'open'
    ? h('div', { class: 'col', style: { gap: '4px' } },
      h('span', { class: 'small t-amber' }, '⚠ ' + t('web.settings.open_warning')),
      small(t('web.settings.open_hint')))
    : h('div', { class: 'col', style: { gap: '4px' } },
      small(t('web.settings.protected', { user: auth.username || '—' })),
      small(t('web.settings.sessions')));

  append(body, [
    pageHeader(t('nav.settings'), t('web.settings.subtitle')),
    h('div', { class: 'panel' },
      setting(t('settings.language'), small(t('web.settings.language_desc')), langSelect),
      setting(t('settings.repos_dir'),
        h('div', { class: 'col', style: { gap: '8px' } },
          small(t('settings.repos_dir_desc') + (st.repos_dir_is_default ? ` (${t('common.default')})` : '')),
          h('form', { class: 'row', onsubmit: (e) => { e.preventDefault(); saveDir(dirInput.value); } },
            dirInput, h('button', { type: 'submit', class: 'btn primary' }, t('form.save')),
            st.repos_dir_is_default ? null : button(t('settings.use_default'), '', () => saveDir('')))),
        null, 'stack'),
      setting(t('web.settings.access'), accessDesc, [
        auth.mode === 'open'
          ? button(t('web.set_password'), 'primary', () => openAccessForm('password'))
          : button(t('web.settings.change_access'), '', () => openAccessForm('password')),
        auth.mode === 'password' ? button(t('web.logout'), '', logout) : null,
      ]),
      setting(t('web.settings.scheduler'),
        small(d.server.scheduler ? t('web.settings.scheduler_on') : t('web.settings.scheduler_off')),
        null),
      setting(t('settings.data'), h('span', { class: 'mono muted' }, st.data_dir), copyBtn(st.data_dir)),
      setting(t('settings.how'), small(t('web.settings.how_desc')), null),
      setting(t('settings.version'),
        small(`SaveBeforeDeath ${d.server.version} · ${d.server.git || t('git.not_found')}`),
        button(t('web.check_git'), '', checkGit))),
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
  const nextTxt = next === null ? t('health.paused') : next <= now() ? t('time.now') : timeAgo(next);
  const remote = r.remote_online === true ? t('drawer.remote_ok')
    : r.remote_online === false ? t('drawer.remote_down', { time: timeAgo(parseDate(r.offline_since)) }) : t('drawer.remote_unknown');
  const events = S.data.activity.filter((e) => e.repo_id === r.id).slice(0, 15);
  const c = r.last_commit;

  layer = h('div', { class: 'layer', id: 'drawer' },
    h('div', { class: 'scrim', onclick: () => { S.drawer = null; renderDrawer(); } }),
    h('aside', { class: 'drawer', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('web.details_of', { name: r.name }) },
      h('div', { class: 'head' },
        badge(r.source.provider, 36),
        h('div', { class: 'grow col' },
          h('span', { style: { fontSize: '17px', fontWeight: '600' } }, r.name),
          small(`${r.source.provider_label} · ${r.source.label}`)),
        button('✕', '', () => { S.drawer = null; renderDrawer(); }, { 'aria-label': t('web.close') })),
      h('div', { class: 'actions' },
        button(t('drawer.sync_now'), 'primary', () => syncNow(r.id)),
        button(r.paused ? t('drawer.resume') : t('drawer.pause'), '', () => setPaused(r.id, !r.paused)),
        button(t('drawer.edit'), '', () => openForm(r.id)),
        button(t('action.remove'), '', () => openConfirm(r.id))),
      section(t('drawer.section_status'),
        kv(t('drawer.health'), pill(healthLabel(r), healthColor(r))),
        kv(t('drawer.remote'), label(remote)),
        kv(t('drawer.last_contact'), label(fmtDate(parseDate(r.last_seen_online)))),
        kv(t('drawer.last_sync'), label(fmtDate(parseDate(r.last_sync)))),
        kv(t('drawer.next'), label(`${nextTxt} · ${fmtInterval(r.interval_minutes)}`)),
        kv(t('overview.pulled'), label(String(r.total_pulled))),
        r.last_error ? h('div', { class: 'errbox mono' }, r.last_error) : null),
      section(t('drawer.section_repo'),
        r.description ? kv(t('drawer.description'), label(r.description)) : null,
        kv(t('drawer.origin'), h('span', { class: 'mono' }, r.url)),
        kv(t('drawer.branch'), label(r.current_branch || r.branch || t('common.remote_default'))),
        kv(t('drawer.local_folder'), h('div', { class: 'col', style: { gap: '4px', alignItems: 'flex-start' } },
          h('span', { class: 'mono' }, r.path),
          button(t('drawer.copy'), '', async () => toast(await copyText(r.path) ? t('toast.path_copied') : t('web.copy_failed'))))),
        c ? [kv(t('drawer.last_commit'), label(c.message)), kv(t('drawer.author'), label(`${c.author} · ${timeAgo(parseDate(c.date))}`)),
          kv(t('drawer.hash'), h('span', { class: 'mono' }, c.short_hash))] : null,
        kv(t('drawer.added'), label(fmtDate(parseDate(r.created_at))))),
      h('div', { style: { padding: '16px 0' } },
        h('div', { class: 'section-label', style: { padding: '0 20px' } }, t('drawer.section_activity')),
        events.length ? events.map(feedItem) : empty(t('drawer.no_activity')))));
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
  const intervals = INTERVALS.includes(f.interval) ? INTERVALS : [...INTERVALS, f.interval];

  const urlIn = h('input', { class: 'input mono', placeholder: t('form.url_placeholder'), value: f.url, spellcheck: 'false' });
  const nameIn = h('input', { class: 'input', placeholder: t('form.name_placeholder'), value: f.name });
  const pathIn = h('input', {
    class: 'input mono', spellcheck: 'false',
    placeholder: isEdit ? '' : t('form.path_placeholder'), value: isEdit ? editing.path : '', readonly: isEdit,
  });
  const remoteBox = h('div');
  const branchBox = h('div');
  const target = small('');
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const intervalBox = h('div', { class: 'choices' });
  const submit = button(isEdit ? t('form.save') : t('action.add'), 'primary', save);

  function renderIntervals() {
    clear(intervalBox);
    for (const m of intervals) {
      intervalBox.appendChild(h('button', {
        type: 'button', class: 'choice' + (f.interval === m ? ' active' : ''), 'aria-pressed': String(f.interval === m),
        onclick: () => { f.interval = m; renderIntervals(); },
      }, intervalChoice(m)));
    }
  }

  function renderTarget() {
    if (isEdit) return;
    const root = pathIn.value.trim() || S.data.settings.repos_dir;
    const n = nameIn.value.trim() || nameFromUrl(urlIn.value);
    target.textContent = t('form.clone_target', { path: joinPath(root, folderName(n)) });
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
        choice('', t('form.remote_default')),
        list.map((b) => choice(b, b === info.default_branch ? `${b} (${t('common.default')})` : b)))]);
      if (info.branches.length > 60) branchBox.appendChild(small(t('web.form.branches_shown', { shown: 60, total: info.branches.length })));
    } else {
      const input = h('input', {
        class: 'input mono', value: f.branch, placeholder: t('form.remote_default'), spellcheck: 'false',
        oninput: (e) => { f.branch = e.target.value; },
      });
      branchBox.appendChild(input);
    }
  }

  function renderRemote() {
    clear(remoteBox);
    const l = f.lookup;
    if (l.state === 'idle') return;
    if (l.state === 'loading') { remoteBox.appendChild(h('div', { class: 'remote-box' }, small(t('form.inspecting')))); return; }
    if (l.state === 'failed') { remoteBox.appendChild(h('div', { class: 'remote-box' }, h('span', { class: 'small t-red' }, l.error))); return; }
    const i = l.info;
    const tags = [];
    if (i.private === true) tags.push(t('remote.private').toLowerCase());
    if (i.private === false) tags.push(t('remote.public').toLowerCase());
    if (i.archived) tags.push(t('remote.archived').toLowerCase());
    if (i.language) tags.push(i.language);
    if (i.stars !== null && i.stars !== undefined) tags.push(`★ ${i.stars}`);
    const title = i.full_name || i.host || i.name;
    const box = h('div', { class: 'remote-box' },
      h('div', { class: 'row' }, badge(i.provider, 24), label(title, 'medium grow clamp1'), tag(i.provider_label)),
      i.description ? small(i.description) : null,
      tags.length ? h('div', { class: 'row wrap', style: { gap: '6px' } }, tags.map(tag)) : null,
      i.reachable
        ? h('span', { class: 'small t-green' }, '✓ ' + [t('form.reachable', { count: i.branches.length }),
          i.default_branch ? t('remote.default_branch', { branch: i.default_branch }) : null,
          i.branches.length === 0 ? t('remote.empty') : null].filter(Boolean).join(' · '))
        : h('span', { class: 'small t-amber' }, t('web.form.unreachable', { error: firstLine(i.error || t('common.unknown_error')) })),
      !isEdit && i.registered_as ? h('span', { class: 'small t-amber' }, t('form.already_registered', { name: `"${i.registered_as}"` })) : null);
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
    if (!body.url) { err.textContent = t('error.url_required'); err.classList.remove('hidden'); return; }
    f.busy = true;
    submit.disabled = true;
    submit.textContent = t('form.saving');
    try {
      if (isEdit) {
        body.description = f.description === null || f.description === undefined ? undefined : f.description;
        await api('PATCH', `/repos/${encodeURIComponent(editing.id)}`, body);
        toast(t('toast.repo_updated'));
      } else {
        body.description = f.description || null;
        body.parent_dir = pathIn.value.trim() || null;
        if (!body.branch) body.branch = null;
        await api('POST', '/repos', body);
        toast(t('toast.repo_added'));
      }
      closeModal();
      refresh(true);
    } catch (e) {
      err.textContent = e.message;
      err.classList.remove('hidden');
    } finally {
      f.busy = false;
      submit.disabled = false;
      submit.textContent = isEdit ? t('form.save') : t('action.add');
    }
  }

  const field = (title, content, cls) => h('label', { class: 'field' + (cls ? ' ' + cls : '') }, small(title), content);
  const content = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save(); } },
    h('div', { class: 'col', style: { gap: '4px' } },
      h('h2', null, isEdit ? t('form.edit_title') : t('form.add_title')),
      small(isEdit ? t('form.edit_desc') : t('form.add_desc'))),
    field(t('form.url'), urlIn),
    remoteBox,
    h('div', { class: 'two' }, field(t('form.name'), nameIn), field(isEdit ? t('drawer.local_folder') : t('web.form.parent_folder'), pathIn)),
    isEdit ? null : target,
    h('div', { class: 'field' }, small(t('drawer.branch')), branchBox),
    h('div', { class: 'field' }, small(t('form.interval')), intervalBox),
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));

  renderIntervals(); renderBranch(); renderTarget();
  showModal(modalShell(content, [button(t('action.cancel'), '', closeModal), submit]), urlIn);
  if (isEdit) inspect(editing.url, 0, true);
}

// ── confirmação de remoção (dialogs::confirm) ──

function openConfirm(id) {
  const r = repoById(id);
  if (!r) return;
  const del = h('input', { type: 'checkbox' });
  const go = button(t('action.remove'), 'danger', async () => {
    go.disabled = true;
    try {
      const res = await api('DELETE', `/repos/${encodeURIComponent(id)}?delete_files=${del.checked}`);
      closeModal();
      S.drawer = null;
      toast(del.checked
        ? res.files_deleted ? t('web.removed_files', { name: r.name }) : t('web.removed_kept', { name: r.name })
        : t('web.removed', { name: r.name }));
      refresh(true);
    } catch (e) { toast(e.message, true); go.disabled = false; }
  });
  const content = h('div', { class: 'col', style: { gap: '12px' } },
    h('h2', null, t('confirm.title')),
    small(t('web.confirm.body', { name: r.name })),
    h('label', { class: 'check' }, del,
      h('span', { class: 'col', style: { gap: '2px' } },
        h('span', null, t('web.confirm.delete_files')),
        h('span', { class: 'mono muted' }, r.path))));
  showModal(modalShell(content, [button(t('action.cancel'), '', closeModal), go], 'sm'));
}

// ── acesso (configurações) ──

function openAccessForm(mode) {
  const current = S.data.auth;
  const needCurrent = current.mode === 'password';
  const cur = h('input', { class: 'input', type: 'password', autocomplete: 'current-password', maxlength: 256 });
  const access = accessFields({ mode, username: current.username || '' });
  const err = h('div', { class: 'error-text hidden', role: 'alert' });
  const save = button(t('form.save'), 'primary', async () => {
    err.classList.add('hidden');
    const r = access.read();
    if (r.error) { err.textContent = r.error; err.classList.remove('hidden'); return; }
    if (needCurrent && !cur.value) { err.textContent = t('web.form.err_current'); err.classList.remove('hidden'); return; }
    save.disabled = true;
    try {
      await api('POST', '/auth/change', Object.assign({ current_password: needCurrent ? cur.value : null }, r.body));
      closeModal();
      toast(r.body.mode === 'open' ? t('web.access.now_open') : t('web.access.updated'), r.body.mode === 'open');
      await refresh(true);
      rerenderSettings();
    } catch (e) {
      err.textContent = e.message;
      err.classList.remove('hidden');
    } finally { save.disabled = false; }
  });
  const content = h('form', { class: 'col', style: { gap: '16px' }, onsubmit: (e) => { e.preventDefault(); save.click(); } },
    h('div', { class: 'col', style: { gap: '4px' } },
      h('h2', null, current.mode === 'open' ? t('web.access.protect_title') : t('web.access.change_title')),
      small(t('web.access.sessions_end'))),
    needCurrent ? h('label', { class: 'field' }, small(t('web.form.password_current')), cur) : null,
    access.el,
    err,
    h('button', { type: 'submit', class: 'hidden', tabindex: '-1' }));
  showModal(modalShell(content, [button(t('action.cancel'), '', closeModal), save]), needCurrent ? cur : null);
}

boot();
