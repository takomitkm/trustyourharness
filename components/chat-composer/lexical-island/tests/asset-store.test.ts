/**
 * C4 AssetStore 语义测试（Memory 实现 headless 全覆盖；IndexedDB 实现为浏览器
 * 薄壳，由 island E2E 的持久化判据覆盖）。
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { MemoryAssetStore, type AssetMetadata } from "../src/adapter/asset-store.ts";

function meta(id: string, overrides: Partial<AssetMetadata> = {}): AssetMetadata {
  return {
    id,
    name: `${id}.png`,
    media_type: "image/png",
    size_bytes: 10,
    send_as_file: false,
    availability: "available",
    ...overrides,
  };
}

function bytes(content: string): Blob {
  return new Blob([content], { type: "image/png" });
}

test("put/get/getMetadata：字节与元数据分离存取", async () => {
  const store = new MemoryAssetStore();
  await store.put("asset-001", meta("asset-001"), bytes("A"));
  const blob = await store.get("asset-001");
  assert.ok(blob instanceof Blob);
  assert.equal(await blob.text(), "A");
  const metadata = await store.getMetadata("asset-001");
  assert.equal(metadata?.name, "asset-001.png");
  assert.equal(metadata?.size_bytes, 10);
  assert.equal(metadata?.availability, "available");
});

test("put 失败如实抛错（空 id / 元数据身份不一致）——不伪装成功", async () => {
  const store = new MemoryAssetStore();
  await assert.rejects(() => store.put("  ", meta("x"), bytes("A")), TypeError);
  await assert.rejects(() => store.put("a1", meta("other"), bytes("A")), TypeError);
  assert.equal(await store.getMetadata("a1"), undefined, "失败的 put 不落任何数据");
});

test("相同 Blob 可由不同 AssetId 引用（身份独立登记）", async () => {
  const store = new MemoryAssetStore();
  const shared = bytes("shared");
  await store.put("asset-001", meta("asset-001", { blob_hash: "sha256:x" }), shared);
  await store.put("asset-002", meta("asset-002", { blob_hash: "sha256:x" }), shared);
  const ids = await store.idsByBlobHash?.("sha256:x");
  assert.deepEqual(ids?.sort(), ["asset-001", "asset-002"]);
  assert.equal(store.size(), 2, "两份登记独立");
});

test("remove：有 Submission 引用 → in-use 不删；无引用 → removed", async () => {
  const store = new MemoryAssetStore();
  await store.put("asset-001", meta("asset-001"), bytes("A"));
  const inUse = await store.remove("asset-001", ["m1"]);
  assert.equal(inUse.outcome, "in-use");
  assert.deepEqual((inUse as { referencingSubmissions: string[] }).referencingSubmissions, ["m1"]);
  assert.ok(await store.get("asset-001"), "in-use 不得回收字节");
  const removed = await store.remove("asset-001", []);
  assert.equal(removed.outcome, "removed");
  assert.equal(await store.get("asset-001"), undefined);
});

test("底层 Blob 只在确认无引用后回收（in-use 判定先于删除）", async () => {
  const store = new MemoryAssetStore();
  await store.put("asset-001", meta("asset-001", { blob_hash: "sha256:same" }), bytes("S"));
  await store.put("asset-002", meta("asset-002", { blob_hash: "sha256:same" }), bytes("S"));
  // asset-001 仍被引用：不删；asset-002 无引用：删。同 hash 的 asset-001 不受影响。
  await store.remove("asset-001", ["m1"]);
  await store.remove("asset-002", []);
  assert.ok(await store.get("asset-001"));
  assert.equal(await store.get("asset-002"), undefined);
  const ids = await store.idsByBlobHash?.("sha256:same");
  assert.deepEqual(ids, ["asset-001"]);
});
