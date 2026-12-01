// E3c 端到端：IDB 持久化（FM09）+ 菜单悬停高亮 + Phase C V2 记录/迁移。
// 判据（D020 + 任务 02/07）：
//   IDB：提交 → `<scope>:v2` 键有 V2 信封记录；reload → outbox 恢复 + 草稿恢复；
//        未提交草稿 reload 后保留（FM09「更新的草稿原样保留」）。
//   迁移：旧键 `<scope>`（裸 ScopeState JSON）只读 → 首次启动迁移到 v2 键；
//        重载可编辑可提交；删除 v2 键后重载可安全重试；未知版本阻断覆盖。
//   悬停：hover 第 N 项 → aria-selected 到位（TS onHighlight 契约）。
import { writeFile, mkdir, cp, rm } from "node:fs/promises";
import { chromium } from "playwright-core";
import { startStaticServer, INDEX_HTML } from "./static-server.mjs";

const distRoot = new URL("./dist/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
await rm(distRoot, { recursive: true, force: true }); // 每轮清旧 dist：防遗留产物冒充绿灯（任务 04 钻取抓回）
await mkdir(distRoot, { recursive: true });
await cp(new URL("../vendor/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), distRoot, { recursive: true });
await writeFile(distRoot + "index.html", INDEX_HTML);

const scope = `idb-e2e-${Date.now()}`; // IDB 跨 reload 持久：唯一 scope 隔离每次验证
const launchChannel = () => {
  const channel = process.env.CE_BROWSER_CHANNEL;
  return channel && channel !== "chromium" ? channel : undefined;
};
const server = await startStaticServer(distRoot);
const browser = await chromium.launch({ channel: launchChannel(), headless: true });
const context = await browser.newContext();
const page = await context.newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(String(e).slice(0, 200)));
page.on("console", (m) => { const t = m.text(); if (m.type() === "error" || t.startsWith("idb:")) console.log("[console]", t.slice(0, 160)); });

const results = [];
const check = (name, cond, detail) => { results.push({ name, pass: Boolean(cond), detail }); console.log(`${cond ? "✔" : "✖"} ${name}${cond ? "" : ` — ${detail}`}`); };
const composerView = () => page.evaluate(() => window.__composerView());
// Phase C：新格式记录在 `<scope>:v2` 键，形状 = { revision, state }，state = V2 信封 JSON。
const v2Key = (target) => `${target}:v2`;
const readRecord = (target, key) => target.evaluate(async (key) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(key);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
}, key);
const readState = (record) => {
  if (typeof record === "string") return record;
  if (record && typeof record.state === "string") return record.state;
  return null;
};
const parseEnvelope = (record) => {
  try { return JSON.parse(readState(record) ?? "null"); } catch { return null; }
};
// 信封 payload 里的纯文本投影（结构化 content 的 text 节点拼接）。
const payloadText = (envelope) => ((envelope?.payload?.draft?.content?.document?.blocks ?? [])
  .map((block) => (block.children ?? []).map((child) => child.text ?? "").join(""))
  .join("\n"));

await page.goto(`${server.url}?editor=taino&scope=${scope}`);
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });

// 1. IDB 持久化：提交 → v2 键有 V2 信封记录
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("persisted hello");
await page.keyboard.press("Enter");
await page.waitForFunction(() => window.__composerView()?.state?.submissions?.[0]?.status === "accepted", undefined, { timeout: 15000 });
// 防抖写循环落地：轮询 IDB 直到 accepted 提交进记录（最终态=最新快照）。
await page.waitForFunction(async (key) => {
  const db = await new Promise((resolve) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!db) return false;
  const rec = await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(key);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
  const st = (() => {
    try {
      const pp = JSON.parse((rec && typeof rec === "object" && typeof rec.state === "string") ? rec.state : rec ?? "null");
      const subs = pp?.payload?.submissions ?? [];
      const draft = (pp?.payload?.draft?.content?.document?.blocks ?? [])
        .map((block) => (block.children ?? []).map((child) => child.text ?? "").join("")).join("\n");
      return subs.length + ":" + (subs[0]?.status ?? "-") + ":" + draft;
    } catch { return "unparsed"; }
  })();
  if (!window.__pollLog) window.__pollLog = [];
  window.__pollLog.push(st);
  return st.startsWith("1:accepted");
}, v2Key(scope), { timeout: 15000, polling: 100 }).catch((e) => console.log("IDB poll timeout:", String(e).slice(0, 80)));
const record = await readRecord(page, v2Key(scope));
const pollLog = await page.evaluate(() => window.__pollLog ?? []);
console.log("poll sequence:", JSON.stringify(pollLog.slice(0, 10)));
const stateJson = readState(record);
const envelope = parseEnvelope(record);
console.log("1 parsed:", JSON.stringify({
  format: envelope?.format,
  version: envelope?.format_version,
  draftText: payloadText(envelope),
  subs: envelope?.payload?.submissions?.length,
  sub0: envelope?.payload?.submissions?.[0]?.status,
}));
check("1a v2 键有 V2 信封记录", typeof stateJson === "string" && stateJson.includes("persisted hello")
  && envelope?.format === "composer-scope", typeof stateJson === "string" ? stateJson.slice(0, 120) : JSON.stringify(record));
