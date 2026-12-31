'use strict';
let B = null; // backup state
let tab = 'log', shown = 300, filter = null, gapOpen = false;

let toastTimer;
function toast(text, action, fn) {
  $('toast').innerHTML = `<span>${esc(text)}</span>${action ? `<button>${esc(action)}</button>` : ''}`;
  if (action) $('toast').querySelector('button').onclick = () => { $('toast').hidden = true; fn(); };
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, action ? 9000 : 4000);
}
// Runs an action, and shows its error where the user is looking.
async function attempt(fn) {
  try { return await fn(); } catch (e) {
    const box = $('dialog').open && $('dialog').querySelector('.err');
    if (box) box.textContent = String(e); else notice('That did not work', String(e));
  }
}

async function refresh() {
  try { S = await invoke('load'); } catch (e) { return showRecovery(String(e)); }
  B = await invoke('backup_state');
  $('recover').hidden = true;
  $('app').hidden = false;
  render();
}
function render() {
  document.querySelectorAll('[data-tab]').forEach(b => b.setAttribute('aria-selected', b.dataset.tab === tab));
  $('search').style.visibility = tab === 'log' ? '' : 'hidden';
  $('foot').textContent = '';
  ({ log: drawLog, projects: drawProjects, reports: drawReports, backups: drawBackups, settings: drawSettings, help: drawHelp })[tab]();
  drawTimer();
  drawSide();
}

/* Time log */
const entryRow = (e, showDay) => `<tr data-id="${esc(e.id)}" class="${e.billable && !e.billed_at ? '' : 'dim'}"><td class="day">${showDay ? day(e.date) : ''}</td><td>${esc(e.client)}</td><td>${esc(e.project)}</td><td>${esc(e.work)}${detail(e) ? `<div class="sub">${esc(detail(e))}</div>` : ''}</td><td class="n">${hm(e.minutes)}</td><td class="n">${e.flat_cents !== null ? 'Flat price' : e.billable ? money(e.rate_cents) : ''}</td><td class="n">${forgotten(e) ? '<span class="flag">No charge?</span>' : e.billable ? money(e.amount_cents) : ''}</td><td class="nw">${statusOf(e)}</td></tr>`;
const entryTable = (list, foot = '') => `<table><thead><tr><th>Date<th>Client<th>Project<th>Work<th class="n">Time<th class="n">Rate<th class="n">Amount<th>Status</tr></thead><tbody>${list.map((e, i) => entryRow(e, !i || list[i - 1].date !== e.date)).join('')}</tbody>${foot}</table>`;

function drawLog() {
  if (!S.projects.length) {
    $('page').innerHTML = `<div class="empty"><h2>Start with your projects</h2><p>BillableFlow is time tracking for drafters. Bring over the records from the HTML version, or add your first project by hand.</p><button class="btn go" data-do="import">Import from the HTML version</button><button class="btn" data-do="new-project">Add a project</button></div>`;
    return;
  }
  const q = $('search').value.trim().toLowerCase();
  const list = q ? S.entries.filter(e => `${e.client} ${e.project} ${e.work} ${detail(e)} ${statusOf(e)}${e.flat_cents !== null ? ' flat price' : ''}${forgotten(e) ? ' no charge?' : ''}`.toLowerCase().includes(q)) : S.entries;
  $('page').innerHTML = list.length
    ? entryTable(list.slice(0, shown)) + (list.length > shown ? `<div class="block"><button class="btn" data-do="more">Show older entries</button></div>` : '')
    : `<div class="empty"><h2>${q ? 'Nothing matches that search' : 'No time recorded yet'}</h2><p>${q ? 'Try a client, a project or part of the work description.' : 'Choose a project on the right and press Start, or use Add time.'}</p></div>`;
  const free = S.entries.filter(forgotten).length;
  $('foot').innerHTML = `<span>${plural(list.length, 'entry')}, ${hm(list.reduce((s, e) => s + e.minutes, 0))} total</span>${q === 'no charge?' ? '<button class="link" data-do="show-all">Show everything</button>' : free ? `<button class="link flag" data-do="show-free">${plural(free, 'entry')} with no charge. Show ${free === 1 ? 'it' : 'them'}</button>` : ''}`;
}

/* Projects */
function drawProjects() {
  const used = {};
  S.entries.forEach(e => { const u = used[e.project_id] ??= { m: 0, c: 0 }; u.m += e.minutes; if (e.billable && !e.billed_at) u.c += e.amount_cents; });
  $('page').innerHTML = `<div class="bar"><button class="btn go" data-do="new-project">Add a project</button></div>` + (S.projects.length ? `<table><thead><tr><th>Client<th>Project<th class="n">Rate<th class="n">Time so far<th class="n">Budget<th class="n">Unbilled<th>Status</tr></thead><tbody>${S.projects.map(p => {
    const u = used[p.id] || { m: 0, c: 0 }, over = p.budget_minutes && u.m > p.budget_minutes;
    return `<tr data-project="${esc(p.id)}" data-id="" class="${p.archived ? 'dim' : ''}"><td>${esc(p.client)}</td><td>${esc(p.name)}</td><td class="n">${money(p.rate_cents)}</td><td class="n ${over ? 'bad' : ''}">${hm(u.m)}</td><td class="n">${p.budget_minutes ? hm(p.budget_minutes) : ''}</td><td class="n">${money(u.c)}</td><td>${p.archived ? 'Archived' : over ? 'Over budget' : 'Active'}</td></tr>`;
  }).join('')}</tbody></table>` : '');
  $('foot').textContent = 'A new rate applies to new time only. Past entries keep the rate they were saved with.';
}

