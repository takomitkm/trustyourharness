/**
 * AssetStore：附件**元数据 ↔ Blob 字节**分离（四层规格 §6，Phase C4）。
 *
 * 纪律（任务 C4 / 规格 §6）：
 * - AssetId（会话级逻辑身份）与 BlobHash（内容寻址）**分离**；
 * - Blob 永不进 Scope JSON / Bridge DTO / 编辑器文档（§3.4/§12.6）；
 * - object URL 不是持久化引用（§12.7）——只在渲染面即时生成；
 * - 相同 Blob 可由不同 AssetId 引用（各 AssetId 独立登记）；
 * - 删除资产前检查 Submission 是否仍引用；底层 Blob 只在确认无引用后回收；
 * - 存储失败如实抛错——**不伪装成附件添加成功**（§12：不许假绿）。
 */

/** 附件元数据（进四层数据面；Blob 字节不在此）。 */
export interface AssetMetadata {
  id: string;
  name: string;
  media_type: string;
  size_bytes: number;
  alt?: string;
  send_as_file: boolean;
  /** 内容寻址引用（BlobStore 层）；登记时由宿主计算，缺省 None=未登记。 */
  blob_hash?: string;
  availability: "available" | "missing";
}

/** put 的完整输入（元数据 + 字节）。 */
export interface AssetPutInput {
  metadata: AssetMetadata;
  bytes: Blob;
}

/** 删除结果（引用检查语义）。 */
export type AssetRemoveResult =
  | { outcome: "removed" }
  | { outcome: "in-use"; referencingSubmissions: string[] };

export interface AssetStore {
  /** 登记附件（元数据 + 字节）。失败抛错——调用方不得吞掉（不伪装成功）。 */
  put(id: string, metadata: AssetMetadata, bytes: Blob): Promise<void>;
  /** 取字节（渲染/发送用；object URL 由调用方即时生成，不持久化）。 */
  get(id: string): Promise<Blob | undefined>;
  /** 只取元数据（四层数据面）。 */
  getMetadata(id: string): Promise<AssetMetadata | undefined>;
  /**
   * 删除。`referencingSubmissions` 非空 = 仍有 Submission 引用 → 不删（in-use）。
   * 实现方保证：确认无引用才回收底层字节。
   */
  remove(id: string, referencingSubmissions: readonly string[]): Promise<AssetRemoveResult>;
  /** BlobHash → 登记的 AssetId 清单（同 Blob 多 AssetId 引用的对照面）。 */
  idsByBlobHash?(blobHash: string): Promise<string[]>;
}

// ————— 内存实现（测试 + 同会话演示）—————

interface MemoryEntry {
  metadata: AssetMetadata;
  bytes: Blob;
}

export class MemoryAssetStore implements AssetStore {
  private readonly entries = new Map<string, MemoryEntry>();

  async put(id: string, metadata: AssetMetadata, bytes: Blob): Promise<void> {
    if (id.trim().length === 0) {
      throw new TypeError("AssetStore.put: AssetId 为空");
    }
    if (metadata.id !== id) {
      throw new TypeError(`AssetStore.put: metadata.id(${metadata.id}) ≠ id(${id})`);
    }
    this.entries.set(id, { metadata: { ...metadata }, bytes });
  }

  async get(id: string): Promise<Blob | undefined> {
    return this.entries.get(id)?.bytes;
  }

  async getMetadata(id: string): Promise<AssetMetadata | undefined> {
    const entry = this.entries.get(id);
    return entry ? { ...entry.metadata } : undefined;
  }

  async remove(id: string, referencingSubmissions: readonly string[]): Promise<AssetRemoveResult> {
    if (referencingSubmissions.length > 0) {
      return { outcome: "in-use", referencingSubmissions: [...referencingSubmissions] };
    }
    return this.entries.delete(id) ? { outcome: "removed" } : { outcome: "removed" };
  }

  async idsByBlobHash(blobHash: string): Promise<string[]> {
    const out: string[] = [];
    for (const [id, entry] of this.entries) {
      if (entry.metadata.blob_hash === blobHash) out.push(id);
    }
    return out;
  }

  /** 测试面：登记数。 */
  size(): number {
    return this.entries.size;
  }
}

// ————— IndexedDB 实现（浏览器薄壳；接口语义与内存实现一致）—————

const DB_NAME = "composer-assets";
const DB_VERSION = 1;
const META_STORE = "asset-metadata";
const BLOB_STORE = "asset-blobs";

/** 打开（每次操作独立打开——简单且够用；批量场景可缓存连接）。 */
async function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      const db = request.result;
      if (!db.objectStoreNames.contains(META_STORE)) {
        db.createObjectStore(META_STORE, { keyPath: "id" });
      }
      if (!db.objectStoreNames.contains(BLOB_STORE)) {
        db.createObjectStore(BLOB_STORE);
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("indexedDB open failed"));
  });
}

function promisify<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("indexedDB request failed"));
  });
}

export class IndexedDbAssetStore implements AssetStore {
  async put(id: string, metadata: AssetMetadata, bytes: Blob): Promise<void> {
    const db = await openDb();
    try {
      const metaTx = db.transaction(META_STORE, "readwrite");
      const metaStore = metaTx.objectStore(META_STORE);
      await promisify(metaStore.put({ ...metadata, id } as AssetMetadata & { id: string }));
      const blobTx = db.transaction(BLOB_STORE, "readwrite");
      await promisify(blobTx.objectStore(BLOB_STORE).put(bytes, id));
    } finally {
      db.close();
    }
  }

  async get(id: string): Promise<Blob | undefined> {
    const db = await openDb();
    try {
      const tx = db.transaction(BLOB_STORE, "readonly");
      const value = await promisify(tx.objectStore(BLOB_STORE).get(id) as IDBRequest<Blob | undefined>);
      return value;
    } finally {
      db.close();
    }
  }

  async getMetadata(id: string): Promise<AssetMetadata | undefined> {
    const db = await openDb();
    try {
      const tx = db.transaction(META_STORE, "readonly");
      const value = await promisify(
        tx.objectStore(META_STORE).get(id) as IDBRequest<AssetMetadata | undefined>,
      );
      return value;
    } finally {
      db.close();
    }
  }

  async remove(id: string, referencingSubmissions: readonly string[]): Promise<AssetRemoveResult> {
    if (referencingSubmissions.length > 0) {
      return { outcome: "in-use", referencingSubmissions: [...referencingSubmissions] };
    }
    const db = await openDb();
    try {
      const metaTx = db.transaction(META_STORE, "readwrite");
      await promisify(metaTx.objectStore(META_STORE).delete(id));
      const blobTx = db.transaction(BLOB_STORE, "readwrite");
      await promisify(blobTx.objectStore(BLOB_STORE).delete(id));
      return { outcome: "removed" };
    } finally {
      db.close();
    }
  }

  async idsByBlobHash(blobHash: string): Promise<string[]> {
    const db = await openDb();
    try {
      const tx = db.transaction(META_STORE, "readonly");
      const all = await promisify(
        tx.objectStore(META_STORE).getAll() as IDBRequest<(AssetMetadata & { id: string })[]>,
      );
      return all.filter((entry) => entry.blob_hash === blobHash).map((entry) => entry.id);
    } finally {
      db.close();
    }
  }
}
