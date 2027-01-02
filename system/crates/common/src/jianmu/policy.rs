//! Unified kernel-level auto-reply execution policy shared across ALL 建木 channels
//! (`weixin`, `wecom`, `feishu`, `dingtalk`, `douyin`, `agent://`, and future legs).
//!
//! Hard security invariant (fail-closed):
//! - ONLY the explicitly bound owner WeChat account (`channel_type == "weixin" && is_owner`)
//!   in `"assistant"` mode may invoke `"system"` (or an account-bound workflow), fall back to ACP,
//!   or emit `[IMAGE:...]` / `[FILE:...]` local media markers.
//! - When a Directory Provider explicitly enables `concierge_mode = true` on a self-hosted
//!   WeChat iLink node, non-owner WeChat users in `"concierge"` mode route into
//!   `DIRECTORY_CONCIERGE_AGENT`, strictly sandboxed with zero host access and ACP/media disabled.
//! - EVERY other contact (personal Baize phones, `"proxy"` mode, WeCom / Feishu / DingTalk /
//!   Douyin DM / guest WeChat) is unconditionally forced onto `GUEST_PROXY_AGENT`, with ACP
//!   fallback and local media-marker exfiltration hard-disabled.

use super::{
    DIRECTORY_CONCIERGE_AGENT, GUEST_PROXY_AGENT, WX_MODE_ASSISTANT, WX_MODE_CONCIERGE,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyExecPolicy {
    pub agent: String,
    pub sandboxed: bool,
    pub allow_acp_fallback: bool,
    pub allow_media_markers: bool,
}

pub fn resolve_reply_execution_policy(
    channel_type: &str,
    is_owner: bool,
    contact_mode: &str,
    account_bind: Option<&str>,
    default_agent: &str,
) -> ReplyExecPolicy {
    resolve_reply_execution_policy_with_concierge(
        channel_type,
        is_owner,
        contact_mode,
        account_bind,
        default_agent,
        false,
    )
}

pub fn resolve_reply_execution_policy_with_concierge(
    channel_type: &str,
    is_owner: bool,
    contact_mode: &str,
    account_bind: Option<&str>,
    default_agent: &str,
    concierge_mode: bool,
) -> ReplyExecPolicy {
    let owner_assistant = channel_type.eq_ignore_ascii_case("weixin")
        && is_owner
        && contact_mode == WX_MODE_ASSISTANT;
    if owner_assistant {
        let agent = account_bind
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_agent)
            .to_string();
        ReplyExecPolicy {
            agent,
            sandboxed: false,
            allow_acp_fallback: true,
            allow_media_markers: true,
        }
    } else if concierge_mode
        && channel_type.eq_ignore_ascii_case("weixin")
        && !is_owner
        && contact_mode == WX_MODE_CONCIERGE
    {
        ReplyExecPolicy {
            agent: DIRECTORY_CONCIERGE_AGENT.to_string(),
            sandboxed: true,
            allow_acp_fallback: false,
            allow_media_markers: false,
        }
    } else {
        ReplyExecPolicy {
            agent: GUEST_PROXY_AGENT.to_string(),
            sandboxed: true,
            allow_acp_fallback: false,
            allow_media_markers: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jianmu::WX_MODE_PROXY;

    #[test]
    fn unified_policy_enforces_sandbox_across_all_channels_including_douyin() {
        // Positive: bound owner WeChat in assistant mode gets full agent + media
        let owner = resolve_reply_execution_policy(
            "weixin",
            true,
            WX_MODE_ASSISTANT,
            Some("ops"),
            "system",
        );
        assert_eq!(owner.agent, "ops");
        assert!(!owner.sandboxed);
        assert!(owner.allow_acp_fallback);
        assert!(owner.allow_media_markers);

        // Negative: Douyin / Feishu / WeCom / DingTalk NEVER escape guest_proxy even if
        // caller passes is_owner=true or mode="assistant"
        for ch in ["douyin", "wecom", "feishu", "dingtalk", "agent"] {
            let pol = resolve_reply_execution_policy(
                ch,
                true,
                WX_MODE_ASSISTANT,
                Some("system"),
                "system",
            );
            assert_eq!(pol.agent, GUEST_PROXY_AGENT, "channel={ch}");
            assert!(pol.sandboxed, "channel={ch}");
            assert!(!pol.allow_acp_fallback, "channel={ch}");
            assert!(!pol.allow_media_markers, "channel={ch}");
        }

        // Negative: non-owner WeChat in proxy or spoofed assistant mode stays sandboxed
        let guest = resolve_reply_execution_policy(
            "weixin",
            false,
            WX_MODE_PROXY,
            Some("system"),
            "system",
        );
        assert_eq!(guest.agent, GUEST_PROXY_AGENT);
        assert!(guest.sandboxed);

        // Positive: concierge mode enabled on Directory node routes non-owner WeChat to concierge
        let conc = resolve_reply_execution_policy_with_concierge(
            "weixin",
            false,
            WX_MODE_CONCIERGE,
            None,
            "system",
            true,
        );
        assert_eq!(conc.agent, DIRECTORY_CONCIERGE_AGENT);
        assert!(conc.sandboxed);
        assert!(!conc.allow_media_markers);
    }
}
