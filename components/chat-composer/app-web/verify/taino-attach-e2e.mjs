// E3b 端到端：附件/图文调位（composer-intake + composer-reorder + taino 线）。
// 判据（D019）：
//   intake 接受 → rail 卡片（名称/大小）+ attachment_ids 进草稿快照；
//   intake 拒绝（超限）→ 拒绝提示、rail 不变；移除 → 卡片消失 + ids 更新；
//   前移/后移 → 顺序重排（纯数学面）；附件+文本提交 → outbox 快照带 attachment_ids；
//   附件-only（无文本）→ 可提交（has_content 的附件面）。
import { writeFile, mkdir, cp, rm } from "node:fs/promises";
import { chromium } from "playwright-core";
import { startStaticServer, INDEX_HTML } from "./static-server.mjs";

// CI（ubuntu runner）无 msedge：CE_BROWSER_CHANNEL=chromium → bundled chromium。
const launchChannel = () => {
  const channel = process.env.CE_BROWSER_CHANNEL;
  return channel && channel !== "chromium" ? channel : undefined;
};

const distRoot = new URL("./dist/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
await rm(distRoot, { recursive: true, force: true }); // 每轮清旧 dist：防遗留产物冒充绿灯（任务 04 钻取抓回）
await mkdir(distRoot, { recursive: true });
await cp(new URL("../vendor/", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), distRoot, { recursive: true });
await writeFile(distRoot + "index.html", INDEX_HTML);

const server = await startStaticServer(distRoot);
const browser = await chromium.launch({ channel: launchChannel(), headless: true });
const page = await (await browser.newContext()).newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(String(e).slice(0, 200)));

const results = [];
const check = (name, cond, detail) => { results.push({ name, pass: Boolean(cond), detail }); console.log(`${cond ? "✔" : "✖"} ${name}${cond ? "" : ` — ${detail}`}`); };
const composerView = () => page.evaluate(() => window.__composerView());
const cardIds = () => page.evaluate(() =>
  Array.from(document.querySelectorAll('[data-testid="attachment-card"]')).map((el) => el.getAttribute("data-asset-id")));
