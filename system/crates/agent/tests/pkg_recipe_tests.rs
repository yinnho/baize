use std::fs;
use std::path::Path;

/// Positive + Negative validation of the committed `system/local-pkgs/aginx-agent/` 四件套 & svcd unit.
#[test]
fn local_pkg_aginx_agent_recipe_and_svcd_unit_are_valid() {
    let pkg_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-pkgs/aginx-agent");
    let pkg_toml_raw = fs::read_to_string(pkg_dir.join("pkg.toml")).expect("pkg.toml must exist");
    let skill_md = fs::read_to_string(pkg_dir.join("SKILL.md")).expect("SKILL.md must exist");
    assert!(!skill_md.trim().is_empty(), "SKILL.md must be non-empty");

    let doc: toml::Value = toml::from_str(&pkg_toml_raw).expect("pkg.toml must parse");
    let tbl = doc.as_table().unwrap();

    assert_eq!(tbl["name"].as_str(), Some("aginx-agent"));
    assert_eq!(tbl["exec"].as_str(), Some("bin/aginx-agent"));
    assert_eq!(tbl["depends"].as_str(), Some("aginx-secretd"));
    let ver = tbl["version"].as_str().unwrap();
    let url = tbl["url"].as_str().unwrap();
    assert!(
        url.contains(&format!("v{ver}")),
        "url '{url}' must match version '{ver}' (url drift gate)"
    );

    // Validate `[service]` against crates/pkg & aginx-svc constraints
    let svc = tbl["service"]
        .as_table()
        .expect("[service] table must exist for aginx-svcd");
    let cmd = svc["cmd"].as_str().expect("[service].cmd required");
    assert!(cmd.starts_with('/'), "[service].cmd must be absolute path");
    assert_eq!(cmd, "/var/bin/aginx-agent");

    for (k, v) in svc {
        let valid_type = v.is_str()
            || v.is_bool()
            || v.as_array()
                .map(|a| a.iter().all(|i| i.is_str()))
                .unwrap_or(false);
        assert!(
            valid_type,
            "[service].{k} must be str, bool, or str-array for aginx-svc parser"
        );
    }

    let args: Vec<&str> = svc["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(args.contains(&"serve"));
    assert!(args.contains(&"/run/aginx-agent.sock"));
    // Negative: service must bind UDS only — never expose 0.0.0.0 TCP port
    assert!(!args.iter().any(|a| a.contains("0.0.0.0")));
}
