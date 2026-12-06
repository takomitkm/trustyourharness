// Phase 3 端到端（真实浏览器 + 真实 Rust WASM Core）：
//   真实输入 → ChatComposer/TextareaEditor → WasmEngine → WASM Rust Runtime → 回环传输 → Outbox Accepted → UI 更新
// 运行（校机）：node verify/demo2-wasm.mjs
import assert from 'node:assert/strict';
import { chromium } from 'playwright-core';
import { startDemoServer } from './demo-server.mjs';

const server = await startDemoServer();
// CI（ubuntu runner）无 msedge：CE_BROWSER_CHANNEL=chromium → bundled chromium。
const launchChannel = () => {
  const channel = process.env.CE_BROWSER_CHANNEL;
  return channel && channel !== "chromium" ? channel : undefined;
};
const browser = await chromium.launch({ channel: launchChannel(), headless: true });
const context = await browser.newContext();
const page = await context.newPage();
const errors = [];
page.on('pageerror', (error) => { errors.push(String(error)); console.log('[pageerror]', String(error).slice(0, 300)); });
page.on('console', (message) => { const text = message.text(); if (message.type() === 'error' || text.includes('[wasm-engine]') || text.includes('Error')) console.log('[page]', text.slice(0, 300)); });

const results = [];
const check = (name, cond, detail) => { results.push({ name, pass: Boolean(cond), detail }); console.log(`${cond ? '✔' : '✖'} ${name}${cond ? '' : ` — ${detail}`}`); };
const snapshot = () => page.evaluate(() => {
  const view = window.composerTest.engine.getSnapshot();
  return {
    text: view.state.draft.snapshot.text,
    admitting: view.admitting, sending: view.sending, closed: view.closed,
    submissions: view.state.submissions.map((submission) => ({ id: submission.id, status: submission.status, text: submission.snapshot.text, reason: submission.reason, attemptId: submission.attemptId, attempts: submission.attempts })),
    activeTurn: view.state.activeTurn, revision: view.state.revision,
  };
});
const waitStatus = (status) => page.waitForFunction((status) =>
  window.composerTest.engine.getSnapshot().state.submissions[0]?.status === status, status)
  .catch(async (error) => {
    const probe = await page.evaluate(async () => {
    const start = Date.now();
    try {
      const response = await fetch(new URL('api/stats', location.href));
      return `stats-ok ${Date.now() - start}ms`;
    } catch (error) {
      return `stats-fail ${String(error)} ${Date.now() - start}ms`;
    }
  });
  console.log('waitStatus failed:', status, '— probe:', probe, '— snapshot:', JSON.stringify(await snapshot()) + ' pending=' + await page.evaluate(() => window.composerTest.engine.pendingCount?.() ?? 'n/a'), '— errors:', JSON.stringify(errors), '— stats:', JSON.stringify(await (await fetch(new URL('api/stats', server.url))).json()));
    throw error;
  });

// 1. 真实输入 → Enter → Accepted（首要链路全通）
const scope = `wasm-e2e-${Date.now()}`; // IndexedDB 跨 run 持久：唯一 scope 隔离每次验证。
await page.goto(`${server.url}?scope=${scope}&editor=text&wasm=1&timeout=5000`);
await page.waitForFunction(() => Boolean(window.composerTest?.engine));
check('WASM 引擎已加载', await page.evaluate(() => window.composerTest.engine.constructor.name) === 'WasmEngine', await page.evaluate(() => window.composerTest.engine.constructor.name));
await page.getByTestId('editor').fill('你好 Bridge');
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.draft.snapshot.text === '你好 Bridge');
await page.getByTestId('editor').press('Enter');
await waitStatus('accepted');
let view = await snapshot();
check('端到端：真实输入 → Outbox Accepted', view.submissions[0]?.status === 'accepted' && view.submissions[0]?.text === '你好 Bridge', JSON.stringify(view.submissions));
check('交接后草稿清空（FM01）', view.text === '', view.text);
const stats = await (await fetch(`${server.url}api/stats`)).json();
check('宿主收到一条消息（回环 fixture）', stats.messages.length === 1 && stats.messages[0].snapshot.text === '你好 Bridge', JSON.stringify(stats.messages.map((message) => message.snapshot.text)));

