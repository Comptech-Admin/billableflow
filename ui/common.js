'use strict';
const invoke = window.__TAURI__.core.invoke;
const $ = id => document.getElementById(id);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// Display helpers. Amounts always arrive already rounded, in cents.
const money = c => (c / 100).toLocaleString('en-US', { style: 'currency', currency: 'USD' });
const hm = m => `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`;
const clock = ms => { const s = Math.floor(ms / 1000); return `${hm(Math.floor(s / 60))}:${String(s % 60).padStart(2, '0')}`; };
const dateOf = d => { const [y, m, n] = d.split('-').map(Number); return new Date(y, m - 1, n); };
const iso = d => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const day = d => { const x = dateOf(d); return x.toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric', ...(d.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }) }); };
const when = t => { const d = new Date(t); return (iso(d) === S.today ? 'Today, ' : d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' }) + ', ') + d.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }); };
const whenIn = t => when(t).replace(/^Today/, 'today');
// Work she may have forgotten to charge for. Marking it as right clears this.
const forgotten = e => !e.amount_cents && !e.no_charge && !e.billed_at;
const statusOf = e => !e.billable ? 'Non-billable' : e.billed_at ? 'Billed' : 'Unbilled';
const plural = (n, w) => `${n.toLocaleString('en-US')} ${n === 1 ? w : w === 'entry' ? 'entries' : w + 's'}`;

function parseRate(s) {
  const t = s.replace(/[$,\s]/g, '');
  if (!/^\d+(\.\d{0,2})?$|^\.\d{1,2}$/.test(t)) return null;
  return Math.round(parseFloat(t) * 100);
}
// "1:30", "1.5", "1h 30m" and "90m" all mean an hour and a half.
function parseTime(s) {
  const t = s.trim().toLowerCase();
  let m;
  if ((m = t.match(/^(\d*):([0-5]\d)$/))) return (+m[1] || 0) * 60 + +m[2];
  if ((m = t.match(/^(\d+|\d*\.\d+)\s*h?$/))) return Math.round(+m[1] * 60);
  if ((m = t.match(/^(?:(\d+)\s*h)?\s*(?:(\d+)\s*m)?$/)) && (m[1] || m[2])) return (+m[1] || 0) * 60 + (+m[2] || 0);
  return null;
}

let S = { projects: [], entries: [], work_types: [], timer: null, today: iso(new Date()) };

const options = (sel) => {
  const list = S.projects.filter(p => !p.archived || p.id === sel);
  return [...new Set(list.map(p => p.client))].map(c => `<optgroup label="${esc(c)}">${list.filter(p => p.client === c).map(p => `<option value="${esc(p.id)}" ${p.id === sel ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}</optgroup>`).join('');
};

/* Work types and revisions */
const project = id => S.projects.find(p => p.id === id);
const typeRate = name => S.work_types.find(t => t.name === name)?.rate_cents ?? null;
const rateFor = (projectId, type) => typeRate(type) ?? project(projectId)?.rate_cents ?? 0;
const typeOptions = sel => ['', ...new Set([...S.work_types.map(t => t.name), ...(sel ? [sel] : [])])].map(n => `<option value="${esc(n)}" ${n === (sel || '') ? 'selected' : ''}>${n ? esc(n) : 'Not set'}</option>`).join('');
// Everything used on this project so far, and the next one.
function revisionOptions(projectId, sel) {
  const used = S.entries.filter(e => e.project_id === projectId).map(e => e.revision).concat(sel || '');
  const top = Math.max(0, ...used.map(r => +(r.match(/^Rev (\d+)$/)?.[1] || 0)));
  const list = ['', 'Original', ...Array.from({ length: Math.min(top + 1, 99) }, (_, i) => `Rev ${i + 1}`)];
  return [...new Set([...list, ...(sel ? [sel] : [])])].map(r => `<option value="${esc(r)}" ${r === (sel || '') ? 'selected' : ''}>${r ? esc(r) : 'Not set'}</option>`).join('');
}
const isRevision = r => /^Rev/.test(r);
const lastOn = projectId => S.entries.find(e => e.project_id === projectId);
const detail = e => [e.work_type, e.revision, e.requested_by && `asked by ${e.requested_by}`].filter(Boolean).join(', ');
// Carry on where this project left off, but never repeat a flat price.
const nextJob = project_id => {
  const last = lastOn(project_id);
  return { project_id, flat_cents: null, work: last?.work || '', work_type: last?.work_type || '', revision: last?.revision || '', requested_by: last?.requested_by || '', billable: last?.billable ?? true, rate_cents: rateFor(project_id, last?.work_type) };
};
const latestProject = () => S.entries.find(e => !project(e.project_id)?.archived)?.project_id;