const freshPage = async () => {
  // 唯一 scope（E3c IDB 持久化后跨段隔离）+ rail 渲染等待。
  const scope = `attach-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  await page.goto(`${server.url}?editor=taino&scope=${scope}`);
  await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
  await page.waitForSelector('[data-testid="attachment-input"]', { timeout: 15000 });
};
const upload = async (files) => {
  await page.setInputFiles('[data-testid="attachment-input"]', files);
  await page.waitForTimeout(500);
};

// 1. intake 接受：卡片 + ids 进草稿快照
await freshPage();
await upload([{ name: "report.txt", mimeType: "text/plain", buffer: Buffer.from("hello attachment") }]);
let cards = await cardIds();
check("1a 卡片出现（名称+大小）", await page.evaluate(() => document.querySelector(".attachment-name")?.textContent) === "report.txt"
  && await page.evaluate(() => document.querySelector(".attachment-meta")?.textContent) === "16 B", JSON.stringify(cards));
let view = await composerView();
check("1b attachment_ids 进草稿快照", JSON.stringify(view.state.draft.snapshot.attachment_ids) === JSON.stringify(cards), JSON.stringify(view.state.draft.snapshot.attachment_ids));

// 2. 追加第二个附件 + 前移/后移重排
await upload([{ name: "shot.png", mimeType: "image/png", buffer: Buffer.from([0x89, 0x50, 0x4e, 0x47, 1, 2, 3]) }]);
cards = await cardIds();
check("2a 两张卡片（追加在尾）", cards?.length === 2, JSON.stringify(cards));
await page.evaluate(() => {
  const cards2 = Array.from(document.querySelectorAll('[data-testid="attachment-card"]'));
  cards2[1].querySelector('[data-testid="attachment-move-back"]').click();
});
await page.waitForTimeout(400);
const reordered = await cardIds();
check("2b 前移重排（第二张到首位）", reordered?.length === 2 && reordered[0] === cards[1] && reordered[1] === cards[0], JSON.stringify(reordered));
view = await composerView();
check("2c 快照 ids 同步重排", JSON.stringify(view.state.draft.snapshot.attachment_ids) === JSON.stringify(reordered), JSON.stringify(view.state.draft.snapshot.attachment_ids));

// 3. 移除
await page.evaluate(() => {
  const cards3 = Array.from(document.querySelectorAll('[data-testid="attachment-card"]'));
  cards3[0].querySelector('[data-testid="attachment-remove"]').click();
});
await page.waitForTimeout(400);
cards = await cardIds();
view = await composerView();
check("3 移除（卡片+ids 同步）", cards?.length === 1 && view.state.draft.snapshot.attachment_ids.length === 1
  && view.state.draft.snapshot.attachment_ids[0] === cards[0], JSON.stringify({ cards, ids: view.state.draft.snapshot.attachment_ids }));

// 4. 附件 + 文本提交 → outbox 快照带 attachment_ids
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.type("with file");
await page.keyboard.press("Enter");
// 任务 02：落盘异步 → 等 accepted（不能等数量，数量在交接时就到了）。
await page.waitForFunction(
  () => window.__composerView()?.state?.submissions?.[0]?.status === "accepted",
  undefined,
  { timeout: 15000 },
);
view = await composerView();
check("4a 提交 Accepted", view.state.submissions[0]?.status === "accepted");
check("4b outbox 快照带 attachment_ids", view.state.submissions[0]?.snapshot?.attachment_ids?.length === 1, JSON.stringify(view.state.submissions[0]?.snapshot));

// 5. 附件-only（无文本）可提交（has_content 附件面）
await freshPage();
await upload([{ name: "only.bin", mimeType: "application/octet-stream", buffer: Buffer.from([1, 2, 3, 4]) }]);
await page.waitForSelector('[data-testid="attachment-card"]', { timeout: 10000 });
await page.evaluate(() => document.querySelector('[contenteditable="true"]').focus());
await page.keyboard.press("Enter");
let diag5 = null;
try {
  // 任务 02 起落盘是异步的：submissions.length===1 只代表交接已完成（Queued），
  // 还要等落盘确认 → 派发 → accepted。就绪条件必须盯状态，不能盯数量。
  await page.waitForFunction(
    () => window.__composerView()?.state?.submissions?.[0]?.status === "accepted",
    undefined,
    { timeout: 15000 },
  );
} catch {
  diag5 = await page.evaluate(() => ({
    subs: window.__composerView()?.state?.submissions?.length,
    draft: window.__composerView()?.state?.draft?.snapshot?.text,
    ids: window.__composerView()?.state?.draft?.snapshot?.attachment_ids,
    railCards: document.querySelectorAll('[data-testid="attachment-card"]').length,
    focused: document.activeElement?.tagName,
  }));
}
view = await composerView();
if (diag5) console.log("5 diag:", JSON.stringify(diag5));
check("5 附件-only 可提交", view.state.submissions[0]?.status === "accepted"
  && view.state.submissions[0]?.snapshot?.attachment_ids?.length === 1, JSON.stringify(view.state.submissions[0]?.snapshot));

// 6. intake 拒绝：单文件超 5MB → 提示 + rail 不变
await freshPage();
await upload([{ name: "ok.txt", mimeType: "text/plain", buffer: Buffer.from("x") }]);
const before = await cardIds();
await upload([{ name: "huge.bin", mimeType: "application/octet-stream", buffer: Buffer.alloc(6 * 1024 * 1024) }]);
const rejection = await page.evaluate(() => document.querySelector('[data-testid="intake-rejection"]')?.textContent ?? null);
check("6a 超限拒绝提示", rejection?.includes("huge.bin") === true, rejection);
check("6b rail 不变", JSON.stringify(await cardIds()) === JSON.stringify(before), JSON.stringify(await cardIds()));

// 8. Phase C：附件字节在 AssetStore（不进状态 JSON）；恢复按 id 解析；缺 blob 显示缺失
await freshPage();
const marker = "BYTES-MARKER-1234567890";
await upload([{ name: "keep.txt", mimeType: "text/plain", buffer: Buffer.from(marker) }]);
cards = await cardIds();
const assetId8 = cards?.[0];
const storedAsset = await page.evaluate(async (id) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return await new Promise((resolve) => {
    const tx = db.transaction("assets", "readonly");
    const req = tx.objectStore("assets").get(id);
    req.onsuccess = () => resolve(req.result !== undefined);
    req.onerror = () => resolve(false);
  });
}, assetId8);
check("8a 字节入 AssetStore（按 asset id）", storedAsset === true, JSON.stringify({ assetId8 }));
await page.waitForTimeout(600);
const persistedState = await page.evaluate(async () => {
  const scope = new URL(location.href).searchParams.get("scope");
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return await new Promise((resolve) => {
    const tx = db.transaction("scope", "readonly");
    const req = tx.objectStore("scope").get(scope + ":v2");
    req.onsuccess = () => resolve(req.result?.state ?? null);
    req.onerror = () => resolve(null);
  });
});
check("8b 状态 JSON 不含附件字节", typeof persistedState === "string" && !persistedState.includes(marker), typeof persistedState === "string" ? `len=${persistedState.length}` : "null");
// 删除字节（模拟 blob 丢失）→ reload → 卡片仍在、显示缺失、身份保留。
await page.evaluate(async (id) => {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("composer-rust-state", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  await new Promise((resolve) => {
    const tx = db.transaction("assets", "readwrite");
    tx.objectStore("assets").delete(id);
    tx.oncomplete = () => resolve();
    tx.onerror = () => resolve();
  });
}, assetId8);
await page.reload();
await page.waitForFunction(() => window.__composerView !== undefined, { timeout: 30000 });
await page.waitForFunction(() => document.querySelector('[data-testid="attachment-card"]') !== null, undefined, { timeout: 15000 });
const restoredCards = await cardIds();
check("8c reload 后卡片按 asset id 恢复", restoredCards?.length === 1 && restoredCards[0] === assetId8, JSON.stringify(restoredCards));
check("8d 缺 blob 显示缺失（不伪造内容）", await page.evaluate(() => document.querySelector('[data-testid="attachment-missing"]') !== null));
view = await composerView();
check("8e 缺失附件的身份保留", (view.state.draft.snapshot.attachment_ids ?? []).includes(assetId8), JSON.stringify(view.state.draft.snapshot.attachment_ids));

// 7. 零未捕获错误
check("7a 零未捕获页面错误", errors.length === 0, JSON.stringify(errors));

const failed = results.filter((item) => !item.pass);
console.log(`\n${results.length - failed.length}/${results.length} passed`);
await browser.close();
server.close();
process.exit(failed.length ? 1 : 0);
