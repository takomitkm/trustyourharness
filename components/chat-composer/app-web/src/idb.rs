//! E3c→任务02：Rust 主线的 IndexedDB 持久化（事务级 CAS）。
//!
//! 任务 02 升级：
//! - 存储记录从"裸 state JSON 字符串"改为 `{ revision, state }`；
//! - 写必须在一个 `readwrite` 事务内完成 compare + put，只在事务 `complete` 后
//!   回 `true`；abort / 请求错误 / CAS 不匹配回 `false`（调用方据此回灌
//!   `Persisted { ok: false }`）。
//! - 防抖串行写循环保留（E3c 实录：并发 put 会停在按键中间态）；循环内把
//!   每个 job 的结果通过 oneshot 回传，调用方可以等待。
//!
//! 实现注记：IDB 回调用 `Closure::once` + oneshot（Closure<dyn FnMut> 下
//! `tx.send` 消耗 Sender 无法编译为 FnMut，E3c 实录）；`setTimeout` 轮询在
//! spawn_local 下卡死（同实录）。

use futures::channel::oneshot;
use wasm_bindgen::prelude::JsValue;
use wasm_bindgen::JsCast;

const DB_NAME: &str = "composer-rust-state";
const STORE: &str = "scope";
/// Phase C：附件字节仓库（asset id → Uint8Array；状态 JSON 里永远没有字节）。
const ASSET_STORE: &str = "assets";

/// 存储记录：`revision` 是存储 revision（与领域 revision 分开）；`state` 是 ScopeState JSON。
#[derive(Clone, Debug, PartialEq)]
pub struct StoredScope {
    pub revision: u64,
    pub state: String,
}

thread_local! {
    /// 待写快照（最新覆盖旧值）+ 等待者列表（被覆盖 job 的等待者并入新 job，
    /// **不**提前回成功——覆盖写自己也可能 CAS 失败，提前回 true 会让 Runtime 在
    /// 未落盘时派发；2026-12-01 CI 实录：两标签页冲突用例里冲突方出现 accepted）。
    static PENDING: std::cell::RefCell<Option<(String, String, Vec<oneshot::Sender<bool>>)>> =
        const { std::cell::RefCell::new(None) };
    static WRITER_RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// per-tab（per-page）的 revision 账本：**跨写循环重启保留**。
    /// 若把它放成写循环的局部变量，循环一退出（PENDING 空）再重启就回退到加载时的值，
    /// 后续每次写都 CAS 冲突（2026-12-01 CI 实录：taino-e2e 提交后永不 accepted）。
    static LOCAL_REVISION: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// 读记录（含 revision）。
pub async fn get_record(key: &str) -> Option<StoredScope> {
    let db = open_db().await?;
    let tx = db
        .transaction_with_str_and_mode(STORE, web_sys::IdbTransactionMode::Readonly)
        .ok()?;
    let store = tx.object_store(STORE).ok()?;
    let request = store.get(&JsValue::from_str(key)).ok()?;
    let (tx_res, rx) = oneshot::channel::<Option<JsValue>>();
    let onsuccess = wasm_bindgen::closure::Closure::once(move |ev: web_sys::Event| {
        let value = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbRequest>().ok())
            .and_then(|req| req.result().ok());
        let _ = tx_res.send(value);
    });
    request.set_onsuccess(Some(onsuccess.as_ref().unchecked_ref()));
    onsuccess.forget();
    let value = rx.await.ok().flatten()?;
    // 兼容旧格式：纯字符串 = revision 0。
    if let Some(state) = value.as_string() {
        return Some(StoredScope { revision: 0, state });
    }
    parse_record(&value)
}

fn parse_record(value: &JsValue) -> Option<StoredScope> {
    let obj = value.dyn_ref::<js_sys::Object>()?;
    let revision = js_sys::Reflect::get(obj, &JsValue::from_str("revision"))
        .ok()?
        .as_f64()? as u64;
    let state = js_sys::Reflect::get(obj, &JsValue::from_str("state"))
        .ok()?
        .as_string()?;
    Some(StoredScope { revision, state })
}

fn make_record(revision: u64, state: &str) -> JsValue {
    let obj = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("revision"), &JsValue::from_f64(revision as f64));
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("state"), &JsValue::from_str(state));
    obj.into()
}

/// 兼容旧调用方：只读 state 字符串。
pub async fn get(key: &str) -> Option<String> {
    get_record(key).await.map(|r| r.state)
}