check("1b 记录含 accepted 提交", envelope?.payload?.submissions?.[0]?.status === "accepted", JSON.stringify(envelope?.payload?.submissions?.[0]?.status ?? "unparsed"));
// 任务 02：记录带存储 revision（CAS 依据）且单调递增；Phase C：版本闸门字段。
const revision = (record && typeof record === "object" && typeof record.revision === "number") ? record.revision : -1;
check("1c 记录带存储 revision + 格式版本", revision >= 1 && envelope?.format_version === 1, JSON.stringify({ revision, version: envelope?.format_version }));

// 2. reload 恢复（FM09）：outbox Accepted 恢复
await page.reload();
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await page.waitForTimeout(400);
let view = await composerView();
check("2a reload 后 outbox 恢复（FM09）", view.state.submissions[0]?.status === "accepted"
  && view.state.submissions[0]?.snapshot?.text === "persisted hello", JSON.stringify(view.state.submissions));

// 3. 未提交草稿 reload 保留（FM09：更新的草稿原样保留）
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("draft survives");
await page.waitForTimeout(500);
await page.reload();
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await page.waitForTimeout(400);
view = await composerView();
check("3 未提交草稿 reload 保留（FM09）", view.state.draft.snapshot.text === "draft survives", JSON.stringify(view.state.draft.snapshot.text));

// 4. 悬停高亮（TS onHighlight 契约）
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("@");
await page.waitForFunction(() => document.querySelector('[data-testid="candidate-menu"]') !== null, undefined, { timeout: 10000 });
const before = await page.evaluate(() => document.querySelector(".candidate.highlighted")?.textContent);
await page.hover('[data-index="2"]');
await page.waitForTimeout(300);
const after = await page.evaluate(() => document.querySelector(".candidate.highlighted")?.textContent);
check("4 悬停定位高亮（第 3 项）", before !== after && after !== null, JSON.stringify({ before, after }));

// ═══ 6. 写失败不清空编辑器（任务 02 完成标准 4）═══
// 受控夹具 ?persist=fail：落盘直接失败（不写 IDB，回灌 ok=false）。
const failScope = `idb-fail-${Date.now()}`;
const failPage = await context.newPage();
const failErrors = [];
failPage.on("pageerror", (e) => failErrors.push(String(e).slice(0, 200)));
await failPage.goto(`${server.url}?editor=taino&scope=${failScope}&persist=fail`);
await failPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await failPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await failPage.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await failPage.keyboard.type("写失败也不能丢");
await failPage.keyboard.press("Enter");
await failPage.waitForFunction(
  () => window.__composerView()?.runtime?.paused === true,
  undefined,
  { timeout: 10000 },
).catch(() => {});
const failView = await failPage.evaluate(() => window.__composerView());
const failText = await failPage.evaluate(() => document.querySelector('[contenteditable="true"]')?.textContent ?? "");
check("6a 写失败 → 暂停（FM14）", failView?.runtime?.paused === true, JSON.stringify(failView?.runtime));
check("6b 写失败不清空编辑器（失败可见）", failText.includes("写失败也不能丢"), JSON.stringify(failText.slice(0, 80)));
const failRecord = await readRecord(failPage, v2Key(failScope));
check("6c 写失败未落盘到 IDB", failRecord === null, JSON.stringify(failRecord));
check("6d 写失败页零未捕获错误", failErrors.length === 0, JSON.stringify(failErrors));
await failPage.close();

