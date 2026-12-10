//! B 类能力（Rust CORE）：附件命令的**补丁计算**，纯函数、零状态。
//!
//! 迁移自 `components/chat-composer/plugins/attachment-tools/src/lib.rs` 的
//! SetAltText / ToggleSendAsFile / MoveAttachment：命令语义留在 Scheme 插件，
//! 补丁/移动跨度的唯一口径落在本 crate（Scheme 不复制实现）。

use serde_json::{json, Value};

/// 校验并产出 alt 文本补丁。空字符串合法；>2000 字符拒绝。
pub fn set_alt(payload: &Value) -> Result<Value, String> {
    let asset_id = payload
        .get("assetId")
        .and_then(|v| v.as_str())
        .ok_or("missing assetId")?;
    let alt = payload.get("alt").and_then(|v| v.as_str()).unwrap_or("");
    if alt.chars().count() > 2000 {
        return Err("alt text too long".to_string());
    }
    Ok(json!({ "assetId": asset_id, "patch": { "alt": alt } }))
}

/// 翻转 sendAsFile 标志，产补丁（编码由宿主发送管线负责）。
pub fn toggle_send_as_file(payload: &Value) -> Result<Value, String> {
    let asset_id = payload
        .get("assetId")
        .and_then(|v| v.as_str())
        .ok_or("missing assetId")?;
    let current = payload
        .get("sendAsFile")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok(json!({ "assetId": asset_id, "patch": { "sendAsFile": !current } }))
}

/// 附件节点移动：target_index = 当前位置 + direction，钳制与无操作判定集中在 CORE。
pub fn move_attachment(payload: &Value, direction: i64) -> Result<Value, String> {
    let asset_id = payload
        .get("assetId")
        .and_then(|v| v.as_str())
        .ok_or("missing assetId")?;
    let order = payload
        .get("order")
        .and_then(|v| v.as_array())
        .ok_or("missing order")?;
    let entries: Vec<(String, String)> = order
        .iter()
        .map(|node| {
            (
                node.get("nodeId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                node.get("assetId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            )
        })
        .collect();
    let current = entries
        .iter()
        .position(|(_, asset)| asset == asset_id)
        .ok_or("asset not in order")?;
    let target = (current as i64 + direction).clamp(0, entries.len() as i64 - 1);
    if target == current as i64 {
        return Err("already at boundary".to_string());
    }
    Ok(json!({ "assetId": asset_id, "removeFrom": current, "insertAt": target }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn alt_missing_id_is_error() {
        assert!(set_alt(&json!({ "alt": "x" })).is_err());
    }

    #[test]
    fn alt_patch() {
        let out = set_alt(&json!({ "assetId": "a1", "alt": "desc" })).unwrap();
        assert_eq!(out["patch"]["alt"], "desc");
    }

    #[test]
    fn alt_too_long() {
        let long = "x".repeat(2001);
        assert!(set_alt(&json!({ "assetId": "a1", "alt": long })).is_err());
    }

    #[test]
    fn toggle_flips() {
        let out = toggle_send_as_file(&json!({ "assetId": "a1", "sendAsFile": false })).unwrap();
        assert_eq!(out["patch"]["sendAsFile"], true);
    }

    #[test]
    fn move_forward_and_boundary() {
        let order = json!([
            { "nodeId": "n0", "assetId": "a0" },
            { "nodeId": "n1", "assetId": "a1" },
            { "nodeId": "n2", "assetId": "a2" }
        ]);
        let payload = json!({ "assetId": "a1", "order": order });
        let out = move_attachment(&payload, 1).unwrap();
        assert_eq!(out["removeFrom"], 1);
        assert_eq!(out["insertAt"], 2);
        assert!(move_attachment(&json!({ "assetId": "a2", "order": order }), 1).is_err());
    }
}