/// 请求持久化：记下最新快照，常驻写循环串行 CAS 落库。
/// 返回 oneshot：写事务 complete → true；abort / 请求错误 / CAS 不匹配 → false。
///
/// expected revision：**起点来自本标签启动时读到的记录 revision**（initial_revision），
/// 之后由写循环自己串行递增。起点不能用"首次写时现读库中 revision"——那会把别的
/// 标签页已写的新 revision 当成自己的起点，**跨标签 CAS 永远不冲突**（静默覆盖对方）。
///
/// 防抖覆盖：被新快照覆盖的旧 job，其等待者**并入新 job**，随新 job 的真实 CAS
/// 结果一起回灌（最新快照覆盖旧值，E3c 语义）。**不提前回 `true`**——覆盖写自己
/// 也可能 CAS 冲突失败；提前回成功会让 Runtime 在未落盘时派发（2026-12-01 CI 实录：
/// 两标签页冲突用例里冲突方出现 accepted + paused 并存）。
pub fn request_cas(
    key: &str,
    json: &str,
    initial_revision: u64,
) -> oneshot::Receiver<bool> {
    let (done_tx, done_rx) = oneshot::channel::<bool>();
    let mut merged: Vec<oneshot::Sender<bool>> = Vec::new();
    PENDING.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some((_previous_key, _previous_json, previous_waiters)) = slot.take() {
            // 旧 job 的等待者并入新 job：谁都还没有拿到结果，一起等这次写。
            merged = previous_waiters;
        }
        merged.push(done_tx);
        *slot = Some((key.to_string(), json.to_string(), merged));
    });
    // 账本只在**首次**请求时用加载时读到的 revision 初始化；之后跨循环重启保留。
    LOCAL_REVISION.with(|cell| {
        if cell.get().is_none() {
            cell.set(Some(initial_revision));
        }
    });
    let already = WRITER_RUNNING.with(|cell| {
        if cell.get() {
            true
        } else {
            cell.set(true);
            false
        }
    });
    if !already {
        wasm_bindgen_futures::spawn_local(async move {
            loop {
                let job = PENDING.with(|cell| cell.borrow_mut().take());
                let Some((key, json, waiters)) = job else {
                    WRITER_RUNNING.with(|cell| cell.set(false));
                    return;
                };
                let expected = LOCAL_REVISION.with(|cell| cell.get().unwrap_or(initial_revision));
                let ok = cas(&key, &json, expected).await;
                if ok {
                    LOCAL_REVISION.with(|cell| cell.set(Some(expected + 1)));
                }
                for done in waiters {
                    let _ = done.send(ok);
                }
            }
        });
    }
    done_rx
}

/// 兼容旧调用方：fire-and-forget（起点 revision 0）。
pub fn request_put(key: &str, json: &str) {
    let _ = request_cas(key, json, 0);
}

/// 在一个 readwrite 事务内 compare + put；只在事务 complete 后返回 true。
async fn cas(key: &str, json: &str, expected_revision: u64) -> bool {
    let Some(db) = open_db().await else {
        return false;
    };
    let Ok(tx) = db.transaction_with_str_and_mode(STORE, web_sys::IdbTransactionMode::Readwrite) else {
        return false;
    };
    let Ok(store) = tx.object_store(STORE) else {
        return false;
    };
    let Ok(get_req) = store.get(&JsValue::from_str(key)) else {
        return false;
    };
    let (got_tx, got_rx) = oneshot::channel::<Option<JsValue>>();
    let on_get = wasm_bindgen::closure::Closure::once(move |ev: web_sys::Event| {
        let value = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbRequest>().ok())
            .and_then(|req| req.result().ok());
        let _ = got_tx.send(value);
    });
    get_req.set_onsuccess(Some(on_get.as_ref().unchecked_ref()));
    on_get.forget();
    let current = got_rx.await.ok().flatten();
    let current_revision = current
        .as_ref()
        .and_then(parse_record)
        .map(|r| r.revision)
        .unwrap_or(0);
    if current_revision != expected_revision {
        let _ = tx.abort();
        return false;
    }

    let value = make_record(expected_revision + 1, json);
    let Ok(put_req) = store.put_with_key(&value, &JsValue::from_str(key)) else {
        let _ = tx.abort();
        return false;
    };
    let (complete_tx, complete_rx) = oneshot::channel::<bool>();
    // complete/abort 是两个互斥回调，但 Sender 只能 move 一次——
    // 用 Rc<RefCell> 共享，先到者 send、后到者 no-op。
    let sender = std::rc::Rc::new(std::cell::RefCell::new(Some(complete_tx)));
    let sender_complete = sender.clone();
    let on_complete = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        if let Some(tx) = sender_complete.borrow_mut().take() {
            let _ = tx.send(true);
        }
    });
    let sender_abort = sender.clone();
    let on_abort = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        if let Some(tx) = sender_abort.borrow_mut().take() {
            let _ = tx.send(false);
        }
    });
    tx.set_oncomplete(Some(on_complete.as_ref().unchecked_ref()));
    tx.set_onabort(Some(on_abort.as_ref().unchecked_ref()));
    on_complete.forget();
    on_abort.forget();
    // put 级错误也要 abort（否则请求失败但事务仍 complete）。
    let put_abort = tx.clone();
    let on_put_error = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        let _ = put_abort.abort();
    });
    put_req.set_onerror(Some(on_put_error.as_ref().unchecked_ref()));
    on_put_error.forget();

    complete_rx.await.unwrap_or(false)
}

