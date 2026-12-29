// Drives the real program through its window (Linux build, WebKit).
const { spawn, execSync } = require('child_process'); const fs = require('fs');
const DATA = '/tmp/bf-e2e', APP = process.argv[2] || 'target/debug/billableflow', SHOTS = '/tmp/w/shots';
fs.rmSync(DATA, { recursive: true, force: true }); fs.mkdirSync(DATA); fs.mkdirSync(SHOTS, { recursive: true });
const env = { ...process.env, BILLABLEFLOW_DATA: DATA, TZ: 'America/Chicago' };
const sleep = ms => new Promise(r => setTimeout(r, ms));
let id, driver; const base = 'http://127.0.0.1:4444';
const wd = async (m, p, b) => { const r = await fetch(base + p, { method: m, body: b && JSON.stringify(b) }); const j = await r.json(); if (j.value?.error) throw new Error(j.value.message); return j.value; };
const js = (s, ...args) => wd('POST', `/session/${id}/execute/sync`, { script: s, args });
const open = async () => { for (let i = 0; ; i++) try { id = (await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: require('path').resolve(APP) } } } })).sessionId; break; } catch (e) { if (i > 20) throw e; await sleep(300); } await until(() => js("return !document.getElementById('app').hidden || !document.getElementById('recover').hidden"), 'app shown'); };
const close = async () => { await wd('DELETE', `/session/${id}`); await sleep(500); };
const until = async (f, what) => { for (let i = 0; i < 60; i++) { if (await f().catch(() => false)) return; await sleep(100); } throw new Error('timed out: ' + what); };
const text = sel => js('return document.querySelector(arguments[0])?.innerText', sel);
const click = async sel => { await until(() => js('const e=document.querySelector(arguments[0]); return !!e && !e.disabled', sel), 'click ' + sel); await js('document.querySelector(arguments[0]).click()', sel); await sleep(150); };
const set = (sel, v) => js("const e=document.querySelector(arguments[0]); e.value=arguments[1]; e.dispatchEvent(new Event('input',{bubbles:true})); e.dispatchEvent(new Event('change',{bubbles:true}))", sel, v);
const shot = async n => { await sleep(250); fs.writeFileSync(`${SHOTS}/${n}.png`, Buffer.from(await wd('GET', `/session/${id}/screenshot`), 'base64')); };
let bad = 0; const ok = (n, v, got) => { if (!v) bad++; console.log(v ? 'PASS' : 'FAIL', n, v ? '' : JSON.stringify(got)); };
const sql = q => execSync(`python3 -c "import sqlite3,sys;c=sqlite3.connect('${DATA}/records.db');print(c.execute(sys.argv[1]).fetchall());c.commit()" "${q}"`).toString().trim();
const dlgClosed = () => until(() => js("return !document.getElementById('dialog').open"), 'dialog closed');
(async () => {
  driver = spawn('tauri-driver', [], { env, stdio: 'ignore' }); await sleep(700);
  await open(); await js('window.onerror=(m)=>{window.__err=m}'); await shot('01-empty');
  // import
  const d = n => { const t = new Date(Date.now() - n * 864e5); return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, '0')}-${String(t.getDate()).padStart(2, '0')}`; };
  const P = [['h', 'Harlan Homes', 'Lot 14 foundation plan', 85, 40], ['t', 'Tillman Residence', 'Garage slab revision', 95, null], ['b', 'Bayview Builders', 'Pier and beam retrofit', 75, 10], ['o', 'Office', 'Admin', 0, null]];
  const E = [[0, 'h', 'Pier layout and footing details', 105, 1], [0, 'o', 'Email and file cleanup', 25, 0], [1, 'h', 'Slab outline from survey', 190, 1], [1, 't', 'Redline changes, sheet S-2', 80, 1], [1, 'b', 'Call with engineer', 30, 0], [4, 'b', 'Beam schedule and sections', 225, 1], [5, 'b', 'Existing pier plan, 24" piers', 260, 1]];
  fs.writeFileSync(DATA + '/old.json', JSON.stringify({ app: 'BillableFlow', version: 1, projects: P.map(p => ({ id: 'p-' + p[0], client: p[1], name: p[2], rate: p[3], budgetHours: p[4] })), entries: E.map((e, i) => ({ id: 'e-' + i, date: d(e[0]), projectId: 'p-' + e[1], task: e[2], minutes: e[3], billable: !!e[4] })).reverse() }));
  js("importFile(arguments[0])", DATA + '/old.json'); await until(() => text('#dialog h2').then(t => /Import/.test(t)), 'import dialog'); await shot('02-import'); await click('#dialog .go'); await dlgClosed();
  ok('import count', /^7 entries, 15:15 total\s+2 entries with no charge/.test(await text('#foot')), await text('#foot'));
  const total = 14875 + 26917 + 12667 + 28125 + 32500; ok('unbilled total', (await text('.total')) === '$' + (total / 100).toLocaleString('en-US'), await text('.total'));
  js("importFile(arguments[0])", require('path').resolve('core/tests/original-export.csv')); await until(() => text('#dialog h2').then(t => /Import/.test(t)), 'csv dialog'); await shot('02b-csv'); ok('csv preview', /5 entries/.test(await text('#dialog')), await text('#dialog')); await click('#dialog [data-b="0"]');
  // manual entry with own rate
  await click('#add'); await set('#e-project', 'p-t'); await set('#e-work', 'Rush plot set'); await set('#e-time', '1.5'); await set('#e-rate', '$120'); await sleep(150); ok('live amount', (await text('#e-sum')) === '1:30, $180.00', await text('#e-sum')); await shot('03-add'); await click('#dialog .go'); await dlgClosed();
  ok('entry rate kept', sql("select minutes,rate_cents from entries where work='Rush plot set'") === '[(90, 12000)]');
  // bad input
  await click('#add'); await set('#e-work', 'x'); await set('#e-time', 'abc'); await click('#dialog .go'); ok('bad time refused', /1:30/.test(await text('#dialog .err')), await text('#dialog .err')); await click('#dialog [data-b="0"]');
  // rate change does not reprice
  const before = await text('.total'); await click('[data-tab=projects]'); await click('[data-project=p-h]'); await set('#p-rate', '200'); await click('#dialog .go'); await dlgClosed(); ok('rate change keeps past', (await text('.total')) === before, await text('.total')); await shot('04-projects');
  // timer
  await click('[data-tab=log]'); await set('#t-project', 'p-h'); ok('rate from project', (await js("return document.getElementById('t-rate').value")) === '200.00'); await set('#t-work', 'Footing details'); await set('#t-rate', '90'); await click('[data-do=start]'); await sleep(2300); ok('clock runs', /0:00:0[1-4]/.test(await text('#t-clock')), await text('#t-clock'));
  sql("update timer set started_ms = started_ms - 10800000 + 0"); await sleep(1300); ok('three hours', /^3:00:/.test(await text('#t-clock')), await text('#t-clock')); await shot('05-timer');
  // kill hard, reopen
  execSync(`pkill -9 -f "${APP}$" || true`); await wd('DELETE', `/session/${id}`).catch(() => { }); await sleep(600); await open(); await sleep(400); ok('survives kill', /^3:00:/.test(await text('#t-clock')) && !(await js("return document.getElementById('dialog').open")), await text('#t-clock'));
  // away for an hour while closed
  await close(); sql("update timer set started_ms=started_ms-3600000, seen_ms=seen_ms-3600000"); await open(); await until(() => js("return document.getElementById('dialog').open"), 'gap'); await shot('06-gap'); await click('#dialog [data-b="0"]'); await dlgClosed(); await sleep(1200); ok('gap left out', /^3:0[01]:/.test(await text('#t-clock')), await text('#t-clock'));
  await click('[data-do=pause]'); await click('[data-do=resume]'); await click('[data-do=stop]'); await sleep(400); ok('timer saved', /^\[\(18[01], 9000\)\]$/.test(sql("select minutes,rate_cents from entries where work='Footing details'")), sql("select minutes,rate_cents from entries where work='Footing details'")); ok('one-time rate does not carry over', (await js("return document.getElementById('t-rate').value")) === '200.00'); await shot('07-log');
  // edit, delete, undo, billed lock
  await click('[data-id=e-3]'); await set('#e-time', '2:00'); await click('#dialog .go'); await dlgClosed(); ok('edit', sql("select minutes from entries where id='e-3'") === '[(120,)]');
  await click('[data-id=e-3]'); await click('#e-log'); await sleep(200); ok('history', /entry changed/.test(await text('#dialog .log')), await text('#dialog .log')); await click('#dialog [data-b="0"]'); await dlgClosed(); ok('deleted', !(await js("return !!document.querySelector('[data-id=e-3]')"))); await click('#toast button'); await sleep(300); ok('undo', await js("return !!document.querySelector('[data-id=e-3]')"));
  await set('#search', 'bayview'); ok('search', /^3 entries/.test(await text('#foot')), await text('#foot')); await set('#search', '');
  // work types and revisions
  await click('[data-tab=settings]'); await js("const r=[...document.querySelectorAll('.type')].find(x=>x.children[0].value==='Redlines'); r.children[1].value='95'"); await click('[data-do=add-type]'); await js("document.querySelector('.type:last-child').children[0].value='Plotting'"); await click('[data-do=save-types]'); await sleep(300);
  const types = sql('select name,rate_cents from work_types'); ok('types saved', types.includes("('Redlines', 9500)") && types.includes('Plotting'), types); await js("document.getElementById('toast').hidden=true"); await shot('17-types');
  const rateNow = () => js("return document.getElementById('t-rate').value"), job = "select work_type,revision,requested_by,rate_cents from entries where work='Move two piers'";
  await click('[data-tab=log]'); await set('#t-project', 'p-h'); await set('#t-type', 'Redlines'); ok('type fills its rate', await rateNow() === '95.00', await rateNow());
  await set('#t-type', 'Drafting'); ok('type without a rate uses the project rate', await rateNow() === '200.00', await rateNow());
  await set('#t-rate', '150'); await set('#t-type', 'Rush'); ok('typed rate stays', /^150/.test(await rateNow()), await rateNow());
  await set('#t-type', 'Redlines'); ok('asker hidden', await js("return document.getElementById('t-by-box').hidden")); await set('#t-rev', 'Rev 1'); await set('#t-by', 'Sam Ortiz'); await set('#t-work', 'Move two piers'); await click('[data-do=start]'); await sleep(1200); await js("document.getElementById('toast').hidden=true"); await shot('18-revision'); await click('[data-do=stop]'); await sleep(400);
  ok('revision saved', sql(job) === "[('Redlines', 'Rev 1', 'Sam Ortiz', 9500)]", sql(job)); ok('revision in log', /Redlines, Rev 1, asked by Sam Ortiz/.test(await text('#page')));
  ok('next revision offered', await js("return [...document.getElementById('t-rev').options].some(o=>o.value==='Rev 2')")); ok('project carries on', await js("return document.getElementById('t-rev').value+document.getElementById('t-by').value") === 'Rev 1Sam Ortiz');
  await click('[data-tab=reports]'); await click('[data-range=all]'); await set('#r-client', 'Harlan Homes'); await sleep(200); await set('#r-project', 'p-h'); await sleep(300); ok('report breakdowns', /By revision/.test(await text('#page')) && /By work type/.test(await text('#page')), await text('#page')); await js("document.getElementById('toast').hidden=true"); await shot('19-revisions'); await set('#r-client', ''); await sleep(200); await click('[data-tab=log]');
  // flat price, and work with no charge
  const last = 'select minutes,rate_cents,billable,flat_cents,no_charge from entries order by rowid desc limit 1';
  await click('#add'); await set('#e-work', 'Measuring buildings'); await set('#e-time', '1:00'); await set('#e-billable', 'flat'); ok('flat price label', (await text('#e-rate-label')) === 'Flat price' && (await js("return document.getElementById('e-rate').value")) === ''); ok('no charge noticed', /no charge/.test(await text('#e-sum')) && await js("return !document.getElementById('e-free-box').hidden"));
  await set('#e-rate', '350'); ok('flat sum', /1:00, \$350\.00/.test(await text('#e-sum')), await text('#e-sum')); await shot('23-flat'); await click('#dialog .go'); await dlgClosed(); ok('flat saved', sql(last) === '[(60, 0, 1, 35000, 0)]', sql(last)); ok('flat in log', /Flat price\s+\$350\.00/.test(await text('#page')), await text('#page'));
  await set('#t-billable', 'flat'); await set('#t-work', 'Site visit'); await click('[data-do=start]'); await sleep(300); await click('[data-do=stop]'); await sleep(400); ok('timer flat, no price', sql(last) === '[(1, 0, 1, 0, 0)]', sql(last)); ok('told of no charge', /with no charge/.test(await text('#toast'))); ok('flat does not carry over', await js("return document.getElementById('t-billable').value+document.getElementById('t-rate').value") === '195.00', await js("return document.getElementById('t-billable').value+document.getElementById('t-rate').value"));
  await click('[data-do=show-free]'); ok('shows only those', (await js("return document.querySelectorAll('#page tbody tr').length")) === 3); await shot('24-free'); await js("document.querySelector('#toast button').click()"); await sleep(400); ok('marked as right', sql(last) === '[(1, 0, 1, 0, 1)]' && (await js("return document.querySelectorAll('#page tbody tr').length")) === 2, sql(last)); await click('[data-do=show-all]');
  sql("delete from entries where work in ('Measuring buildings','Site visit')"); await js('refresh()'); await sleep(300);
  // small timer
  const small = () => execSync('xdotool search --name "BillableFlow timer" 2>/dev/null || true').toString().trim();
  await set('#t-project', 'p-h'); await js("const c=document.getElementById('t-small'); c.click()"); await sleep(1500); ok('small timer opens', !!small()); execSync(`import -window root ${SHOTS}/25-small-desktop.png`);
  await js("location.href='small.html'"); await until(() => js("return !!document.querySelector('#start')"), 'small page'); await set('#project', 'p-t'); await click('#start'); await until(() => js("return !!document.querySelector('#pause')"), 'small running'); await sleep(1200); await shot('26-small'); ok('small starts the right job', /Garage slab revision/.test(await text('.job')) && sql('select project_id,rate_cents from timer') === "[('p-t', 9500)]", sql('select project_id,rate_cents from timer'));
  const under = () => JSON.parse(fs.readFileSync(DATA + '/settings.json')).small_timer_under, above = () => /ABOVE/.test(execSync(`xprop -id ${small().split('\n').pop()} _NET_WM_STATE`).toString());
  ok('starts on top', !under() && above()); await click('#top'); await sleep(600); ok('can be covered', under() === true && !above()); await shot('28-under');
  await click('#pause'); await until(() => js("return !!document.querySelector('#resume')"), 'small paused'); await click('#resume'); await until(() => js("return !!document.querySelector('#stop')"), 'small resumed');
  sql("update timer set work=''"); await until(() => js('return S.timer.work===""'), 'work emptied'); await click('#stop'); await sleep(300); ok('small will not save without work', sql('select count(*) from timer') === '[(1,)]');
  sql("update timer set work='Slab edge'"); await until(() => js('return S.timer.work==="Slab edge"'), 'work set'); await click('#stop'); await until(() => js("return !!document.querySelector('#start')"), 'small saved'); ok('small saves', sql('select work,project_id from entries order by rowid desc limit 1') === "[('Slab edge', 'p-t')]");
  sql("delete from entries where work='Slab edge'"); await js("location.href='index.html'"); await until(() => js("return !document.getElementById('app').hidden"), 'back'); ok('toggle remembered', await js("return document.getElementById('t-small').checked")); await js("document.getElementById('t-small').click()"); await sleep(600); ok('small timer closes', !small());
  // reminder
  const windows = () => execSync('xdotool search --name "BillableFlow reminder" 2>/dev/null || true').toString().trim(), front = p => fs.writeFileSync(DATA + '/foreground.txt', p);
  front('notepad.exe'); await sleep(3500); ok('no reminder outside CAD', !windows());
  front('acad.exe'); await sleep(5000); ok('reminder window opens', !!windows()); execSync(`import -window root ${SHOTS}/20-desktop.png`);
  // the same page, opened in the window the driver can reach
  await js("location.href='reminder.html'"); await until(() => js("return !!document.querySelector('[data-from]')"), 'reminder page'); await shot('21-reminder'); ok('reminder carries the job', /Move two piers, Redlines, Rev 1, asked by Sam Ortiz, \$95\.00/.test(await text('#more')), await text('#more'));
  await click('[data-from]'); await sleep(1500); ok('starts from when drawing began', /^\[\([3-9]\d\d\d|^\[\(1\d\d\d\d/.test(sql('select seen_ms-started_ms from timer')), sql('select seen_ms-started_ms from timer')); ok('start closes it', !windows());
  await js("location.href='index.html'"); await until(() => js("return !document.getElementById('app').hidden"), 'back'); ok('main shows the timer', /running/.test(await text('#t-state'))); await click('[data-do=pause]'); await sleep(5000); ok('reminds when paused', !!windows());
  await js("location.href='reminder.html'"); await until(() => js("return !!document.querySelector('[data-a=resume]')"), 'paused page'); await shot('22-paused'); await click('[data-a=resume]'); await sleep(1500); ok('resumed', sql('select started_ms is not null from timer') === '[(1,)]' && !windows());
  await js("location.href='index.html'"); await until(() => js("return !document.getElementById('app').hidden"), 'back'); await click('[data-do=discard]'); await click('#dialog .go'); await dlgClosed(); await sleep(5000); ok('asks again later', !!windows());
  await js("invoke('reminder_answer',{answer:'later'})"); await sleep(1500); ok('not now closes it', !windows()); await sleep(3500); ok('and stays quiet', !windows());
  await click('[data-tab=settings]'); await sleep(300); ok('settings say why', /Last saw AutoCAD in use today.*You asked it to stay quiet until/.test(await text('#r-status')), await text('#r-status')); await js("document.getElementById('r-status').scrollIntoView({block:'center'})"); await shot('27-status'); await click('[data-do=wake]'); await sleep(2500); ok('asks again when told to', !!windows());
  await js("invoke('reminder_answer',{answer:'today'})"); await sleep(1500); await set('#t-work', 'x'); await click('[data-do=start]'); await sleep(1500); await click('[data-do=pause]'); await sleep(4500); ok('today lasts through the timer', !windows()); await click('[data-do=discard]'); await click('#dialog .go'); await dlgClosed(); await click('[data-tab=log]');
  fs.rmSync(DATA + '/foreground.txt');
  // reports
  await click('[data-tab=reports]'); await click('[data-range=all]'); await set('#r-client', 'Bayview Builders'); await sleep(300); ok('report total', /\$606\.25$/.test(await text('#foot')), await text('#foot')); await shot('08-report');
  await js("invoke('save_csv',{filter,path:arguments[0]}).then(()=>window.__csv=1,e=>window.__csv=e)", DATA + '/r.csv'); await sleep(300); ok('csv', fs.readFileSync(DATA + '/r.csv', 'utf8').split('\r\n').length === 5);
  await click('[data-do=bill]'); await click('#dialog .go'); await dlgClosed(); ok('billed', sql("select count(*) from entries where billed_at is not null") === '[(2,)]'); await click('[data-tab=log]'); await click('[data-id=e-5]'); ok('locked', await js("return document.getElementById('e-time').disabled")); await shot('09-locked'); await js("document.getElementById('dialog').close()");
  // backups
  fs.mkdirSync(DATA + '/drive'); await js("invoke('set_setting',{key:'second',value:arguments[0]}).then(actions.backup)", DATA + '/drive'); await sleep(900); ok('second copy', fs.readdirSync(DATA + '/drive').length === 1); await click('[data-tab=backups]'); await sleep(300); await shot('10-backups');
  const snap = sql('select id,minutes,rate_cents,billed_at,deleted_at from entries order by id'); await click('[data-tab=log]'); await click('[data-id=e-0]'); await click('#dialog [data-b="0"]'); await dlgClosed(); await click('[data-tab=backups]'); await sleep(300);
  await click('[data-restore="0"]'); await until(() => js("return document.getElementById('dialog').open"), 'restore dialog'); await shot('11-restore'); await click('#dialog .go'); await dlgClosed(); ok('restored', sql('select id,minutes,rate_cents,billed_at,deleted_at from entries order by id') === snap);
  // settings, updates, help
  await click('[data-tab=settings]'); await set('#s-name', 'Gulf Drafting'); await sleep(200); fs.mkdirSync(DATA + '/updates'); fs.writeFileSync(DATA + '/updates/BillableFlow-Setup-9.0.0.exe', Buffer.concat([Buffer.from('MZ'), Buffer.from('BillableFlow Setup', 'utf16le')]));
  await js("invoke('set_setting',{key:'updates',value:arguments[0]}).then(refresh).then(actions['check-updates'])", DATA + '/updates'); await sleep(500); ok('update noticed', /9\.0\.0 is ready/.test(await text('#page')) && await js("return !document.getElementById('dot').hidden"), await text('#page')); await shot('14-settings');
  await click('[data-do=update-found]'); await shot('15-update'); await click('#dialog [data-b="0"]'); await js("invoke('check_update',{path:arguments[0]}).catch(e=>window.__u=e)", DATA + '/old.json'); await sleep(200); ok('wrong update file refused', /not a BillableFlow update/.test(await js('return window.__u')));
  await click('[data-tab=help]'); await sleep(500); ok('help opens', await js("return document.querySelector('iframe').contentDocument.body.innerText.length > 1500")); await shot('16-help');
  await click('[data-tab=reports]'); await sleep(300); ok('name on reports', /Gulf Drafting/.test(await js("return document.querySelector('.print-head').textContent"))); await click('[data-tab=backups]');
  // folder goes away
  fs.renameSync(DATA + '/drive', DATA + '/gone'); fs.writeFileSync(DATA + '/drive', 'x'); await js('actions.backup()'); await sleep(900); ok('warns when second folder fails', /this PC only/.test(await text('#alert')), await text('#alert')); await shot('12-warning');
  ok('no script errors', !(await js('return window.__err')), await js('return window.__err'));
  // installing an update: a stand-in setup file that is a shell script starting with MZ
  await set('#t-work', 'During update'); await click('[data-do=start]');
  const setup = DATA + '/updates/BillableFlow-Setup-9.0.0.exe'; fs.writeFileSync(setup, Buffer.concat([Buffer.from(`MZ=1\necho "$1" > ${DATA}/setup-ran\nexit 0\n`), Buffer.from('BillableFlow Setup', 'utf16le')])); fs.chmodSync(setup, 0o755);
  await js("invoke('install_update',{path:arguments[0]}).catch(e=>window.__u=e)", setup); await sleep(1500);
  // Linux cannot run a Windows setup file, so this proves the backup and check come first and a refusal leaves the program open.
  ok('update hand-off reached', /would not start the update/.test(await js('return String(window.__u)')), await js('return String(window.__u)')); ok('update backs up first', fs.readdirSync(DATA + '/BillableFlow Backups').some(f => /before-update/.test(f)));
  // closing with the X
  const x = title => execSync(`wmctrl -F -c "${title}"`), MAIN = 'BillableFlow - Time tracking for drafters', alive = () => { try { execSync('pgrep -x billableflow'); return true; } catch { return false; } }, ran = "select count(*) from timer where started_ms is not null";
  const asked = () => until(() => js("return document.getElementById('closing').open"), 'closing question');
  await click('#add'); await set('#e-work', 'Half typed'); x(MAIN); await asked(); await shot('29-closing'); ok('typing kept', await js("return document.getElementById('e-work').value+document.getElementById('dialog').open") === 'Half typedtrue');
  await sleep(2500); x(MAIN); await sleep(600); ok('second X still asks', alive() && await js("return document.getElementById('closing').open")); await click('#closing-cancel'); ok('cancel', await js("return !document.getElementById('closing').open")); await js("document.getElementById('dialog').close()");
  x(MAIN); await asked(); await click('#closing-min'); await sleep(700); ok('minimized, still timing', /HIDDEN/.test(execSync(`xprop -name "${MAIN}" _NET_WM_STATE`).toString()) && sql(ran) === '[(1,)]');
  x(MAIN); await asked(); await sleep(400); ok('comes back to ask', !/HIDDEN/.test(execSync(`xprop -name "${MAIN}" _NET_WM_STATE`).toString())); await click('#closing-cancel');
  await js("document.getElementById('t-small').click()"); await sleep(1200); x('BillableFlow timer'); await sleep(900); ok('X on the small timer keeps the time', !small() && alive() && sql(ran) === '[(1,)]' && await js("return !document.getElementById('t-small').checked && !document.getElementById('closing').open"));
  x(MAIN); await asked(); await js("setTimeout(()=>document.getElementById('closing-close').click(),50)"); await sleep(2500); ok('close anyway closes', !alive()); ok('time kept', sql(ran) === '[(1,)]');
  await wd('DELETE', `/session/${id}`).catch(() => { }); await open(); ok('still timing after reopening', /running/.test(await text('#t-state')));
  await click('[data-do=pause]'); x(MAIN); await sleep(2500); ok('no question when paused', !alive()); await wd('DELETE', `/session/${id}`).catch(() => { }); await open(); await click('[data-do=resume]');
  await js("document.getElementById('t-small').click()"); await sleep(900); await wd('DELETE', `/session/${id}`).catch(() => { }); await open(); await sleep(900); ok('small timer reopens', !!small()); ok('still coverable after restart', under() === true && !above()); await js("invoke('small_timer_on_top',{on:true})"); await sleep(500); ok('on top again', !under() && above()); await js("document.getElementById('t-small').click()"); await sleep(500); ok('timer kept through update', /^0:00:/.test(await text('#t-clock')) && /running/.test(await text('#t-state')), await text('#t-state')); await click('[data-do=discard]'); await click('#dialog .go'); await dlgClosed();
  // damaged file
  await close(); fs.writeFileSync(DATA + '/records.db', Buffer.alloc(9000, 7)); await open(); await until(() => text('#recover h1').then(Boolean), 'recovery'); await shot('13-recovery'); await click('#recover [data-i="0"]'); await click('#dialog .go'); await until(() => js("return !document.getElementById('app').hidden"), 'recovered'); ok('recovered', sql('select count(*) from entries') !== '[(0,)]' && fs.readdirSync(DATA).some(f => f.includes('.damaged-')));
  await close(); console.log(bad ? bad + ' FAILED' : 'ALL PASSED');
})().catch(async e => { console.log('CRASH', e.message); await shot('crash').catch(() => { }); bad = 1; }).finally(() => { driver.kill(); execSync(`pkill -f "${APP}$" || true`); process.exit(bad ? 1 : 0); });