// ═══ 8. 旧格式迁移：旧键（裸 ScopeState JSON）→ v2 键；旧字节只读；可重试 ═══
const legacyScope = `idb-legacy-${Date.now()}`;
// seed = 当前运行时 ScopeState 去掉 content 字段（Phase C 前旧版本正是这么序列化的）。
const legacySeedObj = JSON.parse(JSON.stringify((await composerView()).state));
for (const sub of legacySeedObj.submissions ?? []) delete sub.snapshot?.content;
delete legacySeedObj.draft?.snapshot?.content;
const legacySeed = JSON.stringify(legacySeedObj);
const legacySeedSubs = legacySeedObj.submissions.length;
await page.evaluate(async ({ key, state }) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  await new Promise((resolve, reject) => {
    const tx = db.transaction("scope", "readwrite");
    tx.objectStore("scope").put(state, key);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}, { key: legacyScope, state: legacySeed });
const legacyPage = await context.newPage();
const legacyErrors = [];
legacyPage.on("pageerror", (e) => legacyErrors.push(String(e).slice(0, 200)));
await legacyPage.goto(`${server.url}?editor=taino&scope=${legacyScope}`);
await legacyPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await legacyPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
// 首次启动完成迁移：v2 键出现（rev 1），旧键不动。
await legacyPage.waitForFunction(async (key) => {
  const db = await new Promise((resolve) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!db) return false;
  const rec = await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(key);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
  return typeof rec === "object" && rec !== null && rec.revision >= 1 && typeof rec.state === "string";
}, v2Key(legacyScope), { timeout: 15000, polling: 100 }).catch(() => {});
const legacyView = await legacyPage.evaluate(() => window.__composerView());
check("8a 旧记录迁移后可恢复", legacyView?.state?.submissions?.[0]?.status === "accepted"
  && legacyView?.state?.submissions?.[0]?.snapshot?.text === "persisted hello",
  JSON.stringify(legacyView?.state?.submissions?.[0]?.status ?? "missing"));
const migrated = await readRecord(legacyPage, v2Key(legacyScope));
const migratedEnvelope = parseEnvelope(migrated);
check("8b 新位置= V2 信封（数量/身份保留）", migratedEnvelope?.format === "composer-scope"
  && migratedEnvelope?.format_version === 1
  && migratedEnvelope?.payload?.submissions?.length === legacySeedSubs
  && migratedEnvelope?.payload?.submissions?.[0]?.status === "accepted",
  JSON.stringify({ format: migratedEnvelope?.format, subs: migratedEnvelope?.payload?.submissions?.length }));
const legacyAfter = await readRecord(legacyPage, legacyScope);
check("8c 旧键字节未被改动（只读纪律）", legacyAfter === legacySeed, typeof legacyAfter === "string" ? legacyAfter.slice(0, 80) : JSON.stringify(legacyAfter));
check("8d 迁移页零未捕获错误", legacyErrors.length === 0, JSON.stringify(legacyErrors));
// 重载 → 读 v2；仍可编辑并提交（交接成功即可，排队是 FM11 的正常语义）。
await legacyPage.reload();
await legacyPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await legacyPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await legacyPage.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await legacyPage.keyboard.type("迁移后继续");
await legacyPage.keyboard.press("Enter");
await legacyPage.waitForFunction(
  () => window.__composerView()?.state?.submissions?.length === 2,
  undefined,
  { timeout: 10000 },
).catch(() => {});
const afterReload = await legacyPage.evaluate(() => window.__composerView());
// 恢复的草稿（seed 里有 "@"）会与本次输入拼接——断言"包含"而不是"逐字相等"。
check("8e 迁移后重载仍可编辑与提交", afterReload?.state?.submissions?.length === 2
  && (afterReload?.state?.submissions?.[1]?.snapshot?.text ?? "").includes("迁移后继续"),
  JSON.stringify(afterReload?.state?.submissions?.map((item) => ({ status: item.status, text: item.snapshot?.text }))));
// 断在切换前（v2 键被删）→ 重载安全重试：从旧键再次迁移，旧字节仍不动。
await legacyPage.evaluate(async (key) => {
  const db = await new Promise((resolve) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!db) return;
  await new Promise((resolve) => {
    const tx = db.transaction("scope", "readwrite");
    tx.objectStore("scope").delete(key);
    tx.oncomplete = () => resolve();
    tx.onerror = () => resolve();
  });
}, v2Key(legacyScope));
await legacyPage.reload();
await legacyPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await legacyPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await legacyPage.waitForTimeout(400);
const retried = await readRecord(legacyPage, v2Key(legacyScope));
const retriedEnvelope = parseEnvelope(retried);
check("8f 中断后重试迁移（旧字节仍不动）", retriedEnvelope?.format === "composer-scope"
  && retriedEnvelope?.payload?.submissions?.length === legacySeedSubs
  && (await readRecord(legacyPage, legacyScope)) === legacySeed,
  JSON.stringify({ recreated: retriedEnvelope?.format, subs: retriedEnvelope?.payload?.submissions?.length }));
await legacyPage.close();

// ═══ 9. 未知版本：明确阻止覆盖（不写、显示暂停）═══
const unknownScope = `idb-unknown-${Date.now()}`;
const unknownState = JSON.stringify({ format: "composer-scope", format_version: 99, payload: {} });
await page.evaluate(async ({ key, state }) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  await new Promise((resolve, reject) => {
    const tx = db.transaction("scope", "readwrite");
    tx.objectStore("scope").put({ revision: 5, state }, key);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}, { key: v2Key(unknownScope), state: unknownState });
const unknownPage = await context.newPage();
await unknownPage.goto(`${server.url}?editor=taino&scope=${unknownScope}`);
await unknownPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await unknownPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
// 触发一次 dispatch 刷新运行时标志（阻断 + 暂停）。
await unknownPage.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await unknownPage.keyboard.type("x");
await unknownPage.waitForFunction(
  () => window.__composerView()?.runtime?.paused === true,
  undefined,
  { timeout: 10000 },
).catch(() => {});
const unknownView = await unknownPage.evaluate(() => window.__composerView());
const unknownAfter = await readRecord(unknownPage, v2Key(unknownScope));
check("9a 未知版本 → 运行时暂停（明确阻断）", unknownView?.runtime?.paused === true, JSON.stringify(unknownView?.runtime));
check("9b 未知版本记录未被覆盖", unknownAfter?.revision === 5 && unknownAfter?.state === unknownState,
  JSON.stringify({ revision: unknownAfter?.revision, sameState: unknownAfter?.state === unknownState }));
check("9c 未知版本未派发", !(unknownView?.state?.submissions ?? []).some((item) => item.status === "accepted"),
  JSON.stringify((unknownView?.state?.submissions ?? []).map((item) => item.status)));
await unknownPage.close();

// ═══ 7. 两标签页同 scope 并发写：后写者冲突、不覆盖、不派发 ═══
// 编辑器挂载本身会触发一次落盘，所以编排必须确定：
// 先开 B（写 rev1）→ 再开 A（读 rev1、写 rev2）→ A 提交（rev3，accepted）
// → B 提交（它的账本停在 rev1，与库中 rev3 冲突）⇒ 暂停、不覆盖、不派发。
const raceScope = `idb-race-${Date.now()}`;
const raceKey = v2Key(raceScope);
const pageB = await context.newPage();
const pageA = await context.newPage();
const raceErrors = [];
async function openRacePage(target) {
  target.on("pageerror", (e) => raceErrors.push(String(e).slice(0, 200)));
  await target.goto(`${server.url}?editor=taino&scope=${raceScope}`);
  await target.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
  await target.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
}
const waitRevision = (target, min) => target.waitForFunction(async ({ key, min }) => {
  const db = await new Promise((resolve) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!db) return false;
  const rev = await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(key);
    req.onsuccess = () => {
      const rec = req.result;
      resolve(typeof rec === "object" && rec ? (rec.revision ?? 0) : 0);
    };
    req.onerror = () => resolve(0);
  });
  return rev >= min;
}, { key: raceKey, min }, { timeout: 15000, polling: 100 });
await openRacePage(pageB);
await waitRevision(pageB, 1);
await openRacePage(pageA);
await waitRevision(pageA, 2);
// A 提交（它的账本 = rev2，与库一致）。
await pageA.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await pageA.keyboard.type("标签A的提交");
await pageA.keyboard.press("Enter");
await pageA.waitForFunction(
  () => window.__composerView()?.state?.submissions?.[0]?.status === "accepted",
  undefined,
  { timeout: 15000 },
);
// B 提交（账本停在 rev1，库已 rev3 → 冲突）。
await pageB.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await pageB.keyboard.type("标签B的提交");
await pageB.keyboard.press("Enter");
await pageB.waitForFunction(
  () => window.__composerView()?.runtime?.paused === true,
  undefined,
  { timeout: 10000 },
).catch(() => {});
const viewB = await pageB.evaluate(() => window.__composerView());
const viewA = await pageA.evaluate(() => window.__composerView());
check("7a 后写标签页 CAS 冲突 → 暂停（FM14）", viewB?.runtime?.paused === true, JSON.stringify(viewB?.runtime));
check("7b 冲突方未被派发（无 accepted）",
  !(viewB?.state?.submissions ?? []).some((x) => x.status === "accepted"),
  JSON.stringify((viewB?.state?.submissions ?? []).map((x) => x.status)));
