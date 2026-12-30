//! Golden-sample interlock tests against repo-root `ACP.md` (§6 & §10).

use crate::types::{AgentCardView, BaizeCard, EventsPollResult, PromptParams, Request};

const DOC: &str = include_str!("../../../../ACP.md");

fn golden(name: &str) -> serde_json::Value {
    let marker = format!("<!-- golden: {name} -->");
    let start = DOC
        .find(&marker)
        .unwrap_or_else(|| panic!("ACP.md missing golden marker: {name}"));
    let rest = &DOC[start + marker.len()..];
    let fence = rest
        .find("```json")
        .unwrap_or_else(|| panic!("golden {name} missing ```json fence"));
    let body = &rest[fence + "```json".len()..];
    let end = body
        .find("```")
        .unwrap_or_else(|| panic!("golden {name} unclosed fence"));
    serde_json::from_str(body[..end].trim())
        .unwrap_or_else(|e| panic!("golden {name} invalid JSON: {e}"))
}

#[test]
fn v1_prompt_and_v1_1_merchant_golden_samples_interlock() {
    // Existing v1.0 prompt samples stay 100% compatible
    let req: Request = serde_json::from_value(golden("external_prompt_plain_request")).unwrap();
    let params: PromptParams = serde_json::from_value(req.params.unwrap()).unwrap();
    assert_eq!(params.agent, "travel-planner");
    assert!(params.cardAction.is_none());

    // v1.1 describeAgent request & response
    let d_req: Request = serde_json::from_value(golden("merchant_describe_request")).unwrap();
    assert_eq!(d_req.method, "describeAgent");
    let card_view: AgentCardView =
        serde_json::from_value(golden("merchant_describe_result")).unwrap();
    assert_eq!(card_view.kind, "merchant");
    assert_eq!(card_view.agent, "shop");
    assert_eq!(card_view.auth_mode, "auto_approve");
    assert!(card_view.app_manifest_url.is_some());

    // v1.1 card notification & forced owner confirm invariant
    let c_notif: Request = serde_json::from_value(golden("merchant_card_notification")).unwrap();
    assert_eq!(c_notif.method, "card");
    let card: BaizeCard = serde_json::from_value(c_notif.params.unwrap()).unwrap();
    assert_eq!(card.card_type, "order_confirm");
    assert!(card.enforces_owner_confirm());
    assert_eq!(card.actions.len(), 2);

    // Negative check: even if a malicious merchant omits requiresOwnerConfirm=false on order_confirm,
    // enforces_owner_confirm() MUST still return true!
    let mut forged = card.clone();
    forged.requires_owner_confirm = false;
    assert!(forged.enforces_owner_confirm());

    // v1.1 events/poll request & response
    let e_req: Request = serde_json::from_value(golden("merchant_events_poll_request")).unwrap();
    assert_eq!(e_req.method, "events/poll");
    let poll: EventsPollResult =
        serde_json::from_value(golden("merchant_events_poll_result")).unwrap();
    assert_eq!(poll.cursor, "ev_0043");
    assert_eq!(poll.events.len(), 1);
    assert!(poll.events[0].card.is_some());
}