// 2. hold 场景（正确前置：先结束 step 1 的轮次，A 才会走 start 派发进 sending）
await page.getByTestId('end-turn').click();
await page.getByTestId('scenario').selectOption('hold');
await page.getByTestId('editor').fill('A');
await page.getByTestId('editor').press('Enter');
await page.waitForFunction(async () => (await (await fetch(new URL('api/stats', location.href))).json()).held > 0);
view = await snapshot();
const holdA = view.submissions.find((submission) => submission.text === 'A');
check('hold：A 在途 sending', holdA?.status === 'sending' && view.sending === true, JSON.stringify(view.submissions.map((submission) => `${submission.text}:${submission.status}`)));
await page.getByTestId('editor').fill('B');
await page.getByTestId('release').click();
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.find((submission) => submission.snapshot.text === 'A')?.status === 'accepted');
view = await snapshot();
check('release 后 A Accepted', view.submissions.find((submission) => submission.text === 'A')?.status === 'accepted', JSON.stringify(view.submissions.map((submission) => `${submission.text}:${submission.status}`)));
check('迟到接纳不擦 B 草稿（FM02）', view.text === 'B', view.text);

// 3. 队列：A 接纳后轮次激活，C 排队（FM11）；end-turn 后派发并接纳（FM12）——按文本定位。
await page.getByTestId('scenario').selectOption('normal');
await page.getByTestId('editor').fill('C');
await page.getByTestId('editor').press('Enter');
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.find((submission) => submission.snapshot.text === 'C')?.status === 'queued')
  .catch(async (error) => {
    console.log('C-queue wait failed:', JSON.stringify(await snapshot()));
    throw error;
  });
view = await snapshot();
check('忙时 C 排队（FM11 持久快照）', view.submissions.find((submission) => submission.text === 'C')?.status === 'queued' && view.text === '', JSON.stringify(view.submissions.map((submission) => `${submission.text}:${submission.status}`)) + ' turn=' + view.activeTurn);
await page.getByTestId('end-turn').click();
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.find((submission) => submission.snapshot.text === 'C')?.status === 'accepted');
check('end-turn 后 C 派发并 Accepted（FM12）', (await snapshot()).submissions.find((submission) => submission.text === 'C')?.status === 'accepted');

// 4. 取消全部场景收尾：无页面错误
// 7. 无未捕获错误
// IDB 持久化：reload 后 Outbox Accepted 恢复
await page.reload();
await page.waitForFunction(() => Boolean(window.composerTest?.engine), { timeout: 15000 });
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.length > 0, { timeout: 10000 });
const reloaded = await page.evaluate(() => {
  const view = window.composerTest.engine.getSnapshot();
  return { count: view.state.submissions.length, status: view.state.submissions[0]?.status, text: view.state.submissions[0]?.snapshot?.text };
});
check('reload 后 Outbox 恢复', reloaded.count > 0 && reloaded.status === 'accepted', JSON.stringify(reloaded));
check('reload 后文本正确', reloaded.text === '你好 Bridge', reloaded.text);

// 任务 03：重载后**还能继续写**——恢复的存储 revision 必须进 Bridge，
// 否则重载后的第一次 CAS 必冲突（expected=0 而库里 revision>0）。
await page.getByTestId('editor').fill('reload 之后再写');
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.draft.snapshot.text === 'reload 之后再写', undefined, { timeout: 10000 });
await page.getByTestId('editor').press('Enter');
await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.length >= 2, undefined, { timeout: 10000 });
await waitStatus('accepted');
const afterReloadWrite = await snapshot();
const second = afterReloadWrite.submissions.find((submission) => submission.text === 'reload 之后再写');
// 重载后 active_turn 仍活跃（恢复的台账里 finished_turns 含旧轮次）⇒ 新提交按
// queue 模式入队（FM11），不是立即派发。任务 03 的验收点是"**不因 CAS 冲突失败**"：
// 冲突失败会落 paused/uncertain（回 Persisted{ok:false} → FM14 暂停），
// 而排队是正常业务语义。
const paused = await page.evaluate(() => window.composerTest.engine.getSnapshot().paused);
check('重载后可继续提交（任务 03：revision 已恢复，未冲突）',
  (second?.status === 'queued' || second?.status === 'accepted') && !paused,
  JSON.stringify({ second: second?.status, paused, subs: afterReloadWrite.submissions.map((x) => `${x.text}:${x.status}`) }));