function projectDialog(p) {
  dialog(p ? 'Edit project' : 'Add a project', `
    <div class="field w"><label for="p-client">Client</label><input id="p-client" list="clients" value="${esc(p?.client)}"><datalist id="clients">${[...new Set(S.projects.map(x => x.client))].map(c => `<option value="${esc(c)}">`).join('')}</datalist></div>
    <div class="field w"><label for="p-name">Project</label><input id="p-name" value="${esc(p?.name)}"></div>
    <div class="field"><label for="p-rate">Usual rate per hour</label><input id="p-rate" inputmode="decimal" value="${p ? (p.rate_cents / 100).toFixed(2) : ''}"></div>
    <div class="field"><label for="p-budget">Budget in hours (optional)</label><input id="p-budget" value="${p?.budget_minutes ? hm(p.budget_minutes) : ''}"></div>`,
    [p && { text: p.archived ? 'Make active' : 'Archive', left: true, run: () => save({ archived: !p.archived }) }, { text: 'Cancel' }, { text: 'Save', go: true, run: () => save({}) }]);
  async function save(extra) {
    const rate = parseRate($('p-rate').value), b = $('p-budget').value.trim(), budget = b ? parseTime(b) : null;
    if (rate === null) throw 'Enter the rate as dollars, such as 85 or 85.50.';
    if (b && budget === null) throw 'Enter the budget as hours, such as 40.';
    const saved = await invoke('save_project', { project: { id: p?.id || '', client: $('p-client').value, name: $('p-name').value, rate_cents: rate, budget_minutes: budget || null, archived: p?.archived || false, ...extra } });
    await refresh();
    if (!p && !S.timer) { $('t-project').value = saved.id; projectPicked(); }
  }
}

/* Entries */
function entryDialog(e) {
  if (!S.projects.some(p => !p.archived)) return projectDialog();
  const locked = e?.billed_at;
  const pid = e?.project_id || $('t-project').value || S.projects.find(p => !p.archived).id;
  const last = e || lastOn(pid), type = last?.work_type || '', rev = last?.revision || '';
  const rate = e ? e.rate_cents : rateFor(pid, type);
  const dis = locked ? 'disabled' : '';
  dialog(e ? 'Time entry' : 'Add time', `
    ${locked ? `<p class="w">Billed ${esc(whenIn(e.billed_at))}. Billed entries are locked.</p>` : ''}
    <div class="field w"><label for="e-project">Project</label><select id="e-project" ${dis}>${options(pid)}</select></div>
    <div class="field w"><label for="e-work">Work</label><input id="e-work" list="works" value="${esc(e?.work)}" ${dis}></div>
    <div class="field"><label for="e-type">Work type</label><select id="e-type" ${dis}>${typeOptions(type)}</select></div>
    <div class="field"><label for="e-rev">Revision</label><select id="e-rev" ${dis}>${revisionOptions(pid, rev)}</select></div>
    <div class="field w" id="e-by-box"><label for="e-by">Revision asked for by</label><input id="e-by" list="askers" value="${esc(last?.requested_by)}" ${dis}></div>
    <div class="field"><label for="e-date">Date</label><input id="e-date" type="date" value="${e?.date || S.today}" ${dis}></div>
    <div class="field"><label for="e-time">Time, such as 1:30 or 1.5</label><input id="e-time" value="${e ? hm(e.minutes) : ''}" ${dis}></div>
    <div class="field"><label for="e-rate" id="e-rate-label">Rate per hour</label><input id="e-rate" inputmode="decimal" value="${dollars(e?.flat_cents ?? rate)}" ${dis}></div>
    <div class="field"><label for="e-billable">Billing</label><select id="e-billable" ${dis}><option value="1">Hourly</option><option value="flat">Flat price</option><option value="">Non-billable</option></select></div>
    <div class="w" id="e-sum"></div>
    <label class="check w" id="e-free-box"><input type="checkbox" id="e-free" ${e?.no_charge ? 'checked' : ''} ${dis}> This is right. Do not flag it</label>${e ? '<div class="w"><button type="button" class="link" id="e-log">Show changes</button></div>' : ''}`,
    [e && !locked && { text: 'Delete', left: true, run: remove }, e?.billable && { text: locked ? 'Mark unbilled' : 'Mark billed', left: true, run: billed },
      { text: locked ? 'Close' : 'Cancel' }, !locked && { text: 'Save', go: true, run: save }]);
  const sum = () => {
    const m = parseTime($('e-time').value), c = readCharge($('e-rate'), $('e-billable'), true);
    const amount = !m || !c ? null : !c.billable ? 0 : c.flat_cents ?? Math.floor((m * c.rate_cents + 30) / 60);
    $('e-sum').textContent = amount === null ? '' : `${hm(m)}, ${amount ? money(amount) : 'no charge'}`;
    $('e-free-box').hidden = amount !== 0;
  };
  $('e-billable').value = chargeKind(e);
  labelCharge($('e-rate-label'), $('e-billable'));
  $('e-billable').onchange = () => { switchCharge($('e-rate-label'), $('e-rate'), $('e-billable'), () => rateFor($('e-project').value, $('e-type').value)); sum(); };
  ['e-time', 'e-rate', 'e-billable'].forEach(i => $(i).addEventListener('input', sum));
  const showBy = () => { $('e-by-box').hidden = !isRevision($('e-rev').value); };
  $('e-rev').onchange = showBy;
  showBy();
  $('e-type').onchange = typeChanged($('e-type'), $('e-rate'), $('e-project'), $('e-billable'), sum);
  $('e-project').onchange = () => {
    const to = $('e-project').value;
    if ($('e-billable').value !== 'flat') $('e-rate').value = dollars(rateFor(to, $('e-type').value));
    $('e-rev').innerHTML = revisionOptions(to, lastOn(to)?.revision);
    $('e-by').value = lastOn(to)?.requested_by || '';
    showBy();
    sum();
  };
  sum();
  if (e) $('e-log').onclick = async () => {
    const h = await invoke('history', { id: e.id });
    const say = x => x ? `${x.date}, ${hm(x.minutes)}, ${!x.billable ? 'non-billable' : (x.flat_cents ?? null) !== null ? `${money(x.flat_cents)} flat price` : `${money(x.rate_cents)}/hour`}, ${x.work}${detail(x) ? ` (${detail(x)})` : ''}` : '';
    $('e-log').parentElement.innerHTML = `<div class="log">${h.map(c => `<div>${esc(when(c.at))}: ${esc(c.action)}. ${esc(say(c.after || c.before))}</div>`).join('') || 'No changes recorded.'}</div>`;
  };
  async function save() {
    const minutes = parseTime($('e-time').value);
    if (!minutes) throw 'Enter the time as hours and minutes, such as 1:30.';
    await invoke('save_entry', { entry: { id: e?.id || '', project_id: $('e-project').value, date: $('e-date').value, work: $('e-work').value, work_type: $('e-type').value, revision: $('e-rev').value, requested_by: $('e-by').value, minutes, no_charge: !$('e-free-box').hidden && $('e-free').checked, ...readCharge($('e-rate'), $('e-billable')) } });
    await refresh();
  }
  async function remove() {
    await invoke('delete_entry', { id: e.id });
    await refresh();
    toast('Entry deleted.', 'Undo', () => attempt(async () => { await invoke('undelete_entry', { id: e.id }); await refresh(); }));
  }
  async function billed() { await invoke('set_billed', { ids: [e.id], billed: !locked }); await refresh(); }
}