check("7c 先行标签页不受影响（仍 accepted）",
  viewA?.state?.submissions?.[0]?.status === "accepted",
  JSON.stringify(viewA?.state?.submissions?.[0]?.status));
const raceRecord = await readRecord(pageA, raceKey);
const raceState = readState(raceRecord);
check("7d 库中仍为先写者内容（未覆盖）",
  typeof raceState === "string" && raceState.includes("标签A的提交") && !raceState.includes("标签B的提交"),
  JSON.stringify((raceState ?? "").slice(0, 160)));
check("7e 并发页零未捕获错误", raceErrors.length === 0, JSON.stringify(raceErrors));
await pageA.close();
await pageB.close();

// ═══ 10. 旧保存确认不清除新草稿（?persist=slow：回执延迟 1200ms）═══
// 提交后 admitting 窗口内继续输入（编辑器本地接受；Edit 按 FM07 被运行时拒绝），
// 迟到的 Persisted 确认不得清掉这段新输入——清空必须做"编辑器当前文本 == 提交文本"比对。
const slowScope = `idb-slow-${Date.now()}`;
const slowPage = await context.newPage();
const slowErrors = [];
slowPage.on("pageerror", (e) => slowErrors.push(String(e).slice(0, 200)));
await slowPage.goto(`${server.url}?editor=taino&scope=${slowScope}&persist=slow`);
await slowPage.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await slowPage.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await slowPage.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await slowPage.keyboard.type("旧确认A");
await slowPage.keyboard.press("Enter");
// 回执未到 → admitting 窗口；此时继续输入新草稿。
await slowPage.waitForFunction(
  () => window.__composerView()?.runtime?.admitting === true,
  undefined,
  { timeout: 5000 },
).catch(() => {});
await slowPage.keyboard.type("新草稿B");
await slowPage.waitForFunction(
  () => window.__composerView()?.state?.submissions?.[0]?.status === "accepted",
  undefined,
  { timeout: 15000 },
);
const slowEditorText = await slowPage.evaluate(() => document.querySelector('[contenteditable="true"]')?.textContent ?? "");
const slowView = await slowPage.evaluate(() => window.__composerView());
check("10a 旧确认不清除新草稿", slowEditorText.includes("新草稿B"), JSON.stringify(slowEditorText.slice(0, 80)));
check("10b 提交文本仍是按键当刻内容", slowView?.state?.submissions?.[0]?.snapshot?.text === "旧确认A",
  JSON.stringify(slowView?.state?.submissions?.[0]?.snapshot?.text));
check("10c 慢回执页零未捕获错误", slowErrors.length === 0, JSON.stringify(slowErrors));
await slowPage.close();

check("5a 零未捕获页面错误", errors.length === 0, JSON.stringify(errors));

const failed = results.filter((item) => !item.pass);
console.log(`\n${results.length - failed.length}/${results.length} passed`);
await browser.close();
server.close();
process.exit(failed.length ? 1 : 0);