// 结束轮次后队列推进 → 真正派发并到达宿主（证明这条不是"卡住"，是排队）。
const activeTurn = await page.evaluate(() => window.composerTest.engine.getSnapshot().state.activeTurn);
if (activeTurn) {
  await page.getByTestId('end-turn').click();
  await page.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.some((submission) => submission.text === 'reload 之后再写' && submission.status === 'accepted'), undefined, { timeout: 10000 }).catch(() => {});
}
const statsAfter = await (await fetch(`${server.url}api/stats`)).json();
check('重载后的提交在轮次结束后到达宿主', statsAfter.messages.some((message) => message.snapshot.text === 'reload 之后再写'), JSON.stringify(statsAfter.messages.map((message) => message.snapshot.text)));

// 任务 03 完成标准 2：事务中止（put 已发出、事务完成前 abort）不能报成功，且可恢复。
const abortScope = `wasm-abort-${Date.now()}`;
const abortPage = await context.newPage();
abortPage.on('pageerror', (error) => { errors.push(String(error)); console.log('[abort pageerror]', String(error).slice(0, 300)); });
await abortPage.goto(`${server.url}?scope=${abortScope}&editor=text&wasm=1&timeout=5000`);
await abortPage.waitForFunction(() => Boolean(window.composerTest?.engine));
const statsBeforeAbort = (await (await fetch(`${server.url}api/stats`)).json()).messages.length;
// 受控夹具：在 put 请求发出后、事务完成前 abort——只对"含 submission"的落盘生效。
await abortPage.evaluate(() => {
  const proto = IDBObjectStore.prototype;
  const original = proto.put;
  window.__origPut = original;
  window.__abortFired = 0;
  proto.put = function (value, ...rest) {
    const request = original.call(this, value, ...rest);
    let hasSubmission = false;
    try {
      const state = JSON.parse(value?.state ?? 'null');
      hasSubmission = (state?.submissions?.length ?? 0) > 0;
    } catch {
      hasSubmission = false;
    }
    if (hasSubmission) {
      window.__abortFired += 1;
      const transaction = this.transaction;
      queueMicrotask(() => { try { transaction.abort(); } catch { /* 已结束 */ } });
    }
    return request;
  };
});
await abortPage.getByTestId('editor').fill('abort test');
await abortPage.getByTestId('editor').press('Enter');
await abortPage.waitForFunction(() => window.composerTest.engine.getSnapshot().paused === true, undefined, { timeout: 10000 });
const abortView = await abortPage.evaluate(() => {
  const view = window.composerTest.engine.getSnapshot();
  return { paused: view.paused, abortFired: window.__abortFired, statuses: view.state.submissions.map((s) => s.status) };
});
const statsAfterAbort = (await (await fetch(`${server.url}api/stats`)).json()).messages.length;
check('事务中止：未报成功（无 accepted）', abortView.abortFired > 0 && !abortView.statuses.includes('accepted'), JSON.stringify(abortView));
check('事务中止：宿主未收到派发', statsAfterAbort === statsBeforeAbort, JSON.stringify({ before: statsBeforeAbort, after: statsAfterAbort }));
check('事务中止：运行时暂停（可恢复失败路径）', abortView.paused === true, JSON.stringify(abortView));
// 恢复：解除受控夹具（否则恢复后的落盘也会被 abort），再 resume →
// 排队消息派发并接纳、到达宿主（不是卡死）。
await abortPage.evaluate(() => { IDBObjectStore.prototype.put = window.__origPut; });
await abortPage.evaluate(() => window.composerTest.engine.resume());
await abortPage.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.some((s) => s.status === 'accepted'), undefined, { timeout: 10000 });
const statsAfterResume = (await (await fetch(`${server.url}api/stats`)).json()).messages.length;
check('事务中止后可恢复（resume → accepted → 宿主收到）', statsAfterResume === statsBeforeAbort + 1, JSON.stringify({ before: statsBeforeAbort, afterResume: statsAfterResume }));
await abortPage.close();