const dollars = c => (c / 100).toFixed(2);
/* What an entry costs: an hourly rate, a flat price, or nothing. One box holds the rate or the price. */
const chargeKind = e => !e ? '1' : !e.billable ? '' : (e.flat_cents ?? null) !== null ? 'flat' : '1';
const labelCharge = (label, kind) => { label.textContent = kind.value === 'flat' ? 'Flat price' : 'Rate per hour'; };
function switchCharge(label, box, kind, rate) {
  const wasFlat = label.textContent === 'Flat price';
  labelCharge(label, kind);
  if (kind.value === 'flat') { box.value = ''; box.placeholder = '0.00'; box.focus(); } else if (wasFlat) box.value = dollars(rate());
}
function readCharge(box, kind, quiet) {
  const flat = kind.value === 'flat', cents = flat && !box.value.trim() ? 0 : parseRate(box.value);
  if (cents === null) { if (quiet) return null; throw flat ? 'Enter the flat price as dollars, such as 250.' : 'Enter the rate as dollars, such as 85 or 85.50.'; }
  return { billable: !!kind.value, rate_cents: flat ? 0 : cents, flat_cents: flat ? cents : null };
}
// Fills in the rate when the old or new type has one of its own. Otherwise a rate she typed stays.
function typeChanged(type, rate, projectSelect, kind, then) {
  let before = type.value;
  return () => {
    if (kind.value !== 'flat' && (typeRate(type.value) !== null || typeRate(before) !== null)) rate.value = dollars(rateFor(projectSelect.value, type.value));
    before = type.value;
    return then();
  };
}

/* Reports */
function monthRange(offset) { const t = dateOf(S.today); return [iso(new Date(t.getFullYear(), t.getMonth() + offset, 1)), iso(new Date(t.getFullYear(), t.getMonth() + offset + 1, 0))]; }
async function drawReports() {
  if (!filter) { const [from, to] = monthRange(0); filter = { from, to, client: null, project_id: null, status: null }; }
  const f = filter, r = await attempt(() => invoke('report', { filter: f }));
  if (!r || tab !== 'reports') return;
  const clients = [...new Set(S.projects.map(p => p.client))];
  const opt = (v, t, cur) => `<option value="${esc(v)}" ${v === (cur || '') ? 'selected' : ''}>${esc(t)}</option>`;
  const unbilled = r.entries.filter(e => e.billable && !e.billed_at), free = r.entries.filter(forgotten).length;
  const range = f.from && f.to ? `${day(f.from)} to ${day(f.to)}` : f.from ? `From ${day(f.from)}` : f.to ? `Through ${day(f.to)}` : 'All dates';
  const t = r.total;
  const amounts = l => `<td>${esc(l.label || 'Not set')}</td><td class="n">${hm(l.billable_minutes)}</td><td class="n">${hm(l.nonbillable_minutes)}</td><td class="n">${money(l.amount_cents)}</td>`;
  $('page').innerHTML = `<div class="bar">
      <div class="field"><label for="r-from">From</label><input id="r-from" type="date" value="${f.from || ''}"></div>
      <div class="field"><label for="r-to">To</label><input id="r-to" type="date" value="${f.to || ''}"></div>
      <div class="field"><label for="r-client">Client</label><select id="r-client">${opt('', 'All clients', f.client)}${clients.map(c => opt(c, c, f.client)).join('')}</select></div>
      <div class="field"><label for="r-project">Project</label><select id="r-project">${opt('', 'All projects', f.project_id)}${S.projects.filter(p => !f.client || p.client === f.client).map(p => opt(p.id, p.name, f.project_id)).join('')}</select></div>
      <div class="field"><label for="r-status">Status</label><select id="r-status">${opt('', 'All', f.status)}${opt('unbilled', 'Unbilled', f.status)}${opt('billed', 'Billed', f.status)}${opt('nonbillable', 'Non-billable', f.status)}</select></div>
      <button class="btn" data-range="0">This month</button><button class="btn" data-range="-1">Last month</button><button class="btn" data-range="all">All dates</button></div>
    <div class="bar"><button class="btn go" data-do="print" ${r.entries.length ? '' : 'disabled'}>Print or save as PDF</button><button class="btn" data-do="csv" ${r.entries.length ? '' : 'disabled'}>Save for Excel</button>
      <button class="btn grow" data-do="bill" ${unbilled.length ? '' : 'disabled'}>Mark ${unbilled.length ? plural(unbilled.length, 'entry') : 'entries'} billed</button></div>
    ${free ? `<div class="bar flag">${plural(free, 'entry')} here ${free === 1 ? 'has' : 'have'} no charge. Check ${free === 1 ? 'it' : 'them'} before you bill. This note does not print.</div>` : ''}
    <div class="print-head"><div>${esc(B.settings.report_name)}</div><h1>${esc([f.client || project(f.project_id)?.client || 'All clients', project(f.project_id)?.name].filter(Boolean).join(', '))}</h1><div>${esc(range)}</div></div>
    ${r.entries.length ? `<table><thead><tr><th>Client<th>Project<th class="n">Billable<th class="n">Non-billable<th class="n">Amount</tr></thead><tbody>${r.projects.map(l => `<tr><td>${esc(l.client)}</td><td>${esc(l.project)}</td><td class="n">${hm(l.billable_minutes)}</td><td class="n">${hm(l.nonbillable_minutes)}</td><td class="n">${money(l.amount_cents)}</td></tr>`).join('')}</tbody><tfoot><tr><td colspan="2">Total</td><td class="n">${hm(t.billable_minutes)}</td><td class="n">${hm(t.nonbillable_minutes)}</td><td class="n">${money(t.amount_cents)}</td></tr></tfoot></table>
      ${r.revisions.length ? `<h3 class="sec">By revision</h3><table><thead><tr><th>Project<th>Revision<th class="n">Billable<th class="n">Non-billable<th class="n">Amount</tr></thead><tbody>${r.revisions.map((l, i) => `<tr><td>${i && r.revisions[i - 1].project === l.project && r.revisions[i - 1].client === l.client ? '' : `${esc(l.client)}, ${esc(l.project)}`}</td>${amounts(l)}</tr>`).join('')}</tbody></table>` : ''}
      ${r.work_types.length ? `<h3 class="sec">By work type</h3><table><thead><tr><th>Work type<th class="n">Billable<th class="n">Non-billable<th class="n">Amount</tr></thead><tbody>${r.work_types.map(l => `<tr>${amounts(l)}</tr>`).join('')}</tbody></table>` : ''}
      <h3 class="sec">Entries</h3>${entryTable(r.entries)}` : '<div class="empty"><h2>No time in this report</h2><p>Change the dates, client or status above.</p></div>'}`;
  $('foot').textContent = `${plural(r.entries.length, 'entry')}, ${hm(t.billable_minutes + t.nonbillable_minutes)} total, ${money(t.amount_cents)}`;
  const set = (id, key) => { $(id).onchange = () => { filter[key] = $(id).value || null; drawReports(); }; };
  set('r-from', 'from'); set('r-to', 'to'); set('r-project', 'project_id'); $('r-client').onchange = () => { filter.client = $('r-client').value || null; filter.project_id = null; drawReports(); }; set('r-status', 'status');
  actions.bill = () => confirmBox('Mark as billed', `${plural(unbilled.length, 'entry')} worth ${money(unbilled.reduce((s, e) => s + e.amount_cents, 0))} will be marked billed and locked. You can mark them unbilled later if you need to.`, 'Mark billed', async () => {
    const ids = unbilled.map(e => e.id);
    await invoke('set_billed', { ids, billed: true });
    await refresh();
    toast(`${plural(ids.length, 'entry')} marked billed.`, 'Undo', () => attempt(async () => { await invoke('set_billed', { ids, billed: false }); await refresh(); }));
  });
}