/// 打开（或创建）数据库与对象仓库。
///
/// v2（Phase C）：新增 `assets` 仓库——附件字节（ArrayBuffer）按 asset id 存放，
/// **不进状态 JSON**（规格 §2.4：状态里只有逻辑身份与元数据）。
async fn open_db() -> Option<web_sys::IdbDatabase> {
    let window = web_sys::window()?;
    let factory: web_sys::IdbFactory = window.indexed_db().ok()??;
    let request = factory.open_with_u32(DB_NAME, 2).ok()?;
    let (tx, rx) = oneshot::channel::<Option<web_sys::IdbDatabase>>();
    let onupgradeneeded = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |ev: web_sys::Event| {
            let db = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::IdbOpenDbRequest>().ok())
                .and_then(|req| req.result().ok())
                .and_then(|v| v.dyn_into::<web_sys::IdbDatabase>().ok());
            if let Some(db) = db {
                // 已存在时 create 会报错——忽略即可（升级路径 1→2 时 STORE 已在）。
                let _ = db.create_object_store(STORE);
                let _ = db.create_object_store(ASSET_STORE);
            }
        },
    );
    request.set_onupgradeneeded(Some(onupgradeneeded.as_ref().unchecked_ref()));
    std::mem::forget(onupgradeneeded);
    let onsuccess = wasm_bindgen::closure::Closure::once(move |ev: web_sys::Event| {
        let db = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbOpenDbRequest>().ok())
            .and_then(|req| req.result().ok())
            .and_then(|v| v.dyn_into::<web_sys::IdbDatabase>().ok());
        let _ = tx.send(db);
    });
    request.set_onsuccess(Some(onsuccess.as_ref().unchecked_ref()));
    onsuccess.forget();
    rx.await.ok().flatten()
}

/// 附件字节入库（AssetStore）：按 asset id 存 Uint8Array；事务 complete 才算成功。
pub async fn put_asset(id: &str, bytes: &[u8]) -> bool {
    let Some(db) = open_db().await else {
        return false;
    };
    let Ok(tx) = db.transaction_with_str_and_mode(ASSET_STORE, web_sys::IdbTransactionMode::Readwrite)
    else {
        return false;
    };
    let Ok(store) = tx.object_store(ASSET_STORE) else {
        return false;
    };
    let array = js_sys::Uint8Array::new_from_slice(bytes);
    let Ok(put_req) = store.put_with_key(&array, &JsValue::from_str(id)) else {
        let _ = tx.abort();
        return false;
    };
    let (done_tx, done_rx) = oneshot::channel::<bool>();
    let sender = std::rc::Rc::new(std::cell::RefCell::new(Some(done_tx)));
    let sender_complete = sender.clone();
    let on_complete = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        if let Some(tx) = sender_complete.borrow_mut().take() {
            let _ = tx.send(true);
        }
    });
    let sender_abort = sender.clone();
    let on_abort = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        if let Some(tx) = sender_abort.borrow_mut().take() {
            let _ = tx.send(false);
        }
    });
    tx.set_oncomplete(Some(on_complete.as_ref().unchecked_ref()));
    tx.set_onabort(Some(on_abort.as_ref().unchecked_ref()));
    on_complete.forget();
    on_abort.forget();
    let put_abort = tx.clone();
    let on_put_error = wasm_bindgen::closure::Closure::once(move |_ev: web_sys::Event| {
        let _ = put_abort.abort();
    });
    put_req.set_onerror(Some(on_put_error.as_ref().unchecked_ref()));
    on_put_error.forget();
    done_rx.await.unwrap_or(false)
}

/// 附件字节是否存在（恢复时判定 Available/Missing；缺 blob 不伪造内容）。
pub async fn has_asset(id: &str) -> bool {
    let Some(db) = open_db().await else {
        return false;
    };
    let Ok(tx) = db.transaction_with_str_and_mode(ASSET_STORE, web_sys::IdbTransactionMode::Readonly)
    else {
        return false;
    };
    let Ok(store) = tx.object_store(ASSET_STORE) else {
        return false;
    };
    let Ok(get_req) = store.get(&JsValue::from_str(id)) else {
        return false;
    };
    let (got_tx, got_rx) = oneshot::channel::<Option<JsValue>>();
    let on_get = wasm_bindgen::closure::Closure::once(move |ev: web_sys::Event| {
        let value = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbRequest>().ok())
            .and_then(|req| req.result().ok());
        let _ = got_tx.send(value);
    });
    get_req.set_onsuccess(Some(on_get.as_ref().unchecked_ref()));
    on_get.forget();
    got_rx
        .await
        .ok()
        .flatten()
        .map(|value| !value.is_undefined() && !value.is_null())
        .unwrap_or(false)
}
