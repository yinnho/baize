//! Idempotent one-shot migration from legacy `/home/channels/jianmu/` to `/home/jianmu/`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::{
    append_message, default_true, files_dir, mark_thread_read, photos_dir, profile_path,
    save_chat_file, save_chat_image, set_weixin_contact, write_profile, JianmuMessage,
    JianmuProfile,
};

// ---------------------------------------------------------------------------
// One-Shot Migration from Legacy `/home/channels/jianmu/` -> `/home/jianmu/`
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
struct LegacyWeixinContact {
    #[serde(default)]
    alias: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    note: String,
}

#[derive(Debug, Deserialize, Default)]
struct LegacySettings {
    #[serde(default = "default_true")]
    weixin_auto_reply: bool,
    #[serde(default)]
    my_nickname: String,
    #[serde(default = "default_true")]
    notify_sound: bool,
    #[serde(default)]
    contacts: HashMap<String, LegacyWeixinContact>,
    #[serde(default)]
    last_read: HashMap<String, u64>,
}

/// Idempotently migrate legacy `/home/channels/jianmu/{messages.jsonl,settings.json}` into the
/// new `/home/jianmu/` per-chat tree, then remove `/home/channels/jianmu/`.
pub fn migrate_legacy_channels_jianmu(home: &Path) -> usize {
    let legacy_dir = home.join("channels").join("jianmu");
    if !legacy_dir.is_dir() {
        return 0;
    }
    let mut migrated_msgs = 0usize;

    // 1. Migrate legacy settings.json -> profile.json + per-chat chat.json
    if let Ok(raw) = fs::read_to_string(legacy_dir.join("settings.json"))
        && let Ok(ls) = serde_json::from_str::<LegacySettings>(&raw) {
            if !profile_path(home).exists() {
                let _ = write_profile(
                    home,
                    &JianmuProfile {
                        my_nickname: ls.my_nickname,
                        notify_sound: ls.notify_sound,
                        default_primary_auto_reply: ls.weixin_auto_reply,
                        owner_weixin_uid: String::new(),
                    },
                );
            }
            for (uid, c) in ls.contacts {
                let _ = set_weixin_contact(home, &uid, &c.alias, &c.mode, &c.note);
            }
            for (tid, ts) in ls.last_read {
                let _ = mark_thread_read(home, &tid, ts);
            }
        }

    // 2. Migrate legacy messages.jsonl -> per-chat /home/jianmu/chats/<slug>/messages.jsonl
    //    (and relocate any wx_* photo or file referenced by chat messages into the chat's folder)
    if let Ok(raw) = fs::read_to_string(legacy_dir.join("messages.jsonl")) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(mut m) = serde_json::from_str::<JianmuMessage>(trimmed) else {
                continue;
            };
            // Relocate ONLY legacy inbound (`direction == "in"`) chat-originated files/images
            // that were auto-dumped into `/home/{photos,files}` before `/home/jianmu/` existed.
            // Never remove user's own outbound camera shots (`cam_*.jpg`) or personal files.
            if m.direction == "in"
                && let Some(ref sp) = m.saved_path.clone() {
                    let p = Path::new(sp);
                    if p.is_file()
                        && (p.starts_with(photos_dir(home)) || p.starts_with(files_dir(home)))
                        && let Ok(bytes) = fs::read(p) {
                            let moved = if m.kind == "image" {
                                save_chat_image(home, &m.thread_id, "wx", &bytes)
                            } else {
                                let fnm = m
                                    .filename
                                    .as_deref()
                                    .or_else(|| p.file_name().and_then(|n| n.to_str()))
                                    .unwrap_or("file");
                                save_chat_file(home, &m.thread_id, fnm, &bytes)
                            };
                            if let Ok((new_p, new_name)) = moved {
                                m.saved_path = Some(new_p.to_string_lossy().to_string());
                                m.filename = Some(new_name);
                                let _ = fs::remove_file(p);
                            }
                        }
                }
            if append_message(home, &m).is_ok() {
                migrated_msgs += 1;
            }
        }
    }

    let _ = fs::remove_dir_all(&legacy_dir);
    migrated_msgs
}