/* Backups */
const KINDS = { auto: 'Automatic', manual: 'Made by you', 'before-restore': 'Before a restore', 'before-import': 'Before an import', 'before-update': 'Before an update' };
async function drawBackups() {
  const s = B.settings, list = await invoke('backups');
  if (tab !== 'backups') return;
  const rows = list.map((b, i) => `<tr><td>${esc(when(b.at))}</td><td>${KINDS[b.kind] || esc(b.kind)}</td><td>${b.second ? 'Second folder only' : 'This PC'}</td><td class="n"><button class="link" data-restore="${i}">Restore</button></td></tr>`).join('');
  $('page').innerHTML = `
    <div class="block"><h2>Backups</h2><p>BillableFlow backs up by itself while it is open and again when you close it, whenever something has changed. Every backup is checked before it is kept.</p>
      <button class="btn go" data-do="backup">Back up now</button><button class="btn" data-do="restore-file">Restore from a file</button><button class="btn" data-do="import">Import from the HTML version</button></div>
    <div class="block"><p>Backups go to <span class="path">${esc(s.local_dir)}</span>${s.second_dir ? ` and <span class="path">${esc(s.second_dir)}</span>` : ' only. If this PC fails, its backups go with it'}.</p><button class="btn" data-tab="settings">Change backup folders</button></div>
    <table><thead><tr><th>Made<th>Kind<th>Where<th></tr></thead><tbody>${rows}</tbody></table>`;
  $('foot').textContent = plural(list.length, 'backup');
  $('page').querySelectorAll('[data-restore]').forEach(b => { b.onclick = () => attempt(() => restore(list[b.dataset.restore].path, when(list[b.dataset.restore].at))); });
}
async function restore(path, label) {
  const p = await invoke('preview', { path });
  const now = S.entries.length;
  confirmBox('Restore this backup?', `${label ? `Made ${label.replace(/^Today/, 'today')}. ` : ''}It has ${plural(p.projects, 'project')} and ${plural(p.entries, 'entry')}${p.last ? ` from ${day(p.first)} to ${day(p.last)}` : ''}, ${hm(p.minutes)} in all, with ${money(p.unbilled_cents)} unbilled. It replaces everything in the program now${now ? ` (${plural(now, 'entry')})` : ''}. Your current records are backed up first, so you can undo this.`, 'Restore', async () => {
    await invoke('restore', { path });
    await refresh();
    toast('Backup restored.');
  });
}
async function importHtml() {
  const path = await invoke('pick', { kind: 'html' });
  if (path) await importFile(path);
}
async function importFile(path) {
  const p = await invoke('import_html', { path, apply: false });
  const extra = [p.samples && `${plural(p.samples, 'sample entry').replace('entrys', 'entries')} that came with the HTML version will be left out.`, p.already && `${plural(p.already, 'entry')} already here will be skipped.`, p.no_rate && `${plural(p.no_rate, 'billable entry').replace('entrys', 'entries')} belonged to a deleted project, so the rate is unknown. Set it here after the import.`].filter(Boolean).join(' ');
  if (!p.entries && !p.projects) return notice('Nothing to import', extra || 'That file has no records.');
  confirmBox('Import these records?', `${plural(p.projects, 'project')} and ${plural(p.entries, 'entry')}, ${hm(p.minutes)} in all, worth ${money(p.amount_cents)}. ${extra} Before you import, check that these match the totals at the top of the HTML version${p.samples ? ', not counting the samples' : ''}. Dollar totals can differ by a few cents.`, 'Import', async () => {
    await invoke('import_html', { path, apply: true });
    tab = 'log';
    await refresh();
    toast(`${plural(p.entries, 'entry')} imported.`);
  });
}
/* Settings and help */
let update = null, online = null, onlineSays = '';
const newer = (a, b) => a.split('.').reduce((r, n, i) => r || n - b.split('.')[i], 0) > 0;
// Looks in the update folder, and online too when it is time or she asks.
async function lookForUpdate(ask) {
  if (ask) {
    try {
      online = await invoke('check_online');
      onlineSays = `Last checked ${whenIn(Date.now())}.`;
    } catch (e) { onlineSays = String(e); } // keep quiet elsewhere: she may just be offline
  }
  const inFolder = await invoke('find_update');
  update = online && !(inFolder && newer(inFolder.version, online.version)) ? { ...online, online: true } : inFolder;
  $('dot').hidden = !update;
  $('t-update').hidden = !update;
  if (update) $('t-update').innerHTML = `<label>Update</label><b>Version ${esc(update.version)} is ready</b><button type="button" class="btn" data-do="update-found">Install the update</button>`;
}
function drawSettings() {
  const s = B.settings, second = s.last_backup?.second_error;
  $('page').innerHTML = `
    <div class="block"><h2>Updates</h2><p>You have BillableFlow ${esc(B.version)}, time tracking for drafters. ${update ? `<strong>Version ${esc(update.version)} is ready to install.</strong>` : 'Your records stay in place and are backed up before every update.'}</p>
      <label class="check"><input type="checkbox" id="s-online" ${s.online_off ? '' : 'checked'}> Look for new versions online every day</label><p class="sub" id="online-says">${esc(onlineSays)}</p>
      ${update ? '<button class="btn go" data-do="update-found">Install the update</button>' : ''}<button class="btn ${update ? '' : 'go'}" data-do="check-online">Check now</button><button class="btn" data-do="update-file">Install an update file</button></div>
    <div class="block"><h2>Update folder</h2><p>If this PC is not online, save new versions in this folder and BillableFlow will tell you when one is there.</p><p class="path">${esc(s.update_dir || 'No folder chosen.')}</p>
      <button class="btn" data-do="updates-folder">Choose a folder</button>${s.update_dir ? '<button class="btn" data-do="check-updates">Check now</button>' : ''}</div>
    <div class="block"><h2>Work types</h2><p>Give a type its own rate and it fills in whenever you pick that type. Leave the rate empty to use the project's rate. Past entries do not change.</p>
      <div id="types"></div><button class="btn" data-do="add-type">Add a type</button><button class="btn go" data-do="save-types">Save work types</button></div>
    <div class="block"><h2>Timer reminder</h2><p>If you draw for two minutes with no timer on, a small window in the corner asks whether to start it. It works while BillableFlow is open or minimized.</p>
      <label class="check"><input type="checkbox" id="s-remind" ${s.reminder_off ? '' : 'checked'}> Remind me when no timer is on</label>
      <label class="check"><input type="checkbox" id="s-startup" ${B.starts_with_windows ? 'checked' : ''}> Open BillableFlow, minimized, when I sign in to Windows</label>
      <p id="r-status"></p>
      <p>AutoCAD, DraftSight, Revit, SketchUp, Chief Architect, SoftPlan and other common CAD programs are recognized.${s.cad_programs.length ? ' You added:' : ' If yours is not, open it, then add it here.'}</p>
      ${s.cad_programs.map(c => `<div class="row added"><span>${esc(c)}</span><button class="link" data-uncad="${esc(c)}">Remove</button></div>`).join('')}<button class="btn" data-do="add-cad">Add a program that is open now</button></div>
    <div class="block"><h2>Backup folders</h2><p class="path">On this PC: ${esc(s.local_dir)}</p><button class="btn" data-do="local">Choose a folder</button>
      <p></p><p class="path ${second ? 'bad' : ''}">Second copy: ${esc(s.second_dir || 'none. If this PC fails, its backups go with it.')}${second ? `<br>${esc(second)}` : ''}</p>
      ${B.google_drive && B.google_drive !== s.second_dir ? '<button class="btn" data-do="use-drive">Use Google Drive</button>' : ''}<button class="btn" data-do="second">Choose a folder</button>${s.second_dir ? '<button class="btn" data-do="no-second">Stop using it</button>' : ''}</div>
    <div class="block"><h2>Reports</h2><div class="field"><label for="s-name">Your name or business name, printed at the top</label><input id="s-name" value="${esc(s.report_name)}"></div></div>`;
  drawTypes(S.work_types);
  const flip = (id, key) => { $(id).onchange = () => attempt(async () => { await invoke('set_setting', { key, value: $(id).checked ? 'on' : 'off' }); B = await invoke('backup_state'); toast('Saved.'); }); };
  flip('s-online', 'online');
  flip('s-remind', 'reminder');
  drawReminderStatus();
  flip('s-startup', 'startup');
  $('page').querySelectorAll('[data-uncad]').forEach(b => { b.onclick = () => attempt(async () => { await invoke('set_setting', { key: 'remove-cad', value: b.dataset.uncad }); await refresh(); }); });
  $('s-name').onchange = () => attempt(async () => { await invoke('set_setting', { key: 'name', value: $('s-name').value }); B = await invoke('backup_state'); toast('Saved.'); });
}
// Says why a reminder is or is not coming.
async function drawReminderStatus() {
  const r = await invoke('reminder_status');
  if (!$('r-status')) return;
  const seen = r.seen ? `Last saw ${esc(r.seen[0])} in use ${esc(whenIn(r.seen[1]).replace(',', ' at'))}.` : 'No CAD program seen in use since BillableFlow was opened.';
  $('r-status').innerHTML = `${seen}${r.quiet_until ? ` You asked it to stay quiet until ${esc(quietTime(r.quiet_until))}. <button class="link" data-do="wake">Ask me as usual</button>` : ''}`;
}
const quietTime = t => iso(new Date(t)) === S.today ? new Date(t).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }) : 'tomorrow';
function drawTypes(list) {
  $('types').innerHTML = list.map(t => `<div class="type field"><input aria-label="Work type" placeholder="Work type" value="${esc(t.name)}"><input aria-label="Rate per hour" placeholder="Project rate" inputmode="decimal" value="${t.rate ?? (t.rate_cents === null ? '' : dollars(t.rate_cents))}"><button class="link">Remove</button></div>`).join('');
  $('types').querySelectorAll('button').forEach(b => { b.onclick = () => b.parentElement.remove(); });
}
const typedTypes = () => [...$('types').children].map(r => ({ name: r.children[0].value, rate: r.children[1].value.trim() }));
async function addCad() {
  const list = await invoke('open_programs');
  if (!list.length) return notice('Add a program', 'Open your CAD program first, then come back here.');
  dialog('Add a program', `<div class="field w"><label for="c-exe">Programs open now</label><select id="c-exe">${list.map(p => `<option>${esc(p)}</option>`).join('')}</select></div>`,
    [{ text: 'Cancel' }, { text: 'Add', go: true, run: async () => { await invoke('set_setting', { key: 'add-cad', value: $('c-exe').value }); await refresh(); } }]);
}
function drawHelp() { $('page').innerHTML = '<iframe src="help/help.html" title="Help"></iframe>'; }
const installBox = u => dialog('Install the update?', `${u.notes ? `<p class="w"><b>New in ${esc(u.version)}:</b> ${esc(u.notes)}</p>` : ''}<p class="w">Version ${esc(u.version)} will replace version ${esc(B.version)}. BillableFlow backs up your records and closes, then the setup window opens.${S.timer?.running ? ' The timer keeps its time.' : ''}</p>`,
  [{ text: 'Not now' }, { text: 'Install', go: true, run: async () => {
    if (!u.online) return invoke('install_update', { path: u.path });
    const b = $('dialog').querySelector('.go');
    b.textContent = 'Downloading';
    b.disabled = true;
    try { await invoke('install_online'); } finally { b.textContent = 'Install'; b.disabled = false; }
  } }]);