// 任务 03 完成标准 3：同 scope 两个宿主从旧 revision 写入，后提交者冲突、不覆盖、不派发。
const conflictScope = `wasm-conflict-${Date.now()}`;
const conflictB = await context.newPage();
const conflictA = await context.newPage();
for (const target of [conflictB, conflictA]) {
  target.on('pageerror', (error) => { errors.push(String(error)); console.log('[conflict pageerror]', String(error).slice(0, 300)); });
}
await conflictB.goto(`${server.url}?scope=${conflictScope}&editor=text&wasm=1&timeout=5000`);
await conflictB.waitForFunction(() => Boolean(window.composerTest?.engine));
await conflictB.getByTestId('editor').fill('B draft');
await conflictB.waitForTimeout(500); // 让 B 的防抖写落地（它的账本带上自己的 revision）
await conflictA.goto(`${server.url}?scope=${conflictScope}&editor=text&wasm=1&timeout=5000`);
await conflictA.waitForFunction(() => Boolean(window.composerTest?.engine));
await conflictA.getByTestId('editor').fill('A wins');
await conflictA.getByTestId('editor').press('Enter');
await conflictA.waitForFunction(() => window.composerTest.engine.getSnapshot().state.submissions.some((s) => s.status === 'accepted'), undefined, { timeout: 10000 });
const statsBeforeConflict = (await (await fetch(`${server.url}api/stats`)).json()).messages.length;
await conflictB.getByTestId('editor').press('Enter'); // B 的账本停在 A 写之前 → CAS 冲突
await conflictB.waitForFunction(() => window.composerTest.engine.getSnapshot().paused === true, undefined, { timeout: 10000 });
const conflictBView = await conflictB.evaluate(() => {
  const view = window.composerTest.engine.getSnapshot();
  return { paused: view.paused, statuses: view.state.submissions.map((s) => s.status) };
});
check('两宿主冲突：后写者暂停且未 accepted', conflictBView.paused === true && !conflictBView.statuses.includes('accepted'), JSON.stringify(conflictBView));
const conflictRecord = await conflictB.evaluate(async (scope) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open('composer-bridge-state', 1);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return await new Promise((resolve) => {
    const tx = db.transaction('scopes', 'readonly');
    const req = tx.objectStore('scopes').get(scope);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
}, conflictScope);
check('两宿主冲突：库中仍为先写者内容（未覆盖）', typeof conflictRecord?.state === 'string'
  && conflictRecord.state.includes('A wins') && !conflictRecord.state.includes('B draft'),
  JSON.stringify({ revision: conflictRecord?.revision, hasA: conflictRecord?.state?.includes('A wins'), hasB: conflictRecord?.state?.includes('B draft') }));
const statsAfterConflict = (await (await fetch(`${server.url}api/stats`)).json()).messages.length;
check('两宿主冲突：冲突方未派发到宿主', statsAfterConflict === statsBeforeConflict, JSON.stringify({ before: statsBeforeConflict, after: statsAfterConflict }));
await conflictB.close();
await conflictA.close();

// 无未捕获错误
check('无未捕获页面错误', errors.length === 0, JSON.stringify(errors));

const failed = results.filter((item) => !item.pass);
for (const item of results) console.log(`${item.pass ? '✔' : '✖'} ${item.name}${item.pass ? '' : ` — ${item.detail}`}`);
console.log(`\n${results.length - failed.length}/${results.length} passed`);
await browser.close();
await server.close();
process.exit(failed.length ? 1 : 0);
