// E3c 端到端：IDB 持久化（FM09）+ 菜单悬停高亮。
// 判据（D020）：
//   IDB：提交 → IDB 有记录（scope JSON）；reload → outbox 恢复 + 草稿恢复；
//        未提交草稿 reload 后保留（FM09「更新的草稿原样保留」）。
//   悬停：hover 第 N 项 → aria-selected 到位（TS onHighlight 契约）。
import { writeFile, mkdir, cp } from "node:fs/promises";
import { chromium } from "playwright-core";
import { startStaticServer, INDEX_HTML } from "./static-server.mjs";

const distRoot = new URL("./dist/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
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
const readIdb = (scope) => page.evaluate(async (scope) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 1);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(scope);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
}, scope);

await page.goto(`${server.url}?editor=taino&scope=${scope}`);
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });

// 1. IDB 持久化：提交 → IDB 有记录
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("persisted hello");
await page.keyboard.press("Enter");
await page.waitForFunction(() => window.__composerView()?.state?.submissions?.[0]?.status === "accepted", undefined, { timeout: 15000 });
// 防抖写循环落地：轮询 IDB 直到 accepted 提交进记录（最终态=最新快照）。
await page.waitForFunction(async (scope) => {
  const db = await new Promise((resolve) => {
    const req = indexedDB.open("composer-rust-state", 1);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!db) return false;
  const rec = await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(scope);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
  const st = (() => {
    try {
      const pp = JSON.parse(rec ?? "null");
      if (!pp) return "null";
      // Phase C6：payload = 信封（composer-scope v1），数据在 pp.payload 下。
      if (pp.format !== "composer-scope") return "wrong-format:" + pp.format;
      return pp.payload.submissions.length + ":" + (pp.payload.submissions[0]?.status ?? "-") + ":" + pp.payload.draft.content.document.blocks.length;
    } catch { return "unparsed"; }
  })();
  if (!window.__pollLog) window.__pollLog = [];
  window.__pollLog.push(st);
  return st.startsWith("1:accepted");
}, scope, { timeout: 15000, polling: 100 }).catch((e) => console.log("IDB poll timeout:", String(e).slice(0, 80)));
const record = await readIdb(scope);
const pollLog = await page.evaluate(() => window.__pollLog ?? []);
console.log("poll sequence:", JSON.stringify(pollLog.slice(0, 10)));
const parsed = (() => { try { return JSON.parse(record); } catch { return null; } })();
const payload = parsed?.payload;
const draftBlocks = payload?.draft?.content?.document?.blocks ?? [];
const draftText = draftBlocks
  .map((b) => (b.children ?? []).map((c) => c.text ?? "").join(""))
  .join("
");
console.log("1 parsed:", JSON.stringify({
  keys: parsed ? Object.keys(parsed) : null,
  format: parsed?.format,
  formatVersion: parsed?.format_version,
  draftText,
  subs: payload?.submissions?.length,
  sub0: payload?.submissions?.[0]?.status,
}));
check("1a IDB 有记录", typeof record === "string" && record.includes("persisted hello"), typeof record === "string" ? record.slice(0, 120) : JSON.stringify(record));
check("1b 记录含 accepted 提交", payload?.submissions?.[0]?.status === "accepted", JSON.stringify(payload?.submissions?.[0]?.status ?? "unparsed"));
check("1c payload 是 composer-scope v1 信封", parsed?.format === "composer-scope" && parsed?.format_version === 1, JSON.stringify({ format: parsed?.format, format_version: parsed?.format_version }));
check("1d 草稿内容投影含提交文本", typeof draftText === "string" && draftText.includes("persisted hello"), JSON.stringify(draftText));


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

check("5a 零未捕获页面错误", errors.length === 0, JSON.stringify(errors));

// 6. 旧格式迁移（C6）：先种 legacy ScopeState JSON（scope serde 直存形状），
// 重载 → decode_scope_auto 走迁移路径 → 业务状态恢复 + 身份保持。
const legacyScope = `idb-legacy-${Date.now()}`;
const legacyJson = JSON.stringify({
  schema: 1,
  scope: legacyScope,
  revision: 5,
  draft: {
    generation: "gen-1",
    revision: 2,
    snapshot: { text: "旧格式草稿", attachment_ids: [], reference_ids: [] },
  },
  submissions: [
    {
      id: "legacy-m1", scope: legacyScope, source_generation: "gen-0",
      snapshot: { text: "旧格式消息", attachment_ids: [], reference_ids: [] },
      status: "queued", delivery: "start", queued_for_turn: null,
      attempt: null, attempts: 0, created_at_ms: 42, reason: null,
    },
  ],
  active_turn: null,
  finished_turns: [],
  pending_receipts: [],
});
await page.goto(`${server.url}?editor=taino&scope=${legacyScope}`);
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForTimeout(400);
await page.evaluate(([key, json]) => {
  const req = indexedDB.open("composer-rust-state", 1);
  req.onsuccess = () => {
    const db = req.result;
    const tx = db.transaction("scope", "readwrite");
    tx.objectStore("scope").put(json, key);
    tx.oncomplete = () => { window.__legacySeed = "done"; };
  };
}, [legacyScope, legacyJson]);
await page.waitForFunction(() => window.__legacySeed === "done", undefined, { timeout: 10000 });
// 同一 scope 重载：读取走迁移路径。
await page.reload();
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });
await page.waitForTimeout(600);
view = await composerView();
check("6a legacy 迁移：消息身份保持", view.state.submissions[0]?.id === "legacy-m1"
  && view.state.submissions[0]?.snapshot?.text === "旧格式消息", JSON.stringify(view.state.submissions));
check("6b legacy 迁移：草稿恢复", view.state.draft.snapshot.text === "旧格式草稿", JSON.stringify(view.state.draft.snapshot.text));
check("6c legacy 迁移：revision/代次保持", view.state.revision === 5 && view.state.draft.generation === "gen-1", JSON.stringify({ revision: view.state.revision, generation: view.state.draft.generation }));
// 迁移后再提交：新格式写入（下一轮读取走直读路径）。
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("迁移后提交");
await page.keyboard.press("Enter");
await page.waitForFunction(() => window.__composerView()?.state?.submissions?.[0]?.status === "accepted", undefined, { timeout: 15000 });
const postMigration = await readIdb(legacyScope);
const postParsed = (() => { try { return JSON.parse(postMigration ?? "null"); } catch { return null; } })();
check("6d 迁移后写回为新格式信封", postParsed?.format === "composer-scope" && postParsed?.payload?.submissions?.length === 2, JSON.stringify({ format: postParsed?.format, subs: postParsed?.payload?.submissions?.length }));

const failed = results.filter((item) => !item.pass);
console.log(`\n${results.length - failed.length}/${results.length} passed`);
await browser.close();
server.close();
process.exit(failed.length ? 1 : 0);
