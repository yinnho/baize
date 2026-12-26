use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use aginx_agent::tools::{execute_tool, tool_definitions};
use aginx_agent::workspace::Workspace;
use serde_json::{json, Value};
use tempfile::TempDir;

fn write_sample_weixin_leg(home: &Path) {
    let leg_dir = home.join("channels/weixin-oa/leg");
    fs::create_dir_all(&leg_dir).unwrap();
    fs::write(
        leg_dir.join("api-leg.toml"),
        r#"
[[tool]]
name = "weixin_mp_draft_add"
description = "Create a draft article in WeChat OA"
url = "https://api.weixin.qq.com/cgi-bin/draft/add"
method = "POST"
admin = false

[tool.params.title]
type = "string"
required = true
description = "Article title"

[[tool]]
name = "weixin_mp_freepublish"
description = "Publish draft publicly (admin gated)"
url = "https://api.weixin.qq.com/cgi-bin/freepublish/submit"
method = "POST"
admin = true
"#,
    )
    .unwrap();
}

/// Positive + Negative: non-admin D17 tools appear in OpenAI tools[], while admin=true tools
/// are hidden AND hard-blocked with PermissionDenied even if the model forges the tool name.
#[tokio::test]
async fn d17_api_leg_exposes_safe_tool_and_double_gates_admin_tool() {
    let tmp = TempDir::new().unwrap();
    write_sample_weixin_leg(tmp.path());

    let ws = Workspace::load(tmp.path(), "system");
    let defs = tool_definitions(&ws);
    let names: Vec<&str> = defs
        .iter()
        .filter_map(|d| d["function"]["name"].as_str())
        .collect();

    assert!(names.contains(&"weixin_mp_draft_add"));
    // Negative: admin=true tool MUST NOT appear in model tools[]
    assert!(!names.contains(&"weixin_mp_freepublish"));

    // Negative: forged call to admin=true tool MUST be rejected before spawning aginx-api
    let err = execute_tool(&ws, "weixin_mp_freepublish", &json!({}))
        .await
        .expect_err("admin=true tool must be denied");
    assert!(
        err.to_string().contains("PermissionDenied"),
        "expected PermissionDenied, got: {err}"
    );
}

/// Positive: workflow `policy.toml` restricts which D17 legs/tools are visible & callable.
#[tokio::test]
async fn d17_workspace_policy_filters_legs_and_tools() {
    let tmp = TempDir::new().unwrap();
    write_sample_weixin_leg(tmp.path());

    let wf_dir = tmp.path().join("workflows/readonly-bot");
    fs::create_dir_all(&wf_dir).unwrap();
    fs::write(wf_dir.join("policy.toml"), "api_legs = [\"other-channel\"]\n").unwrap();

    let ws = Workspace::load(tmp.path(), "readonly-bot");
    let defs = tool_definitions(&ws);
    assert!(!defs
        .iter()
        .any(|d| d["function"]["name"] == "weixin_mp_draft_add"));

    let err = execute_tool(&ws, "weixin_mp_draft_add", &json!({"title": "hi"}))
        .await
        .expect_err("disallowed leg must fail");
    assert!(err.to_string().contains("PermissionDenied"));
}

/// Positive: executing a non-admin D17 tool spawns `aginx-api run` with stripped brain secret
/// and passes `--channel` / `--account` / `--param` cleanly (never `--admin`).
#[tokio::test]
async fn d17_execute_spawns_isolated_aginx_api_bridge() {
    let tmp = TempDir::new().unwrap();
    write_sample_weixin_leg(tmp.path());

    // Create a mock `aginx-api` script that echoes argv and checks env isolation
    let mock_bin = tmp.path().join("mock-aginx-api.sh");
    fs::write(
        &mock_bin,
        "#!/bin/sh\necho \"ARGV:$*\"\necho \"KEY:${AGINXBRAIN_API_KEY:-NONE}\"\n",
    )
    .unwrap();
    let mut perms = fs::metadata(&mock_bin).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&mock_bin, perms).unwrap();

    unsafe {
        std::env::set_var("AGINX_API_BIN", &mock_bin);
        std::env::set_var("AGINXBRAIN_API_KEY", "sk-must-not-leak-to-api-leg");
    }

    let ws = Workspace::load(tmp.path(), "system");
    let out = execute_tool(
        &ws,
        "weixin_mp_draft_add",
        &json!({ "account": "main-oa", "title": "白泽日报" }),
    )
    .await
    .unwrap();

    unsafe { std::env::remove_var("AGINX_API_BIN") };

    assert!(out.content.contains("run weixin_mp_draft_add"));
    assert!(out.content.contains("--channel weixin-oa"));
    assert!(out.content.contains("--account main-oa"));
    assert!(out.content.contains("--param title=白泽日报"));
    assert!(!out.content.contains("--admin"));
    assert!(out.content.contains("KEY:NONE"));
    assert!(!out.content.contains("sk-must-not-leak-to-api-leg"));
}

/// Positive + Negative: committed Phone & Box Profiles and `secret.policy` isolation truth.
#[test]
fn committed_profiles_and_secret_policy_enforce_isolation() {
    let rootfs_aginx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/aginx");

    let phone: toml::Value =
        toml::from_str(&fs::read_to_string(rootfs_aginx.join("profiles/phone.toml")).unwrap())
            .unwrap();
    let box_p: toml::Value =
        toml::from_str(&fs::read_to_string(rootfs_aginx.join("profiles/box.toml")).unwrap())
            .unwrap();

    let phone_pkgs: Vec<&str> = phone["profile"]["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let box_pkgs: Vec<&str> = box_p["profile"]["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();

    assert!(phone_pkgs.contains(&"aginx-agent"));
    assert!(phone_pkgs.contains(&"aginx-term"));
    assert!(phone_pkgs.contains(&"aginx-voice"));

    assert!(box_pkgs.contains(&"aginx-agent"));
    // Negative: headless Box Profile MUST NOT include phone display/voice packages
    assert!(!box_pkgs.contains(&"aginx-term"));
    assert!(!box_pkgs.contains(&"aginx-voice"));

    // Verify secret.policy grants brain.primary to aginx-agent, NOT weixin-oa credentials
    let sp: Value =
        serde_json::from_str(&fs::read_to_string(rootfs_aginx.join("secret.policy")).unwrap())
            .unwrap();
    let brain_allow = sp["allow"]["brain.primary"].as_array().unwrap();
    assert!(brain_allow
        .iter()
        .any(|v| v.as_str() == Some("/var/bin/aginx-agent")));
    for (scope, list) in sp["allow"].as_object().unwrap() {
        if scope.starts_with("weixin-oa:") {
            assert!(
                !list
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v.as_str().unwrap_or("").contains("aginx-agent")),
                "aginx-agent must not have direct secretd access to {scope}"
            );
        }
    }
}