const setFolder = async key => { const value = await invoke('pick', { kind: 'folder' }); if (value) await invoke('set_setting', { key, value }); return value; };

async function showRecovery(error) {
  $('app').hidden = true;
  $('recover').hidden = false;
  const list = await invoke('backups');
  $('recover').innerHTML = `<h1>The records could not be opened</h1><p>${esc(error)}</p><p>Nothing has been erased. Choose a backup to continue from. The file that would not open will be kept.</p>
    <table><thead><tr><th>Made<th>Where<th></tr></thead><tbody>${list.map((b, i) => `<tr><td>${esc(when(b.at))}</td><td>${b.second ? 'Second folder' : 'This PC'}</td><td><button class="link" data-i="${i}">Use this backup</button></td></tr>`).join('')}</tbody></table><p></p><button class="btn" id="rec-file">Choose a backup file</button>`;
  $('recover').querySelectorAll('[data-i]').forEach(b => { b.onclick = () => attempt(() => restore(list[b.dataset.i].path, when(list[b.dataset.i].at))); });
  $('rec-file').onclick = () => attempt(async () => { const p = await invoke('pick', { kind: 'backup' }); if (p) await restore(p); });
}

/* Timer */
function drawTimer() {
  const t = S.timer, sel = t?.project_id || $('t-project').value || S.entries.find(e => !S.projects.find(p => p.id === e.project_id)?.archived)?.project_id;
  $('t-project').innerHTML = options(sel) || '<option value="">Add a project first</option>';
  $('t-project').value = sel && [...$('t-project').options].some(o => o.value === sel) ? sel : $('t-project').options[0].value;
  if (t) {
    if (document.activeElement !== $('t-work')) $('t-work').value = t.work;
    if (document.activeElement !== $('t-rate')) $('t-rate').value = dollars(t.flat_cents ?? t.rate_cents);
    $('t-billable').value = chargeKind(t);
    labelCharge($('t-rate-label'), $('t-billable'));
    if (document.activeElement !== $('t-by')) $('t-by').value = t.requested_by;
    fillKinds(t.work_type, t.revision);
  } else if (!$('t-rate').value) projectPicked();
  else fillKinds($('t-type').value, $('t-rev').value);
  $('askers').innerHTML = [...new Set(S.entries.map(e => e.requested_by).filter(Boolean))].slice(0, 40).map(n => `<option value="${esc(n)}">`).join('');
  $('t-client').textContent = S.projects.find(p => p.id === $('t-project').value)?.client || '';
  $('works').innerHTML = [...new Set(S.entries.map(e => e.work))].slice(0, 40).map(w => `<option value="${esc(w)}">`).join('');
  $('t-small').checked = B.settings.small_timer;
  $('t-buttons').innerHTML = !t ? `<button type="button" class="btn go wide" data-do="start" ${S.projects.some(p => !p.archived) ? '' : 'disabled'}>Start</button>`
    : `<button type="button" class="btn" data-do="${t.running ? 'pause' : 'resume'}">${t.running ? 'Pause' : 'Resume'}</button><button type="button" class="btn stop" data-do="stop">Stop and save</button>`;
  drawClock();
}
function drawClock() {
  const t = S.timer, ms = t?.elapsed_ms || 0;
  $('t-clock').textContent = clock(ms);
  $('t-clock').classList.toggle('long', ms >= 36e6);
  $('t-state').innerHTML = !t ? 'Timer' : `${t.running ? 'Timer running' : 'Timer paused'}${t.date !== S.today ? `, started ${esc(day(t.date))}` : ''} <button type="button" class="link" data-do="discard">Discard</button>`;
  if (t?.gap && !gapOpen && !$('dialog').open) askGap(t.gap);
}
function askGap([from, to]) {
  gapOpen = true;
  const answer = a => async () => { await invoke('timer_action', { action: a }); gapOpen = false; await refresh(); };
  dialog('Were you working during this time?', `<p class="w">The timer was on, but this PC was asleep or BillableFlow was closed from ${esc(whenIn(from))} to ${esc(whenIn(to))} (${hm(Math.round((to - from) / 60000))}).</p>`,
    [{ text: 'No, leave it out', run: answer('skip') }, { text: 'Yes, count it', go: true, run: answer('count') }], true);
}
const timerFields = () => {
  return { job: { ...readCharge($('t-rate'), $('t-billable')), project_id: $('t-project').value, work: $('t-work').value, work_type: $('t-type').value, revision: $('t-rev').value, requested_by: $('t-by').value } };
};
function projectPicked() {
  const p = project($('t-project').value), last = lastOn(p?.id);
  fillKinds(last?.work_type, last?.revision); // carry on where this project left off
  $('t-by').value = last?.requested_by || '';
  if (p && $('t-billable').value !== 'flat') $('t-rate').value = dollars(rateFor(p.id, $('t-type').value));
  $('t-client').textContent = p?.client || '';
}
let typeWas = '';
function fillKinds(type, rev) {
  $('t-type').innerHTML = typeOptions(type);
  $('t-rev').innerHTML = revisionOptions($('t-project').value, rev);
  $('t-by-box').hidden = !isRevision($('t-rev').value);
  typeWas = $('t-type').value;
}
// A one-time rate or flat price must not carry over to the next job.
function timerSaved() {
  $('t-work').value = '';
  if ($('t-billable').value === 'flat') { $('t-billable').value = '1'; labelCharge($('t-rate-label'), $('t-billable')); }
  projectPicked();
}
async function timerChanged() {
  if (!S.timer) return;
  await invoke('timer_edit', timerFields());
  S.timer = await invoke('timer');
}
$('t-small').onchange = () => attempt(async () => { await invoke('small_timer', { on: $('t-small').checked }); B = await invoke('backup_state'); });
// She may go straight from typing here to the small timer.
window.addEventListener('blur', () => { if (S.timer && $('timer').contains(document.activeElement)) timerChanged().catch(() => {}); });
$('timer').onsubmit = e => e.preventDefault();
$('t-project').onchange = () => attempt(() => { projectPicked(); return timerChanged(); });
$('t-billable').onchange = () => attempt(() => { switchCharge($('t-rate-label'), $('t-rate'), $('t-billable'), () => rateFor($('t-project').value, $('t-type').value)); return timerChanged(); });
['t-work', 't-rate', 't-by'].forEach(i => { $(i).onchange = () => attempt(timerChanged); });
$('t-rev').onchange = () => attempt(() => { $('t-by-box').hidden = !isRevision($('t-rev').value); return timerChanged(); });
$('t-type').onchange = () => attempt(() => {
  if ($('t-billable').value !== 'flat' && (typeRate($('t-type').value) !== null || typeRate(typeWas) !== null)) $('t-rate').value = dollars(rateFor($('t-project').value, $('t-type').value));
  typeWas = $('t-type').value;
  return timerChanged();
});

