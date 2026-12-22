'use strict';
const answer = a => invoke('reminder_answer', { answer: a });
const time = ms => new Date(ms).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });

async function draw() {
  const r = await invoke('reminder');
  if (!r) return;
  S = await invoke('load');
  const paused = S.timer && !S.timer.running, first = S.entries.find(e => !project(e.project_id)?.archived)?.project_id;
  const list = options(first);
  $('box').innerHTML = `<h1>You are using ${esc(r.program)} and the timer is ${paused ? 'paused' : 'off'}.</h1>${paused
    ? `<p>${esc(project(S.timer.project_id)?.name)}, ${clock(S.timer.elapsed_ms)} so far</p><div class="pair"><button class="btn" data-a="later">Not now</button><button class="btn go" data-a="resume">Resume</button></div>`
    : list ? `<div class="field"><label for="project">Project</label><select id="project">${list}</select></div><div class="sub" id="more"></div>
      <button class="btn go" data-from="${r.since}">Start, counting from ${time(r.since)}</button>
      <div class="pair"><button class="btn" data-from="">Start from now</button><button class="btn" data-a="later">Not now</button></div>`
    : '<p>Add a project to start timing.</p><div class="pair"><button class="btn" data-a="later">Not now</button><button class="btn go" id="open">Open BillableFlow</button></div>'}
    <div class="err" id="err"></div><button class="link" data-a="today">Do not ask again today</button>`;
  const job = () => {
    const project_id = $('project').value, last = lastOn(project_id);
    return { project_id, work: last?.work || '', work_type: last?.work_type || '', revision: last?.revision || '', requested_by: last?.requested_by || '', billable: last?.billable ?? true, rate_cents: rateFor(project_id, last?.work_type) };
  };
  if ($('project')) {
    const more = () => { const j = job(); $('more').textContent = [j.work, detail(j), j.billable ? `${money(j.rate_cents)} an hour` : 'non-billable'].filter(Boolean).join(', '); };
    $('project').onchange = more;
    more();
  }
  const go = fn => async () => { try { await fn(); } catch (e) { $('err').textContent = String(e); } };
  document.querySelectorAll('[data-a]').forEach(b => { b.onclick = go(() => answer(b.dataset.a)); });
  document.querySelectorAll('[data-from]').forEach(b => { b.onclick = go(() => invoke('timer_start', { job: job(), from: +b.dataset.from || null })); });
  if ($('open')) $('open').onclick = go(async () => { await invoke('show_main'); await answer('later'); });
}
draw();
