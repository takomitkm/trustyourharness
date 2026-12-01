// 旧版本快照取件（任务 06 fixture 溯源）。
// 用途：在**旧 build**（pre-Task-02 的 app-web，IDB 记录 = 裸 ScopeState JSON 字符串）上
// 真实走一遍「提交 → 排队 → 未提交草稿」，把库里的记录原样落盘为 legacy-record.json。
// 这不是回归测试：composer.yml 不跑它；由 .github/workflows/legacy-fixture-dump.yml 手动触发。
import { writeFile, mkdir, cp, rm } from "node:fs/promises";
import { chromium } from "playwright-core";
import { startStaticServer, INDEX_HTML } from "./static-server.mjs";

const distRoot = new URL("./dist/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
await rm(distRoot, { recursive: true, force: true }); // 每轮清旧 dist：防遗留产物冒充绿灯（任务 04 钻取抓回）
await mkdir(distRoot, { recursive: true });
await cp(new URL("../vendor/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), distRoot, { recursive: true });
await writeFile(distRoot + "index.html", INDEX_HTML);

const scope = `legacy-fixture-${Date.now()}`;
const channel = process.env.CE_BROWSER_CHANNEL;
const server = await startStaticServer(distRoot);
const browser = await chromium.launch({ channel: channel && channel !== "chromium" ? channel : undefined, headless: true });
const page = await (await browser.newContext()).newPage();
page.on("pageerror", (e) => console.log("[pageerror]", String(e).slice(0, 200)));

await page.goto(`${server.url}?editor=taino&scope=${scope}`);
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForSelector('[contenteditable="true"]', { timeout: 15000 });

// 提交 1：accepted（开轮次）。
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("旧版本消息一 legacy one");
await page.keyboard.press("Enter");
await page.waitForFunction(
  () => window.__composerView()?.state?.submissions?.[0]?.status === "accepted",
  undefined,
  { timeout: 15000 },
);

// 提交 2：turn 活跃 → queued（保存“排队中”状态，迁移要保留 status 身份）。
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("旧版本消息二 legacy two");
await page.keyboard.press("Enter");
await page.waitForFunction(
  () => window.__composerView()?.state?.submissions?.length === 2
    && window.__composerView()?.state?.submissions?.[1]?.status === "queued",
  undefined,
  { timeout: 15000 },
);

// 未提交草稿：等防抖写落地。
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("旧版本草稿 legacy draft");
await page.waitForTimeout(1200);

const record = await page.evaluate(async (scope) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 1);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  const tx = db.transaction("scope", "readonly");
  const req = tx.objectStore("scope").get(scope);
  return await new Promise((resolve) => {
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
}, scope);
const view = await page.evaluate(() => window.__composerView());
if (typeof record !== "string") {
  console.error("unexpected record shape (old app must store a bare JSON string):", JSON.stringify(record));
  process.exit(2);
}
const dump = {
  provenance: {
    commit: process.env.LEGACY_COMMIT ?? "(unknown)",
    captured_at_utc: new Date().toISOString(),
    app: "composer app-web pre-Task-02 (IndexedDB record = bare ScopeState JSON string)",
    scope,
  },
  record,
  view,
};
await writeFile(new URL("./legacy-record.json", import.meta.url), JSON.stringify(dump, null, 2) + "\n");
const state = JSON.parse(record);
console.log("captured:", JSON.stringify({
  scope: state.scope,
  submissions: state.submissions.map((item) => item.status),
  draft: state.draft.snapshot.text,
  active_turn: state.active_turn,
}));
console.log("dumped legacy-record.json (record bytes:", record.length, ")");
await browser.close();
server.close();