'use strict';
// The small timer. It stays above other programs while "Stay on top" is checked.
let shown = null, onTop = true;
const face = t => JSON.stringify(t && [t.project_id, t.work, t.running, !!t.gap]);
const go = fn => async () => { $('err').textContent = ''; try { await fn(); await look(); } catch (e) { $('err').textContent = String(e); } };

async function look() {
  const t = await invoke('timer');
  if (face(t) !== shown) {
    S = await invoke('load');
    draw();
    shown = face(S.timer);
  } else S.timer = t;
  $('clock').textContent = clock(S.timer?.elapsed_ms || 0);
}
function draw() {
  const t = S.timer, picked = $('project')?.value, list = options(picked || latestProject());
  const button = (id, text, kind = '') => `<button class="btn ${kind}" id="${id}">${text}</button>`;
  const buttons = t?.gap ? button('answer', 'Answer a question', 'go wide')
    : t ? button(t.running ? 'pause' : 'resume', t.running ? 'Pause' : 'Resume', t.running ? '' : 'go') + button('stop', 'Stop and save', 'stop')
    : list ? button('start', 'Start', 'go wide') : button('answer', 'Open BillableFlow', 'go wide');
  $('box').innerHTML = `<div class="top"><div class="clock" id="clock"></div><div><div class="sub">${t ? (t.running ? 'Running' : 'Paused') : 'Timer off'}</div><label class="check"><input type="checkbox" id="top" ${onTop ? 'checked' : ''}> Stay on top</label></div></div>
    ${t ? `<div class="job">${esc([project(t.project_id)?.name, t.work].filter(Boolean).join(', '))}</div>` : list ? `<div class="field"><select id="project" aria-label="Project">${list}</select></div>` : '<div class="job">Add a project to start timing.</div>'}
    <div class="pair">${buttons}</div><div class="err" id="err" role="alert"></div>`;
  $('top').onchange = go(async () => { onTop = $('top').checked; await invoke('small_timer_on_top', { on: onTop }); });
  const on = (id, fn) => { if ($(id)) $(id).onclick = go(fn); };
  on('start', () => invoke('timer_start', { job: nextJob($('project').value), from: null }));
  on('pause', () => invoke('timer_action', { action: 'pause' }));
  on('resume', () => invoke('timer_action', { action: 'resume' }));
  on('stop', () => S.timer.work ? invoke('timer_action', { action: 'stop' }) : invoke('show_main', { describe: true }));
  on('answer', () => invoke('show_main'));
}
invoke('backup_state').then(b => { onTop = !b.settings.small_timer_under; }).finally(() => {
  look();
  setInterval(() => look().catch(e => console.error(e)), 1000);
});