function drawSide() {
  const un = S.entries.filter(e => e.billable && !e.billed_at), by = {};
  un.forEach(e => { by[e.client] = (by[e.client] || 0) + e.amount_cents; });
  const top = Object.entries(by).sort((a, b) => b[1] - a[1]);
  $('unbilled').innerHTML = `<label>Unbilled, ${hm(un.reduce((s, e) => s + e.minutes, 0))}</label><div class="total">${money(un.reduce((s, e) => s + e.amount_cents, 0))}</div>${top.slice(0, 5).map(([c, a]) => `<div class="row"><span>${esc(c)}</span><span>${money(a)}</span></div>`).join('')}${top.length > 5 ? `<div class="row"><span>${top.length - 5} more</span><span>${money(top.slice(5).reduce((s, x) => s + x[1], 0))}</span></div>` : ''}`;
  drawBackupStatus();
}
function drawBackupStatus() {
  const b = B.settings.last_backup, second = B.settings.second_dir;
  const where = !second ? 'This PC only' : b?.second_error ? 'This PC only. The second folder failed.' : /My Drive/.test(second) ? 'This PC and Google Drive' : 'This PC and second folder';
  $('t-backup').innerHTML = `<label>Last backup</label><b>${b ? esc(when(b.at)) : 'Not yet'}</b><label class="${b?.second_error ? 'bad' : ''}">${b ? where : 'Runs by itself after your first entry'}</label>`;
  const msg = B.error ? `Backup failed: ${B.error}` : b?.second_error ? `The last backup is on this PC only. ${b.second_error}` : '';
  $('alert').textContent = msg;
  $('alert').hidden = !msg;
}

