//! An agent withdrawing one of its own open requests. OpenCode sends
//! `$/cancel_request {requestId}` for a permission request or a form it no
//! longer needs, such as after `session/cancel` (GEN-288). A withdrawn request
//! gets no response.
use serde_json::Value;

const METHOD: &str = "$/cancel_request";

/// The id of the agent request a notification withdraws, exactly as the agent
/// sent it (a string or a number). `None` for any other notification and for a
/// withdrawal that names no usable id.
pub fn withdrawn_request(method: &str, params: &Value) -> Option<Value> {
    if method != METHOD {
        return None;
    }
    let id = &params["requestId"];
    (id.is_string() || id.is_number()).then(|| id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_withdrawal_names_the_request_id_as_sent() {
        // OpenCode 2.4.2 numbered its permission request 0 (GEN-288).
        for id in [json!(0), json!(17), json!("permission-a")] {
            assert_eq!(
                withdrawn_request("$/cancel_request", &json!({"requestId": id})),
                Some(id)
            );
        }
    }

    #[test]
    fn other_notifications_and_unusable_ids_withdraw_nothing() {
        assert_eq!(
            withdrawn_request("session/update", &json!({"requestId": 0})),
            None
        );
        for params in [
            json!({}),
            json!({"requestId": null}),
            json!({"requestId": {"id": 1}}),
            json!(null),
        ] {
            assert_eq!(withdrawn_request("$/cancel_request", &params), None);
        }
    }
}
