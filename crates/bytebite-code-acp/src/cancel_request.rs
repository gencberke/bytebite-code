//! An agent withdrawing one of its own open requests. OpenCode sends
//! `$/cancel_request {requestId}` for a permission request or a form it no
//! longer needs, such as after `session/cancel` (GEN-288). A withdrawn request
//! gets no response.
use serde_json::Value;

/// The id of the agent request a `$/cancel_request` notification withdraws,
/// exactly as the agent sent it (a string or a number). The caller matches the
/// method, as for the other agent messages; an error is a malformed withdrawal.
pub fn withdrawn_request(params: &Value) -> Result<Value, &'static str> {
    let id = &params["requestId"];
    if id.is_string() || id.is_number() {
        Ok(id.clone())
    } else {
        Err("request withdrawal names no request id")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_withdrawal_names_the_request_id_as_sent() {
        // OpenCode 2.4.2 numbered its permission request 0 (GEN-288).
        for id in [json!(0), json!(17), json!("permission-a")] {
            assert_eq!(withdrawn_request(&json!({"requestId": id})), Ok(id));
        }
    }

    #[test]
    fn a_withdrawal_without_a_usable_id_is_malformed() {
        for params in [
            json!({}),
            json!({"requestId": null}),
            json!({"requestId": {"id": 1}}),
            json!(null),
        ] {
            assert_eq!(
                withdrawn_request(&params),
                Err("request withdrawal names no request id")
            );
        }
    }
}