/* Dialogs */
function dialog(title, body, buttons, must) {
  const d = $('dialog'), list = buttons.filter(Boolean);
  if (d.open) d.close();
  d.innerHTML = `<form><h2>${esc(title)}</h2><div class="body">${body}<div class="w err"></div></div><div class="acts">${list.map((b, i) => `<button type="${b.go ? 'submit' : 'button'}" class="btn ${b.go ? 'go' : ''} ${b.left ? 'l' : ''}" data-b="${i}">${esc(b.text)}</button>`).join('')}</div></form>`;
  const run = async b => {
    if (!b.run) return d.close();
    d.querySelector('.err').textContent = '';
    try { const before = d.firstChild; await b.run(); if (d.firstChild === before) d.close(); } catch (e) { d.querySelector('.err').textContent = String(e); }
  };
  d.querySelector('form').onsubmit = e => { e.preventDefault(); run(list.find(b => b.go)); };
  d.querySelectorAll('[type=button][data-b]').forEach(x => { x.onclick = () => run(list[x.dataset.b]); });
  d.oncancel = e => { if (must) e.preventDefault(); };
  d.showModal();
}
const confirmBox = (title, text, yes, run) => dialog(title, `<p class="w">${esc(text)}</p>`, [{ text: 'Cancel' }, { text: yes, go: true, run }]);
const notice = (title, text) => dialog(title, `<p class="w">${esc(text)}</p>`, [{ text: 'OK', go: true }]);

