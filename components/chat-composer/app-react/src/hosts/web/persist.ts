// Web Host 持久化适配（PRODUCT-LINE-PLAN Phase 3）：Persist Effect → IndexedDB CAS。
// 存的是 Rust ScopeState 的 JSON（composer-bridge-wasm 构造恢复的同形状）——
// Blob 字节仍留 JS 侧（asset-inventory §4.1），这里只负责状态事实（Session Events 载体）。

export interface StatePersist {
  /** 恢复：返回持久化的 ScopeState JSON；无记录返回 null。 */
  load(scope: string): Promise<string | null>;
  /** 恢复（带存储 revision）：任务 03——CAS 依据必须与 state 一起恢复。 */
  loadRecord?(scope: string): Promise<{ state: string; revision: number } | null>;
  /** 原子 CAS：expectedRevision 相符才写入（revision = expected + 1）。 */
  cas(scope: string, expectedRevision: number, stateJson: string): Promise<boolean>;
}

export async function openIdbStateStore(database: string): Promise<StatePersist> {
  const request = indexedDB.open(database, 1);
  request.onupgradeneeded = () => {
    request.result.createObjectStore('scopes', { keyPath: 'scope' });
  };
  const database_handle = await new Promise<IDBDatabase>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

  const get = (scope: string): Promise<{ scope: string; revision: number; state: string } | undefined> =>
    new Promise((resolve, reject) => {
      const transaction = database_handle.transaction('scopes', 'readonly');
      const found = transaction.objectStore('scopes').get(scope);
      found.onsuccess = () => resolve(found.result);
      found.onerror = () => reject(found.error);
    });

  return {
    async load(scope) {
      const record = await get(scope);
      return record?.state ?? null;
    },
    async loadRecord(scope) {
      // 任务 03：恢复必须同时带回**存储 revision**——否则重载后 CAS 从 0 起步，
      // 与库中真值不符（要么必冲突，要么覆盖别的主机写的内容）。
      const record = await get(scope);
      if (!record) return null;
      return { state: record.state, revision: record.revision ?? 0 };
    },
    async cas(scope, expectedRevision, stateJson) {
      return new Promise((resolve, reject) => {
        const transaction = database_handle.transaction('scopes', 'readwrite');
        const store = transaction.objectStore('scopes');
        const found = store.get(scope);
        let settled = false;
        const finish = (value: boolean) => {
          if (settled) return;
          settled = true;
          resolve(value);
        };
        found.onsuccess = () => {
          const current = found.result;
          const currentRevision = current?.revision ?? 0;
          // abort 可能对已结束的事务抛 InvalidStateError（请求错误回调里尤其常见）——
          // 结果已由 onabort/onerror 结算，这里吞掉即可，不能让它冒成未捕获错误。
          const abortSafely = () => {
            try {
              transaction.abort();
            } catch {
              /* 事务已结束 */
            }
          };
          if (currentRevision !== expectedRevision) {
            // CAS 不匹配：对方赢了——中止本事务，不覆盖（任务 03 完成标准 3）。
            abortSafely();
            finish(false);
            return;
          }
          const put = store.put({ scope, revision: expectedRevision + 1, state: stateJson });
          put.onerror = () => abortSafely();
        };
        found.onerror = () => reject(found.error);
        // 任务 03：成功只认**事务 complete**——put 请求成功不代表事务提交。
        transaction.oncomplete = () => finish(true);
        transaction.onabort = () => finish(false);
        transaction.onerror = () => finish(false);
      });
    },
  };
}