/* Buttons */
const act = action => async () => { await invoke('timer_action', { action }); await refresh(); };
const actions = {
  start: async () => { await invoke('timer_start', timerFields()); await refresh(); },
  pause: act('pause'), resume: act('resume'),
  stop: async () => {
    if (!$('t-work').value.trim()) { $('t-work').focus(); return toast('Describe the work, then save.'); }
    await timerChanged();
    const e = await invoke('timer_action', { action: 'stop' });
    $('t-work').blur();
    await refresh();
    timerSaved();
    if (forgotten(e)) toast(`Saved ${hm(e.minutes)} for ${e.project} with no charge.`, 'That is right', () => attempt(async () => { await invoke('save_entry', { entry: { ...e, no_charge: true } }); await refresh(); }));
    else toast(`Saved ${hm(e.minutes)} for ${e.project}.`);
  },
  discard: () => confirmBox('Discard this time?', `${clock(S.timer.elapsed_ms)} on the timer will be thrown away.`, 'Discard', async () => { await invoke('timer_action', { action: 'discard' }); await refresh(); timerSaved(); }),
  'show-free': () => { $('search').value = 'No charge?'; drawLog(); },
  'show-all': () => { $('search').value = ''; drawLog(); },
  'new-project': () => projectDialog(),
  more: () => { shown += 500; drawLog(); },
  print: () => invoke('print'),
  csv: async () => {
    const path = await invoke('pick', { kind: 'csv', name: `BillableFlow ${filter.client || 'all clients'} ${filter.from || 'start'} to ${filter.to || S.today}.csv`.replace(/[\\/:*?"<>|]/g, '-') });
    if (path) { await invoke('save_csv', { filter, path }); toast('File saved.'); }
  },
  backup: async () => { const o = await invoke('backup_now'); await refresh(); toast(o.second_error ? 'Backed up to this PC only.' : 'Backed up and checked.'); },
  'restore-file': async () => { const p = await invoke('pick', { kind: 'backup' }); if (p) await restore(p); },
  import: importHtml,
  second: async () => { if (await setFolder('second')) await actions.backup(); },
  local: async () => { if (await setFolder('local')) await actions.backup(); },
  'updates-folder': async () => { if (await setFolder('updates')) { await lookForUpdate(); await refresh(); } },
  'check-updates': async () => { await lookForUpdate(); render(); toast(update ? `Version ${update.version} is ready.` : 'No newer version in that folder.'); },
  'check-online': async () => { await lookForUpdate(true); render(); toast(update ? `Version ${update.version} is ready.` : /^Last/.test(onlineSays) ? 'You have the newest version.' : onlineSays); },
  'update-found': () => installBox(update),
  'update-file': async () => { const path = await invoke('pick', { kind: 'update' }); if (path) installBox(await invoke('check_update', { path })); },
  'use-drive': async () => { await invoke('set_setting', { key: 'second', value: B.google_drive }); await actions.backup(); },
  'add-type': () => { drawTypes([...typedTypes(), { name: '', rate: '' }]); $('types').lastElementChild.children[0].focus(); },
  'save-types': async () => {
    const list = typedTypes().filter(t => t.name.trim() || t.rate).map(t => {
      const rate_cents = t.rate ? parseRate(t.rate) : null;
      if (t.rate && rate_cents === null) throw `Enter the rate for ${t.name || 'that type'} as dollars, such as 85 or 85.50.`;
      return { name: t.name, rate_cents };
    });
    await invoke('save_work_types', { list });
    await refresh();
    if (!S.timer) projectPicked();
    toast('Work types saved.');
  },
  'add-cad': addCad,
  wake: async () => { await invoke('reminder_wake'); await drawReminderStatus(); },
  'no-second': async () => { await invoke('set_setting', { key: 'second', value: null }); await refresh(); },
};
document.addEventListener('click', e => {
  const b = e.target.closest('button,tr[data-id]');
  if (!b || b.closest('dialog') || b.closest('#toast')) return;
  if (b.dataset.do) return attempt(actions[b.dataset.do]);
  if (b.dataset.tab) { tab = b.dataset.tab; shown = 300; return render(); }
  if (b.dataset.range) { const [from, to] = b.dataset.range === 'all' ? [null, null] : monthRange(+b.dataset.range); Object.assign(filter, { from, to }); return drawReports(); }
  if (b.dataset.project) return projectDialog(S.projects.find(p => p.id === b.dataset.project));
  if (b.dataset.id) return entryDialog(S.entries.find(x => x.id === b.dataset.id));
});
$('add').onclick = () => entryDialog();
$('search').oninput = () => { shown = 300; drawLog(); };

let ticks = 0;
setInterval(async () => {
  if ($('app').hidden) return;
  try {
    if (S.timer) { S.timer = await invoke('timer'); drawClock(); }
    if (ticks % 1800 === 0) { await lookForUpdate(ticks % 21600 === 0 && !B.settings.online_off); if (update && tab === 'settings' && !$('dialog').open) render(); }
    if (++ticks % 20 === 0) {
      B = await invoke('backup_state');
      if (iso(new Date()) !== S.today && !$('dialog').open) await refresh(); else { drawBackupStatus(); if (tab === 'settings') await drawReminderStatus(); }
    }
  } catch (e) { console.error(e); }
}, 1000);
window.__TAURI__.event.listen('changed', async () => {
  const timing = !!S.timer;
  if (tab !== 'settings') await refresh();
  else {
    S = await invoke('load'); // leave half-typed settings alone
    B = await invoke('backup_state');
    drawTimer();
    drawSide();
  }
  if (timing && !S.timer) timerSaved(); // from the small timer
});
// Has its own box, so an entry she is typing stays as it is underneath.
window.__TAURI__.event.listen('closing', () => {
  if (!$('closing').open) $('closing').showModal();
  $('closing-min').focus();
  invoke('close_shown');
});
$('closing-cancel').onclick = () => $('closing').close();
$('closing-min').onclick = () => { $('closing').close(); attempt(() => invoke('close_answer', { minimize: true })); };
$('closing-close').onclick = () => { $('closing').close(); attempt(() => invoke('close_answer', { minimize: false })); };
window.__TAURI__.event.listen('describe', () => { $('t-work').focus(); toast('Describe the work, then save.'); });
refresh();
