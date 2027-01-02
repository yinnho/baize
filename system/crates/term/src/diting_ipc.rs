//! Low-level `diting` UDS NDJSON IPC, read-only SHM `mmap`, wakeup self-pipe, and `window.baize` preload.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::ui_config::PhoneUiConfig;

pub const DEFAULT_DITING_UI_SOCKET: &str = "/run/diting-ui.sock";

/// Injected via `open.preload_js` before page scripts run; wraps `diting`'s generic
/// `window.__ditingHost` bridge into `baize`'s ergonomic `window.baize` API.
pub const BAIZE_PRELOAD_JS: &str = r#"(function(){
  if (!window.__ditingHost || window.baize) return;
  var h = window.__ditingHost;
  var _disp = window.__baizeDisplay || {
    width: window.innerWidth || 0,
    height: window.innerHeight || 0,
    screenWidth: window.innerWidth || 0,
    screenHeight: window.innerHeight || 0,
    scale: 1,
    safeLeft: 42,
    safeTop: 0,
    barHeight: 0,
    cssWidth: window.innerWidth || 0,
    cssHeight: window.innerHeight || 0
  };
  var _scale = (typeof _disp.scale === "number" && isFinite(_disp.scale) && _disp.scale > 0) ? _disp.scale : 1;
  function _applyDisplayScale() {
    var root = document.documentElement;
    if (!root) return;
    root.style.setProperty("--baize-scale", String(_scale));
    root.style.setProperty("--safe-left", Math.round(_disp.safeLeft || 42) + "px");
    root.style.setProperty("--safe-top", Math.round(_disp.safeTop || 0) + "px");
    var rawMeta = document.querySelector && document.querySelector('meta[name="baize-viewport"][content="raw"]');
    if (!rawMeta && Math.abs(_scale - 1) > 0.005) {
      root.style.zoom = String(_scale);
    }
  }
  _applyDisplayScale();
  if (document.addEventListener) {
    document.addEventListener("DOMContentLoaded", _applyDisplayScale);
  }
  var _evListeners = [];
  window.__baizeScreenBlanked = false;
  var _preEl = null;
  var _preText = "";
  function _setScreenBlanked(blanked) {
    var on = !!blanked;
    window.__baizeScreenBlanked = on;
    var fid = "__baize_power_freeze";
    var fstyle = document.getElementById(fid);
    if (on) {
      if (!fstyle) {
        fstyle = document.createElement("style");
        fstyle.id = fid;
        fstyle.textContent = "*,*::before,*::after{animation-play-state:paused!important;transition-duration:0s!important;}";
        var parent = document.head || document.documentElement;
        if (parent) parent.appendChild(fstyle);
      }
    } else if (fstyle && fstyle.parentNode) {
      fstyle.parentNode.removeChild(fstyle);
    }
    try {
      window.dispatchEvent(new CustomEvent("baize_screen_power", { detail: { blanked: on } }));
    } catch (e) {}
  }
  function _applyImeComposition(p) {
    var commit = (p && typeof p.commit === "string") ? p.commit : "";
    var pre = (p && typeof p.preedit === "string") ? p.preedit : "";
    var el = document.activeElement;
    if (!el || (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA")) {
      if (commit === "" && pre === "" && _preEl && _preText) {
        el = _preEl;
      } else {
        _preEl = null;
        _preText = "";
        return;
      }
    }
    if (_preEl !== el) {
      _preEl = el;
      _preText = "";
    }
    var v = String(el.value || "");
    if (_preText && v.length >= _preText.length && v.slice(v.length - _preText.length) === _preText) {
      v = v.slice(0, v.length - _preText.length);
    }
    var next = v + commit + pre;
    el.value = next;
    _preText = pre;
    if (!pre && document.activeElement !== el) {
      _preEl = null;
    }
    if (document.activeElement === el && el.setSelectionRange) {
      try { el.setSelectionRange(next.length, next.length); } catch (e) {}
    }
    try { el.dispatchEvent(new Event("input", { bubbles: true })); } catch (e) {}
  }
  if (h.onEvent) {
    h.onEvent(function(type, payload) {
      if (type === "ime_composition") {
        _applyImeComposition(payload);
        return;
      }
      if (type === "ime_dismissed" && _preText) {
        _applyImeComposition({ commit: "", preedit: "" });
      }
      if (type === "screen_power") {
        _setScreenBlanked(payload && payload.blanked);
      } else if (type === "ime_shown") {
        if (typeof window.__baizeOnImeHeight === "function") {
          try { window.__baizeOnImeHeight(Number((payload && payload.height) || 0)); } catch (e) {}
        }
      } else if (type === "ime_dismissed") {
        if (typeof window.__baizeOnImeHeight === "function") {
          try { window.__baizeOnImeHeight(0); } catch (e) {}
        }
      }
      for (var i = 0; i < _evListeners.length; i++) {
        try { _evListeners[i](type, payload); } catch (e) {}
      }
    });
  }
  window.baize = {
    theme: h.theme,
    display: _disp,
    toCssPx: function(px){ return Number(px || 0) / _scale; },
    toast: function(m){ if (h.toast) h.toast(String(m)); },
    close: function(){ if (h.close) h.close(); },
    onEvent: function(cb){ if (typeof cb === "function") _evListeners.push(cb); },
    sys: function(){ return h.call("sys", {}); },
    listApps: function(){ return h.call("list_apps", {}); },
    openApp: function(id, title){ return h.call("open_app", { id: String(id || ""), title: title ? String(title) : "" }); },
    deleteApp: function(id){ return h.call("delete_app", { id: String(id || "") }); },
    ask: function(prompt){ return h.call("ask", { prompt: String(prompt || "") }); },
    dismissReply: function(){ return h.call("dismiss_reply", {}); },
    voiceHold: function(active){ return h.call("voice_hold", { active: !!active }); },
    toggleDictation: function(){ return h.call("toggle_dictation", {}); },
    dismissIme: function(){ return h.call("dismiss_ime", {}); },
    scanInstall: function(){ return h.call("scan_install", {}); },
    storage: {
      get: function(k){ return h.call("storage_get", { key: String(k || "") }).then(function(r){ return r ? r.value : null; }); },
      set: function(k, v){ return h.call("storage_set", { key: String(k || ""), value: v }); }
    },
    jianmuOverview: function(){ return h.call("jianmu_overview", {}); },
    jianmuMyCard: function(){ return h.call("jianmu_my_card", {}); },
    jianmuQrState: function(){ return h.call("jianmu_qr_state", {}); },
    jianmuChannelCode: function(channelId, startLogin){ return h.call("jianmu_channel_code", { channel_id: String(channelId || "weixin"), start_login: !!startLogin }); },
    jianmuSetPeerMode: function(id, mode){ return h.call("jianmu_set_peer_mode", { id: String(id || ""), mode: String(mode || "agent_proxy") }); },
    jianmuMessages: function(threadId, limit){ return h.call("jianmu_messages", { thread_id: String(threadId || ""), limit: limit || 80 }); },
    jianmuSend: function(threadId, text, mediaPath, kind){ return h.call("jianmu_send", { thread_id: String(threadId || ""), text: String(text || ""), media_path: mediaPath ? String(mediaPath) : "", kind: kind ? String(kind) : "" }); },
    jianmuWeixinLogin: function(){ return h.call("jianmu_weixin_login", {}); },
    jianmuSetAutoReply: function(enabled){ return h.call("jianmu_set_auto_reply", { enabled: !!enabled }); },
    jianmuSetContact: function(uid, alias, mode, note, channelId){ return h.call("jianmu_set_contact", { uid: String(uid || ""), alias: String(alias || ""), mode: String(mode || "direct"), note: String(note || ""), channel_id: String(channelId || "weixin") }); },
    jianmuSetOwnerWeixin: function(uid){ return h.call("jianmu_set_owner_weixin", { uid: String(uid || "") }); },
    jianmuRemoveContact: function(uid, channelId){ return h.call("jianmu_remove_contact", { uid: String(uid || ""), channel_id: String(channelId || "weixin") }); },
    jianmuMarkRead: function(threadId){ return h.call("jianmu_mark_read", { thread_id: String(threadId || "") }); },
    jianmuSetProfile: function(nickname, notifySound){ return h.call("jianmu_set_profile", { nickname: nickname === undefined ? null : String(nickname), notify_sound: notifySound === undefined ? null : !!notifySound }); },
    jianmuDraftReply: function(threadId){ return h.call("jianmu_draft_reply", { thread_id: String(threadId || "") }); },
    jianmuAddPeer: function(name, uri, mode, note){ return h.call("jianmu_add_peer", { name: String(name || ""), uri: String(uri || ""), mode: String(mode || "direct"), note: String(note || "") }); },
    jianmuProbeAgent: function(uri){ return h.call("jianmu_probe_agent", { uri: String(uri || "") }); },
    jianmuAddMerchant: function(uri, clientName){ return h.call("jianmu_add_merchant", { uri: String(uri || ""), client_name: String(clientName || "baize-phone") }); },
    jianmuCardAction: function(threadId, cardId, actionId, label){ return h.call("jianmu_card_action", { thread_id: String(threadId || ""), card_id: String(cardId || ""), action_id: String(actionId || ""), label: String(label || "") }); },
    jianmuInstallMerchantApp: function(peerId){ return h.call("jianmu_install_merchant_app", { peer_id: String(peerId || "") }); },
    jianmuPollMerchants: function(){ return h.call("jianmu_poll_merchants", {}); },
    jianmuWechatSyncContacts: function(maxPages){ return h.call("jianmu_wechat_sync_contacts", { max_pages: Number(maxPages || 30) }); },
    jianmuDeletePeer: function(id){ return h.call("jianmu_delete_peer", { id: String(id || "") }); },
    jianmuSaveToPhotos: function(path){ return h.call("jianmu_save_to_photos", { path: String(path || "") }); },
    jianmuSaveToFiles: function(path){ return h.call("jianmu_save_to_files", { path: String(path || "") }); },
    jianmuChatMedia: function(threadId){ return h.call("jianmu_chat_media", { thread_id: String(threadId || "") }); },
    jianmuClearChat: function(threadId){ return h.call("jianmu_clear_chat", { thread_id: String(threadId || "") }); },
    scanQr: function(){ return h.call("scan_install", {}); },
    cameraStart: function(lens){ return h.call("camera_start", { lens: String(lens || "rear") }); },
    cameraFrame: function(sinceMs){ return h.call("camera_frame", { since_ms: Number(sinceMs || 0) }); },
    cameraFocus: function(x, y){
      var p = {};
      if (typeof x === "number" && typeof y === "number") { p.x = x; p.y = y; }
      return h.call("camera_focus", p);
    },
    cameraCapture: function(){ return h.call("camera_capture", {}); },
    cameraStop: function(){ return h.call("camera_stop", {}); },
    photosList: function(){ return h.call("photos_list", {}); },
    filesList: function(){ return h.call("files_list", {}); },
    videosList: function(){ return h.call("videos_list", {}); },
    audiosList: function(){ return h.call("audios_list", {}); },
    mediaRead: function(path, maxDim, cropSquare){ return h.call("media_read", { path: String(path || ""), max_dim: Number(maxDim || 0), crop: Boolean(cropSquare) }); },
    filePreview: function(path){ return h.call("file_preview", { path: String(path || "") }); },
    fileDelete: function(path){ return h.call("file_delete", { path: String(path || "") }); },
    playVideo: function(path, title){ return h.call("play_video", { path: String(path || ""), title: title ? String(title) : "" }); },
    audioPlay: function(path, title){ return h.call("audio_play", { path: String(path || ""), title: title ? String(title) : "" }); },
    audioPause: function(paused){ return h.call("audio_pause", { paused: !!paused }); },
    audioSeek: function(posMs){ return h.call("audio_seek", { pos_ms: Math.max(0, Math.round(Number(posMs) || 0)) }); },
    webAudioSetGain: function(gain){ return h.call("web_audio_set_gain", { gain: Math.max(0, Math.min(1, Number(gain))) }); },
    webAudioSetMuted: function(muted){ return h.call("web_audio_set_muted", { muted: !!muted }); },
    webAudioPlayTone: function(freqStart, freqEnd, durMs, wave, gain){
      return h.call("web_audio_play_tone", {
        freq_start: Number(freqStart || 440),
        freq_end: Number(freqEnd === undefined ? (freqStart || 440) : freqEnd),
        dur_ms: Math.max(15, Math.min(1500, Math.round(Number(durMs || 80)))),
        wave: String(wave || "sine"),
        gain: gain === undefined ? 0.35 : Math.max(0, Math.min(0.8, Number(gain)))
      });
    },
    webAudioMetrics: function(){ return h.call("web_audio_metrics", {}); },
    audioVolume: function(vol){ return h.call("audio_volume", { volume: Math.max(0, Math.min(72, Math.round(Number(vol) || 0))) }); },
    audioMute: function(muted){ return h.call("audio_mute", { muted: !!muted }); },
    audioStop: function(){ return h.call("audio_stop", {}); },
    audioStatus: function(){ return h.call("audio_status", {}); },
    flowSnapshot: function(flow){ return h.call("flow_snapshot", { flow: String(flow || "") }); },
    researchSnapshot: function(name, query){ return h.call("research_snapshot", { name: String(name || ""), query: String(query || "") }); },
    researchArchive: function(name, id){ return h.call("research_archive", { name: String(name || ""), id: Number(id || 0) }); },
    researchToggle: function(name, enabled){ return h.call("research_toggle", { name: String(name || ""), enabled: !!enabled }); },
    researchAddQuestion: function(name, question){ return h.call("research_add_question", { name: String(name || ""), question: String(question || "") }); },
    researchRunOnce: function(name){ return h.call("research_run_once", { name: String(name || "") }); },
    mailOverview: function(){ return h.call("mail_overview", {}); },
    mailAuth: function(opts){ return h.call("mail_auth", opts || {}); },
    mailVerify: function(account){ return h.call("mail_verify", { account: String(account || "") }); },
    mailSetPolicy: function(account, policy){ return h.call("mail_set_policy", { account: String(account || ""), policy: String(policy || "confirm") }); },
    mailSetProxy: function(account, proxy){ return h.call("mail_set_proxy", { account: String(account || ""), proxy: String(proxy || "") }); },
    mailRemove: function(account){ return h.call("mail_remove", { account: String(account || "") }); },
    mailInbox: function(account, folder, limit){ return h.call("mail_inbox", { account: String(account || ""), folder: String(folder || "INBOX"), limit: Number(limit || 25) }); },
    mailSearch: function(account, query, limit){ return h.call("mail_search", { account: String(account || ""), query: String(query || ""), limit: Number(limit || 25) }); },
    mailRead: function(account, uid, saveAttachments){ return h.call("mail_read", { account: String(account || ""), uid: Number(uid || 0), save_attachments: !!saveAttachments }); },
    mailSend: function(account, to, cc, subject, body){ return h.call("mail_send", { account: String(account || ""), to: String(to || ""), cc: String(cc || ""), subject: String(subject || ""), body: String(body || "") }); },
    mailApproveDraft: function(draftId){ return h.call("mail_approve_draft", { draft_id: String(draftId || "") }); },
    mailRejectDraft: function(draftId){ return h.call("mail_reject_draft", { draft_id: String(draftId || "") }); },
    gzhOverview: function(){ return h.call("gzh_overview", {}); },
    gzhEgressIp: function(){ return h.call("gzh_egress_ip", {}); },
    gzhAuth: function(opts){ return h.call("gzh_auth", opts || {}); },
    gzhVerify: function(account){ return h.call("gzh_verify", { account: String(account || "") }); },
    gzhSetPolicy: function(account, policy){ return h.call("gzh_set_policy", { account: String(account || ""), policy: String(policy || "draft_only") }); },
    gzhSetProxy: function(account, proxy){ return h.call("gzh_set_proxy", { account: String(account || ""), proxy: String(proxy || "") }); },
    gzhUpdateProfile: function(opts){ return h.call("gzh_update_profile", opts || {}); },
    gzhRemove: function(account){ return h.call("gzh_remove", { account: String(account || "") }); },
    gzhDrafts: function(account, count){ return h.call("gzh_drafts", { account: String(account || ""), count: Number(count || 15) }); },
    gzhDraftGet: function(account, mediaId){ return h.call("gzh_draft_get", { account: String(account || ""), media_id: String(mediaId || "") }); },
    gzhDraftDelete: function(account, mediaId){ return h.call("gzh_draft_delete", { account: String(account || ""), media_id: String(mediaId || "") }); },
    gzhSwapCover: function(account, mediaId, coverPath){ return h.call("gzh_swap_cover", { account: String(account || ""), media_id: String(mediaId || ""), cover_path: String(coverPath || "") }); },
    gzhMaterials: function(account, count){ return h.call("gzh_materials", { account: String(account || ""), count: Number(count || 12) }); },
    gzhPublished: function(account, count){ return h.call("gzh_published", { account: String(account || ""), count: Number(count || 10) }); },
    gzhPublish: function(account, mediaId, title){ return h.call("gzh_publish", { account: String(account || ""), media_id: String(mediaId || ""), title: String(title || "") }); },
    gzhPublishStatus: function(account, publishId){ return h.call("gzh_publish_status", { account: String(account || ""), publish_id: String(publishId || "") }); },
    gzhApproveRequest: function(requestId){ return h.call("gzh_approve_request", { request_id: String(requestId || "") }); },
    gzhRejectRequest: function(requestId){ return h.call("gzh_reject_request", { request_id: String(requestId || "") }); },
    dyOverview: function(){ return h.call("dy_overview", {}); },
    dyTrending: function(limit, filter){ return h.call("dy_trending", { limit: Number(limit || 30), filter: String(filter || "") }); },
    dySearch: function(query, limit){ return h.call("dy_search", { query: String(query || ""), limit: Number(limit || 4) }); },
    dyParse: function(input, download, transcribe){ return h.call("dy_parse", { input: String(input || ""), download: !!download, transcribe: !!transcribe }); },
    dyDownload: function(awemeId){ return h.call("dy_download", { aweme_id: String(awemeId || "") }); },
    dyTranscribe: function(awemeId){ return h.call("dy_transcribe", { aweme_id: String(awemeId || "") }); },
    dyDelete: function(awemeId){ return h.call("dy_delete", { aweme_id: String(awemeId || "") }); },
    dyRadarAdd: function(topic){ return h.call("dy_radar_add", { topic: String(topic || "") }); },
    dyRadarRemove: function(topic){ return h.call("dy_radar_remove", { topic: String(topic || "") }); },
    dyRadarScan: function(topic){ return h.call("dy_radar_scan", { topic: String(topic || "") }); },
    dyCreatorStatus: function(){ return h.call("dy_creator_status", {}); },
    dyCreatorQr: function(force){ return h.call("dy_creator_qr", { force: !!force }); },
    dyCreatorPoll: function(){ return h.call("dy_creator_poll", {}); },
    dyCreator2faSms: function(){ return h.call("dy_creator_2fa_sms", {}); },
    dyCreator2faVerify: function(code){ return h.call("dy_creator_2fa_verify", { code: String(code || "") }); },
    dyCreatorLogout: function(){ return h.call("dy_creator_logout", {}); },
    dyCreatorPersona: function(persona){ return h.call("dy_creator_persona", { persona: String(persona || "") }); },
    dyCreatorBrandKb: function(kb){ return h.call("dy_creator_brand_kb", { kb: String(kb || "") }); },
    dyCreatorVideos: function(count){ return h.call("dy_creator_videos", { count: Number(count || 20) }); },
    dyCommentsSync: function(itemId, count){ return h.call("dy_comments_sync", { item_id: String(itemId || ""), count: Number(count || 30) }); },
    dyCommentDraft: function(commentId, reply, category){ return h.call("dy_comment_draft", { comment_id: String(commentId || ""), reply: String(reply || ""), category: String(category || "") }); },
    dyCommentSend: function(commentId, reply){ return h.call("dy_comment_send", { comment_id: String(commentId || ""), reply: String(reply || "") }); },
    dyCommentIgnore: function(commentId){ return h.call("dy_comment_ignore", { comment_id: String(commentId || "") }); },
    dyPublishPrepare: function(opts){ return h.call("dy_publish_prepare", opts || {}); },
    dyPublishUpdate: function(opts){ return h.call("dy_publish_update", opts || {}); },
    dyPublishSubmit: function(id, mode){ return h.call("dy_publish_submit", { id: String(id || ""), mode: String(mode || "") }); },
    dyPublishCancel: function(id){ return h.call("dy_publish_cancel", { id: String(id || "") }); },
    dyAutoConfig: function(opts){ return h.call("dy_auto_config", opts || {}); },
    dyAutoRun: function(force, dryRun){ return h.call("dy_auto_run", { force: force !== false, dry_run: !!dryRun }); },
    shopOverview: function(){ return h.call("shop_overview", {}); },
    shopQr: function(platform, force){ return h.call("shop_qr", { platform: String(platform || "jd"), force: !!force }); },
    shopPoll: function(platform){ return h.call("shop_poll", { platform: String(platform || "jd") }); },
    shopImport: function(platform, input){ return h.call("shop_import", { platform: String(platform || "jd"), input: String(input || "") }); },
    shopLogout: function(platform){ return h.call("shop_logout", { platform: String(platform || "jd") }); },
    shopSearch: function(platform, query, limit){ return h.call("shop_search", { platform: String(platform || "all"), query: String(query || ""), limit: Number(limit || 8) }); },
    shopDetail: function(platform, skuOrUrl){ return h.call("shop_detail", { platform: String(platform || "jd"), sku_or_url: String(skuOrUrl || "") }); },
    shopCart: function(platform){ return h.call("shop_cart", { platform: String(platform || "all") }); },
    shopCartAdd: function(platform, skuOrUrl, qty){ return h.call("shop_cart_add", { platform: String(platform || "jd"), sku_or_url: String(skuOrUrl || ""), qty: Number(qty || 1) }); },
    shopOrders: function(platform){ return h.call("shop_orders", { platform: String(platform || "all") }); },
    shopBuyPrepare: function(opts){ return h.call("shop_buy_prepare", opts || {}); },
    shopBuyExecute: function(draftId, cartOnly){ return h.call("shop_buy_execute", { draft_id: String(draftId || ""), cart_only: !!cartOnly }); },
    shopBuyCancel: function(draftId){ return h.call("shop_buy_cancel", { draft_id: String(draftId || "") }); },
    shopWatchAdd: function(opts){ return h.call("shop_watch_add", opts || {}); },
    shopWatchRemove: function(id){ return h.call("shop_watch_remove", { id: String(id || "") }); },
    smsList: function(limit){ return h.call("sms_list", { limit: Number(limit || 100) }); },
    smsMarkRead: function(){ return h.call("sms_mark_read", {}); },
    smsDelete: function(id){ return h.call("sms_delete", { id: String(id || "") }); },
    smsDeleteThread: function(from){ return h.call("sms_delete_thread", { from: String(from || "") }); },
    smsClear: function(){ return h.call("sms_clear", {}); },
    smsSend: function(number, text){ return h.call("sms_send", { number: String(number || ""), text: String(text || "") }); },
    phoneStatus: function(){ return h.call("phone_status", {}); },
    phoneDial: function(number, aiMode){ return h.call("phone_dial", { number: String(number || ""), ai_mode: !!aiMode }); },
    phoneAnswer: function(callId){ return h.call("phone_answer", { call_id: String(callId || "") }); },
    phoneHangup: function(callId){ return h.call("phone_hangup", { call_id: String(callId || "") }); },
    phoneSilence: function(callId){ return h.call("phone_silence", { call_id: String(callId || "") }); },
    phoneDtmf: function(callId, tone){ return h.call("phone_dtmf", { call_id: String(callId || ""), tone: String(tone || "") }); },
    phoneRecents: function(limit){ return h.call("phone_recents", { limit: Number(limit || 50) }); },
    videoWebResolve: function(url){ return h.call("video_web_resolve", { url: String(url || "") }); },
    videoWebResolveStream: function(opts){ return h.call("video_web_resolve_stream", opts || {}); },
    videoWebHistory: function(){ return h.call("video_web_history", {}); },
    videoWebHistoryDelete: function(pageUrl){ return h.call("video_web_history_delete", { page_url: String(pageUrl || "") }); },
    playVideoStream: function(opts){ return h.call("play_video_stream", opts || {}); }
  };
})();"#;

pub fn resolve_diting_socket() -> PathBuf {
    if let Ok(v) = std::env::var("DITING_UI_SOCKET")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v);
    }
    PathBuf::from(DEFAULT_DITING_UI_SOCKET)
}

#[derive(Debug, Clone)]
pub(crate) struct PendingHostCall {
    pub session: String,
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone)]
pub(crate) struct AsyncHostReply {
    pub session: String,
    pub id: Value,
    pub ok: bool,
    pub payload: Value,
}

/// Exported DMA-BUF fds received with `event: "opened"` via Unix `SCM_RIGHTS`,
/// waiting for `aginx-term`'s main thread to import into DRM (`PRIME_FD_TO_HANDLE` + `ADDFB2`).
#[derive(Debug)]
pub(crate) struct PendingDmaBufSet {
    pub session: String,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub modifier: u64,
    pub fds: Vec<OwnedFd>,
}

/// Optional read-only `mmap` over a linear `XRGB8888` DMA-BUF fd, used ONLY when CPU
/// compositing is required (IME keyboard, volume/info toast, mini-menu, or screenshot dump).
/// Normal fullscreen Home frames scan out directly via `drmModePageFlip` with zero CPU touch.
#[derive(Debug)]
pub(crate) struct DmaBufReadMap {
    #[allow(dead_code)] // kept alive for mmap lifetime; passed to DMA_BUF_IOCTL_SYNC on Linux/Android
    fd: OwnedFd,
    ptr: *const u8,
    len: usize,
    width: usize,
    height: usize,
    stride: usize,
}

// SAFETY: `ptr` is an immutable read-only `MAP_SHARED` mapping owned exclusively by `DmaBufReadMap`
// for the lifetime of `fd`, guarded by `SurfaceShared`'s `Mutex` on every access.
unsafe impl Send for DmaBufReadMap {}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[repr(C)]
struct DmaBufSync {
    flags: u64,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
const DMA_BUF_IOCTL_SYNC: libc::c_ulong = 0x4008_6200;
#[cfg(any(target_os = "linux", target_os = "android"))]
const DMA_BUF_SYNC_READ: u64 = 1 << 0;
#[cfg(any(target_os = "linux", target_os = "android"))]
const DMA_BUF_SYNC_START: u64 = 0 << 2;
#[cfg(any(target_os = "linux", target_os = "android"))]
const DMA_BUF_SYNC_END: u64 = 1 << 2;

impl DmaBufReadMap {
    pub fn open_dup(src_fd: RawFd, width: usize, height: usize, stride: usize) -> Option<Self> {
        let len = height.checked_mul(stride)?;
        if width == 0 || height == 0 || len == 0 {
            return None;
        }
        let dup_raw = unsafe { libc::fcntl(src_fd, libc::F_DUPFD_CLOEXEC, 0) };
        if dup_raw < 0 {
            return None;
        }
        let fd = unsafe { OwnedFd::from_raw_fd(dup_raw) };
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED || ptr.is_null() {
            return None;
        }
        Some(Self {
            fd,
            ptr: ptr as *const u8,
            len,
            width,
            height,
            stride,
        })
    }

    pub fn copy_into_xrgb(
        &self,
        dst: &mut [u32],
        pitch: usize,
        dst_w: usize,
        dst_y_off: usize,
        max_rows: usize,
    ) {
        let copy_h = self.height.min(max_rows);
        let copy_w = self.width.min(dst_w);
        if copy_h == 0 || copy_w == 0 {
            return;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            let sync = DmaBufSync {
                flags: DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ,
            };
            let _ = libc::ioctl(self.fd.as_raw_fd(), DMA_BUF_IOCTL_SYNC as _, &sync);
        }
        let raw = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
        let row_bytes = copy_w * 4;
        for row in 0..copy_h {
            let src_off = row * self.stride;
            let dst_off = (dst_y_off + row) * pitch;
            if src_off + row_bytes > raw.len() || dst_off + copy_w > dst.len() {
                break;
            }
            let (chunks, _) = raw[src_off..src_off + row_bytes].as_chunks::<4>();
            for (d, c) in dst[dst_off..dst_off + copy_w].iter_mut().zip(chunks.iter()) {
                *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
            }
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            let sync = DmaBufSync {
                flags: DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ,
            };
            let _ = libc::ioctl(self.fd.as_raw_fd(), DMA_BUF_IOCTL_SYNC as _, &sync);
        }
    }

    /// Sequential burst-memcpy snapshot of `(copy_w, copy_h)` XRGB8888 pixels from an mmap'd
    /// Write-Combined / KGSL `DEVICE_LOCAL` DMA-BUF into cached `dst_rows`.
    /// Holds `DMA_BUF_IOCTL_SYNC(READ)` only for contiguous row `copy_nonoverlapping` (~1.2 ms for
    /// `2340×1080` on Adreno 620) instead of strided non-contiguous WC sub-row reads (~56 ms),
    /// eliminating kernel `dma_resv` fence starvation on `diting-gpu`'s 2-slot swapchain.
    pub fn snapshot_xrgb_into(
        &self,
        dst_rows: &mut Vec<u32>,
        max_w: usize,
        max_h: usize,
    ) -> (usize, usize) {
        let copy_w = self.width.min(max_w);
        let copy_h = self.height.min(max_h);
        if copy_w == 0 || copy_h == 0 {
            return (0, 0);
        }
        let needed = copy_w * copy_h;
        if dst_rows.len() < needed {
            dst_rows.resize(needed, 0);
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            let sync = DmaBufSync {
                flags: DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ,
            };
            let _ = libc::ioctl(self.fd.as_raw_fd(), DMA_BUF_IOCTL_SYNC as _, &sync);
        }
        let row_bytes = copy_w * 4;
        let mut valid_h = 0usize;
        for row in 0..copy_h {
            let src_off = row * self.stride;
            if src_off + row_bytes > self.len {
                break;
            }
            #[cfg(target_endian = "little")]
            unsafe {
                std::ptr::copy_nonoverlapping(
                    self.ptr.add(src_off),
                    dst_rows.as_mut_ptr().add(row * copy_w) as *mut u8,
                    row_bytes,
                );
            }
            #[cfg(not(target_endian = "little"))]
            {
                let raw = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
                let (chunks, _) = raw[src_off..src_off + row_bytes].as_chunks::<4>();
                let dst_slice = &mut dst_rows[row * copy_w..(row + 1) * copy_w];
                for (d, c) in dst_slice.iter_mut().zip(chunks.iter()) {
                    *d = u32::from_le_bytes(*c);
                }
            }
            valid_h += 1;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            let sync = DmaBufSync {
                flags: DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ,
            };
            let _ = libc::ioctl(self.fd.as_raw_fd(), DMA_BUF_IOCTL_SYNC as _, &sync);
        }
        (copy_w, valid_h)
    }

    /// 90° CW landscape-to-portrait blit from mmap'd DMA-BUF (`src_w × src_h`, e.g. `2340×1080`
    /// or scaled `1006×464`) into portrait XRGB8888 buffer (`dst_w × max_dst_rows`, e.g. `1080×2340`),
    /// mapping `(lx, ly) -> (px = dst_w - 1 - ly, py = lx)` (with automatic upscaling when scaled).
    pub fn copy_rot90_cw_into_xrgb(
        &self,
        dst: &mut [u32],
        pitch: usize,
        dst_w: usize,
        full_dst_h: usize,
        max_dst_rows: usize,
    ) {
        let mut stage_src = Vec::new();
        let mut stage_strip = Vec::new();
        let (snap_w, snap_h) = self.snapshot_xrgb_into(&mut stage_src, self.width, self.height);
        if snap_w > 0 && snap_h > 0 {
            transpose_xrgb_rot90_cw_scaled_staged(
                &stage_src,
                snap_w,
                snap_h,
                &mut stage_strip,
                dst,
                pitch,
                dst_w,
                full_dst_h,
                max_dst_rows,
            );
        }
    }
}

/// L1D-tiled + L2-strip-buffered 90° CW landscape-to-portrait transpose with fast nearest-neighbor
/// upscaling from cached `&[u32]` (`src_w × src_h`) into Write-Combined DRM dumb-buffer `dst`
/// (`dst_w × full_dst_h`, clipped to `max_dst_rows`), flushing contiguous `dst_w`-pixel portrait rows.
/// When `src_w == full_dst_h && src_h == dst_w`, dispatches directly to the 1:1 unscaled fast path.
#[allow(clippy::too_many_arguments)]
pub(crate) fn transpose_xrgb_rot90_cw_scaled_staged(
    src: &[u32],
    src_w: usize,
    src_h: usize,
    strip_buf: &mut Vec<u32>,
    dst: &mut [u32],
    pitch: usize,
    dst_w: usize,
    full_dst_h: usize,
    max_dst_rows: usize,
) {
    if src_w == full_dst_h && src_h == dst_w {
        transpose_xrgb_rot90_cw_staged(
            src,
            src_w,
            src_h,
            strip_buf,
            dst,
            pitch,
            dst_w,
            max_dst_rows,
        );
        return;
    }
    let clip_h = max_dst_rows.min(full_dst_h);
    if src_w == 0
        || src_h == 0
        || dst_w == 0
        || full_dst_h == 0
        || clip_h == 0
        || pitch < dst_w
        || src.len() < src_w.saturating_mul(src_h)
    {
        return;
    }

    const TILE: usize = 32;
    let row_buf_off = TILE * src_h;
    let needed = row_buf_off + dst_w;
    if strip_buf.len() < needed {
        strip_buf.resize(needed, 0);
    }

    // Precompute horizontal lookup in L1D: portrait `px` -> transposed strip index `src_h - 1 - ly`
    // where `ly = (dst_w - 1 - px) * src_h / dst_w`.
    let mut col_map_stack = [0usize; 2048];
    let mut col_map_heap = Vec::new();
    let col_map: &mut [usize] = if dst_w <= col_map_stack.len() {
        &mut col_map_stack[..dst_w]
    } else {
        col_map_heap.resize(dst_w, 0);
        &mut col_map_heap[..]
    };
    for (px, slot) in col_map.iter_mut().enumerate() {
        let ly = ((dst_w - 1 - px) * src_h) / dst_w;
        *slot = src_h - 1 - ly.min(src_h - 1);
    }

    let exact_2x_x = dst_w == src_h * 2;
    let mut tile = [[0u32; TILE]; TILE];
    let mut lx0 = 0;
    while lx0 < src_w {
        let first_py = (lx0 * full_dst_h).div_ceil(src_w);
        if first_py >= clip_h {
            break;
        }
        let tw = (src_w - lx0).min(TILE);
        let mut ly0 = 0;
        while ly0 < src_h {
            let th = (src_h - ly0).min(TILE);
            for ty in 0..th {
                let ly = ly0 + ty;
                let src_row = &src[ly * src_w + lx0..ly * src_w + lx0 + tw];
                let dst_col = th - 1 - ty;
                for (tx, &px_val) in src_row.iter().enumerate() {
                    tile[tx][dst_col] = px_val & 0x00FF_FFFF;
                }
            }
            let strip_x0 = src_h - ly0 - th;
            for tx in 0..tw {
                let s_off = tx * src_h + strip_x0;
                strip_buf[s_off..s_off + th].copy_from_slice(&tile[tx][..th]);
            }
            ly0 += TILE;
        }

        let (strips, row_slice) = strip_buf.split_at_mut(row_buf_off);
        let out_row = &mut row_slice[..dst_w];
        for tx in 0..tw {
            let lx = lx0 + tx;
            let py0 = (lx * full_dst_h).div_ceil(src_w).min(clip_h);
            let py1 = ((lx + 1) * full_dst_h).div_ceil(src_w).min(clip_h);
            if py0 >= py1 {
                continue;
            }
            let s_row = &strips[tx * src_h..(tx + 1) * src_h];
            if exact_2x_x {
                for (i, &val) in s_row.iter().enumerate() {
                    out_row[i * 2] = val;
                    out_row[i * 2 + 1] = val;
                }
            } else {
                for (dst_px, &src_idx) in out_row.iter_mut().zip(col_map.iter()) {
                    *dst_px = s_row[src_idx];
                }
            }
            for py in py0..py1 {
                let dst_off = py * pitch;
                if dst_off + dst_w <= dst.len() {
                    dst[dst_off..dst_off + dst_w].copy_from_slice(out_row);
                }
            }
        }
        lx0 += TILE;
    }
}

/// L1D-tiled + L2-strip-buffered 90° CW landscape-to-portrait transpose from cached `&[u32]`
/// into Write-Combined DRM dumb-buffer `dst`, flushing full contiguous `max_ly`-pixel portrait rows:
/// maps `(lx, ly)` in `src_w × src_h` -> `(px = dst_w - 1 - ly, py = lx)` in `dst` (`pitch >= dst_w`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn transpose_xrgb_rot90_cw_staged(
    src: &[u32],
    src_w: usize,
    src_h: usize,
    strip_buf: &mut Vec<u32>,
    dst: &mut [u32],
    pitch: usize,
    dst_w: usize,
    max_dst_rows: usize,
) {
    let max_ly = src_h.min(dst_w);
    let max_lx = src_w.min(max_dst_rows);
    if max_ly == 0 || max_lx == 0 || pitch < dst_w || src.len() < src_w.saturating_mul(max_ly) {
        return;
    }
    const TILE: usize = 32;
    let strip_needed = TILE * max_ly;
    if strip_buf.len() < strip_needed {
        strip_buf.resize(strip_needed, 0);
    }
    let base_x = dst_w - max_ly;
    let mut tile = [[0u32; TILE]; TILE];
    let mut lx0 = 0;
    while lx0 < max_lx {
        let tw = (max_lx - lx0).min(TILE);
        let mut ly0 = 0;
        while ly0 < max_ly {
            let th = (max_ly - ly0).min(TILE);
            for ty in 0..th {
                let ly = ly0 + ty;
                let src_row = &src[ly * src_w + lx0..ly * src_w + lx0 + tw];
                let dst_col = th - 1 - ty;
                for (tx, &px_val) in src_row.iter().enumerate() {
                    tile[tx][dst_col] = px_val & 0x00FF_FFFF;
                }
            }
            let strip_x0 = max_ly - ly0 - th;
            for tx in 0..tw {
                let s_off = tx * max_ly + strip_x0;
                strip_buf[s_off..s_off + th].copy_from_slice(&tile[tx][..th]);
            }
            ly0 += TILE;
        }
        for tx in 0..tw {
            let dst_off = (lx0 + tx) * pitch + base_x;
            if dst_off + max_ly <= dst.len() {
                let s_row = &strip_buf[tx * max_ly..(tx + 1) * max_ly];
                dst[dst_off..dst_off + max_ly].copy_from_slice(s_row);
            }
        }
        lx0 += TILE;
    }
}

/// Zero-alloc L1D-tiled 90° CW landscape-to-portrait transpose for in-memory `&[u32]` SHM pixels:
/// maps `(lx, ly)` in `src_w × src_h` -> `(px = dst_w - 1 - ly, py = lx)` in `dst` (`pitch >= dst_w`).
#[cfg(test)]
pub(crate) fn transpose_xrgb_rot90_cw_tiled(
    src: &[u32],
    src_w: usize,
    src_h: usize,
    dst: &mut [u32],
    pitch: usize,
    dst_w: usize,
    max_dst_rows: usize,
) {
    let max_ly = src_h.min(dst_w);
    let max_lx = src_w.min(max_dst_rows);
    if max_ly == 0 || max_lx == 0 || pitch < dst_w || src.len() < src_w.saturating_mul(src_h) {
        return;
    }
    const TILE: usize = 32;
    let mut tile = [[0u32; TILE]; TILE];
    let mut lx0 = 0;
    while lx0 < max_lx {
        let tw = (max_lx - lx0).min(TILE);
        let mut ly0 = 0;
        while ly0 < max_ly {
            let th = (max_ly - ly0).min(TILE);
            for ty in 0..th {
                let ly = ly0 + ty;
                let src_row = &src[ly * src_w + lx0..ly * src_w + lx0 + tw];
                let dst_col = th - 1 - ty;
                for (tx, &px_val) in src_row.iter().enumerate() {
                    tile[tx][dst_col] = px_val & 0x00FF_FFFF;
                }
            }
            let dst_x0 = dst_w - ly0 - th;
            for tx in 0..tw {
                let dst_off = (lx0 + tx) * pitch + dst_x0;
                if dst_off + th <= dst.len() {
                    dst[dst_off..dst_off + th].copy_from_slice(&tile[tx][..th]);
                }
            }
            ly0 += TILE;
        }
        lx0 += TILE;
    }
}

impl Drop for DmaBufReadMap {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct SurfaceShared {
    pub active: bool,
    pub surface_gen: u64,
    pub fullscreen: bool,
    pub landscape: bool,
    pub session: String,
    pub title: String,
    pub shm_path: Option<PathBuf>,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub pixels: Vec<u32>,
    /// True once `opened` attached Linux DRM PRIME DMA-BUF fd(s) via `SCM_RIGHTS`.
    pub dmabuf_active: bool,
    pub active_dmabuf_slot: usize,
    /// Bitmask of `diting` swapchain slots (`0..8`) delivered via `frame_ready` and not yet
    /// acknowledged via `{"op":"frame_released"}` back to `diting`.
    pub held_slots_mask: u8,
    pub pending_dmabuf: Option<PendingDmaBufSet>,
    pub dmabuf_maps: Vec<DmaBufReadMap>,
    /// True once at least one `frame_ready` has populated `pixels` (or signaled a DMA-BUF slot),
    /// preventing any black-frame flash between `opened` and the first painted frame.
    pub has_frame: bool,
    pub dirty: bool,
    /// Total `frame_ready` events received for the active session.
    pub frames_received: u64,
    /// Count of `frame_ready` events that superseded an unpresented dirty frame (host-side coalesce).
    pub frames_coalesced: u64,
    pub toast: Option<(String, Instant)>,
    pub last_error: Option<String>,
    pub pending_calls: Vec<PendingHostCall>,
    /// Set when an `app-*` surface requests close so `poll_with_host` returns cleanly to Home.
    pub app_closed_by_page: bool,
    /// Set when `session == "home"` itself errors/disconnects so we stay on recovery screen.
    pub home_crashed: bool,
    /// True while a `<input>` / `<textarea>` inside the active `diting` surface holds focus.
    pub ime_active: bool,
    pub ime_value: String,
    pub ime_preedit: String,
    pub ime_input_type: String,
}

/// Non-blocking Unix self-pipe used by `reader_loop` and async RPC worker threads
/// to wake `aginx-term`'s main `libc::poll()` loop in <1ms instead of waiting for
/// the idle poll timeout.
pub(crate) struct WakePipe {
    read_fd: RawFd,
    write_fd: RawFd,
}

impl WakePipe {
    pub fn new() -> Option<Self> {
        let mut fds = [-1 as libc::c_int; 2];
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return None;
        }
        for &fd in &fds {
            unsafe {
                let fl = libc::fcntl(fd, libc::F_GETFL);
                if fl >= 0 {
                    libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
                }
                let fdfl = libc::fcntl(fd, libc::F_GETFD);
                if fdfl >= 0 {
                    libc::fcntl(fd, libc::F_SETFD, fdfl | libc::FD_CLOEXEC);
                }
            }
        }
        Some(Self {
            read_fd: fds[0],
            write_fd: fds[1],
        })
    }

    pub fn read_fd(&self) -> RawFd {
        self.read_fd
    }

    pub fn notify(&self) {
        let byte: u8 = 1;
        let _ = unsafe {
            libc::write(
                self.write_fd,
                &byte as *const u8 as *const libc::c_void,
                1,
            )
        };
    }

    pub fn drain(&self) {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe {
                libc::read(
                    self.read_fd,
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                )
            };
            if n <= 0 {
                break;
            }
        }
    }
}

impl Drop for WakePipe {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.read_fd);
            libc::close(self.write_fd);
        }
    }
}

pub(crate) fn notify_wake(wake: &Option<Arc<WakePipe>>) {
    if let Some(w) = wake {
        w.notify();
    }
}

/// Persistent read-only `mmap` over `diting`'s XRGB8888 SHM file.
/// Eliminates per-frame `open()` + up to 4,418 `seek()`/`read()` syscalls and heap allocations.
pub(crate) struct ShmMapping {
    path: PathBuf,
    ino: u64,
    ptr: *const u8,
    len: usize,
}

impl ShmMapping {
    pub fn open(path: &Path, min_bytes: usize) -> std::io::Result<Self> {
        if min_bytes == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "empty shm mapping",
            ));
        }
        let file = File::open(path)?;
        let meta = file.metadata()?;
        let len = usize::try_from(meta.len()).unwrap_or(0);
        if len < min_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                format!("shm too small: {len} < {min_bytes}"),
            ));
        }
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED || ptr.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            path: path.to_path_buf(),
            ino: meta.ino(),
            ptr: ptr as *const u8,
            len,
        })
    }

    pub fn matches(&self, path: &Path, min_bytes: usize) -> bool {
        if self.path != path || self.len < min_bytes {
            return false;
        }
        std::fs::metadata(path)
            .map(|m| m.ino() == self.ino && (m.len() as usize) >= min_bytes)
            .unwrap_or(false)
    }

    pub fn copy_rects_into(
        &self,
        width: usize,
        height: usize,
        stride: usize,
        slot_byte_offset: usize,
        dirty_rects: &[(usize, usize, usize, usize)],
        dst: &mut [u32],
    ) -> std::io::Result<()> {
        let frame_bytes = height.checked_mul(stride).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "size overflow")
        })?;
        let end_bytes = slot_byte_offset.checked_add(frame_bytes).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "size overflow")
        })?;
        if self.len < end_bytes || dst.len() < width.saturating_mul(height) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "shm mapping or dst buffer too small",
            ));
        }
        let raw_all = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
        let full = [(0, 0, width, height)];
        let rects: &[(usize, usize, usize, usize)] = if dirty_rects.is_empty() {
            &full
        } else {
            dirty_rects
        };
        for &(dx, dy, dw, dh) in rects {
            let x0 = dx.min(width);
            let y0 = dy.min(height);
            let x1 = dx.saturating_add(dw).min(width);
            let y1 = dy.saturating_add(dh).min(height);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let row_px = x1 - x0;
            let row_bytes = row_px * 4;
            for y in y0..y1 {
                let src_off = slot_byte_offset + y * stride + x0 * 4;
                if src_off + row_bytes > raw_all.len() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "shm row out of bounds",
                    ));
                }
                let src_row = &raw_all[src_off..src_off + row_bytes];
                let dst_off = y * width + x0;
                let dst_slice = &mut dst[dst_off..dst_off + row_px];
                let (chunks, _) = src_row.as_chunks::<4>();
                for (d, c) in dst_slice.iter_mut().zip(chunks.iter()) {
                    *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
                }
            }
        }
        Ok(())
    }
}

impl Drop for ShmMapping {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
            }
        }
    }
}

pub(crate) fn read_state_map(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub(crate) fn write_state_map(path: &Path, map: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(map).unwrap_or_else(|_| "{}".into()),
    )?;
    std::fs::rename(&tmp, path)
}

pub(crate) fn theme_payload(cfg: &PhoneUiConfig) -> Value {
    let p = cfg.palette();
    let hex = |c: u32| format!("#{:06x}", c & 0x00FF_FFFF);
    json!({
        "mode": cfg.theme.mode,
        "bg": hex(p.bg),
        "card": hex(p.card_top),
        "ink": hex(p.ink),
        "dim": hex(p.dim),
        "accent": hex(p.accent),
    })
}

/// Line-oriented Unix stream reader backed by `recvmsg` so ancillary `SCM_RIGHTS`
/// file descriptors (DMA-BUF fds paired with `event: "opened"`) are preserved and
/// matched cleanly to the exact NDJSON line they accompanied.
pub(crate) struct UnixMsgLineReader {
    stream: UnixStream,
    buf: Vec<u8>,
    stream_read_pos: usize,
    stream_consumed_pos: usize,
    pending_fds: VecDeque<(usize, OwnedFd)>,
}

impl UnixMsgLineReader {
    pub fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            buf: Vec::with_capacity(4096),
            stream_read_pos: 0,
            stream_consumed_pos: 0,
            pending_fds: VecDeque::new(),
        }
    }

    pub fn read_line_with_fds(
        &mut self,
        out: &mut String,
    ) -> std::io::Result<(usize, Vec<OwnedFd>)> {
        out.clear();
        loop {
            if let Some(nl) = self.buf.iter().position(|&b| b == b'\n') {
                let line_len = nl + 1;
                let line_end_pos = self.stream_consumed_pos + line_len;
                let raw_line: Vec<u8> = self.buf.drain(..line_len).collect();
                self.stream_consumed_pos = line_end_pos;
                let mut fds = Vec::new();
                while let Some(&(pos, _)) = self.pending_fds.front() {
                    if pos < line_end_pos {
                        if let Some((_, fd)) = self.pending_fds.pop_front() {
                            fds.push(fd);
                        }
                    } else {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&raw_line);
                out.push_str(&text);
                return Ok((line_len, fds));
            }

            let mut chunk = [0u8; 4096];
            let (n, rx_fds) = recv_chunk_with_fds(self.stream.as_raw_fd(), &mut chunk)?;
            if n == 0 {
                if self.buf.is_empty() {
                    return Ok((0, Vec::new()));
                }
                let line_len = self.buf.len();
                let raw_line = std::mem::take(&mut self.buf);
                self.stream_consumed_pos += line_len;
                let fds: Vec<OwnedFd> = self.pending_fds.drain(..).map(|(_, fd)| fd).collect();
                out.push_str(&String::from_utf8_lossy(&raw_line));
                return Ok((line_len, fds));
            }
            let chunk_start = self.stream_read_pos;
            self.buf.extend_from_slice(&chunk[..n]);
            self.stream_read_pos += n;
            for fd in rx_fds {
                self.pending_fds.push_back((chunk_start, fd));
            }
        }
    }
}

fn recv_chunk_with_fds(sock_fd: RawFd, buf: &mut [u8]) -> std::io::Result<(usize, Vec<OwnedFd>)> {
    const MAX_FDS: usize = 8;
    let fds_bytes = MAX_FDS * std::mem::size_of::<RawFd>();
    let cmsg_space = unsafe { libc::CMSG_SPACE(fds_bytes as libc::c_uint) as usize };
    let ctrl_words = cmsg_space.div_ceil(std::mem::size_of::<usize>()).max(1);
    let mut ctrl = vec![0usize; ctrl_words];
    let mut iov = libc::iovec {
        iov_base: buf.as_mut_ptr() as *mut libc::c_void,
        iov_len: buf.len(),
    };
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = ctrl.as_mut_ptr() as *mut libc::c_void;
    msg.msg_controllen = cmsg_space as _;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    let flags = libc::MSG_CMSG_CLOEXEC;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let flags = 0;

    let n = loop {
        let rc = unsafe { libc::recvmsg(sock_fd, &mut msg, flags) };
        if rc >= 0 {
            break rc as usize;
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        return Err(err);
    };

    let mut received = Vec::new();
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                let hdr_len = libc::CMSG_LEN(0) as usize;
                let total_len = (*cmsg).cmsg_len as usize;
                if total_len > hdr_len {
                    let payload_bytes = total_len - hdr_len;
                    let fd_count = payload_bytes / std::mem::size_of::<RawFd>();
                    let data = libc::CMSG_DATA(cmsg);
                    for i in 0..fd_count {
                        let mut raw: RawFd = -1;
                        std::ptr::copy_nonoverlapping(
                            data.add(i * std::mem::size_of::<RawFd>()),
                            &mut raw as *mut RawFd as *mut u8,
                            std::mem::size_of::<RawFd>(),
                        );
                        if raw >= 0 {
                            #[cfg(not(any(target_os = "linux", target_os = "android")))]
                            {
                                let fl = libc::fcntl(raw, libc::F_GETFD);
                                if fl >= 0 {
                                    let _ = libc::fcntl(raw, libc::F_SETFD, fl | libc::FD_CLOEXEC);
                                }
                            }
                            received.push(OwnedFd::from_raw_fd(raw));
                        }
                    }
                }
            }
            cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
        }
    }
    Ok((n, received))
}

pub(crate) fn reader_loop(
    stream: UnixStream,
    shared: Arc<Mutex<SurfaceShared>>,
    session: String,
    surface_gen: u64,
    wake: Option<Arc<WakePipe>>,
    web_audio: Arc<crate::web_audio::WebAudioHost>,
) {
    let mut reader = UnixMsgLineReader::new(stream);
    let mut line = String::new();
    let mut local_shm: Option<(PathBuf, usize, usize, usize, usize)> = None;
    let mut shm_map: Option<ShmMapping> = None;
    let mut dmabuf_mode = false;
    loop {
        line.clear();
        let rx_fds = match reader.read_line_with_fds(&mut line) {
            Ok((0, _)) | Err(_) => {
                web_audio.close_session(&session);
                if let Ok(mut st) = shared.lock()
                    && st.surface_gen == surface_gen
                    && st.session == session
                    && st.active
                {
                    st.active = false;
                    st.fullscreen = false;
                    st.ime_active = false;
                    st.dmabuf_active = false;
                    st.held_slots_mask = 0;
                    st.pending_dmabuf = None;
                    st.dmabuf_maps.clear();
                    if session == "home" {
                        st.home_crashed = true;
                    } else if session.starts_with("app-") {
                        st.app_closed_by_page = true;
                    }
                    st.last_error = Some("diting 连接断开，已退回恢复页".into());
                    st.dirty = true;
                }
                notify_wake(&wake);
                break;
            }
            Ok((_, fds)) => fds,
        };
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v.get("session").and_then(|s| s.as_str()).unwrap_or(&session) != session {
            continue;
        }
        match v.get("event").and_then(|e| e.as_str()).unwrap_or("") {
            "opened" => {
                let fmt = v.get("format").and_then(|f| f.as_str()).unwrap_or("xrgb8888");
                let rw = v.get("width").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let rh = v.get("height").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let dims_ok = rw > 0 && rh > 0 && rw <= 8192 && rh <= 8192;
                let min_stride = rw.saturating_mul(4);
                let stride = v
                    .get("stride")
                    .and_then(|n| n.as_u64())
                    .unwrap_or(min_stride as u64) as usize;

                if let Some(db) = v.get("dmabuf").and_then(|d| d.as_object()) {
                    let fourcc = db.get("fourcc").and_then(|s| s.as_str()).unwrap_or("");
                    let modifier = db.get("modifier").and_then(|n| n.as_u64()).unwrap_or(0);
                    let d_stride = db
                        .get("stride")
                        .and_then(|n| n.as_u64())
                        .unwrap_or(stride as u64) as usize;
                    if fourcc == "XR24"
                        && dims_ok
                        && d_stride >= min_stride
                        && rh.checked_mul(d_stride).is_some()
                        && !rx_fds.is_empty()
                    {
                        let mut maps = Vec::with_capacity(rx_fds.len());
                        if modifier == 0 {
                            for fd in &rx_fds {
                                if let Some(m) =
                                    DmaBufReadMap::open_dup(fd.as_raw_fd(), rw, rh, d_stride)
                                {
                                    maps.push(m);
                                }
                            }
                        }
                        dmabuf_mode = true;
                        local_shm = None;
                        shm_map = None;
                        let mut stale = false;
                        if let Ok(mut st) = shared.lock() {
                            if st.surface_gen != surface_gen {
                                stale = true;
                            } else {
                                st.shm_path = None;
                                st.width = rw;
                                st.height = rh;
                                st.stride = d_stride;
                                st.pixels.clear();
                                st.dmabuf_active = true;
                                st.active_dmabuf_slot = 0;
                                st.held_slots_mask = 0;
                                st.dmabuf_maps = maps;
                                st.pending_dmabuf = Some(PendingDmaBufSet {
                                    session: session.clone(),
                                    width: rw as u32,
                                    height: rh as u32,
                                    stride: d_stride as u32,
                                    modifier,
                                    fds: rx_fds,
                                });
                                st.has_frame = false;
                                st.dirty = true;
                            }
                        }
                        if stale {
                            break;
                        }
                        notify_wake(&wake);
                        continue;
                    }
                }

                let shm = v
                    .get("shm_path")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                let slots = v
                    .get("slots")
                    .and_then(|n| n.as_u64())
                    .unwrap_or(1)
                    .clamp(1, 2) as usize;
                let Some(shm_path) = shm.filter(|_| {
                    fmt == "xrgb8888"
                        && dims_ok
                        && stride >= min_stride
                        && rw.checked_mul(rh).is_some()
                }) else {
                    if let Ok(mut st) = shared.lock()
                        && st.surface_gen == surface_gen
                    {
                        st.active = false;
                        st.fullscreen = false;
                        st.dmabuf_active = false;
                        st.held_slots_mask = 0;
                        if session == "home" {
                            st.home_crashed = true;
                        }
                        st.last_error = Some("diting opened 参数无效，已退回恢复页".into());
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                    break;
                };
                dmabuf_mode = false;
                local_shm = Some((shm_path.clone(), rw, rh, stride, slots));
                shm_map = rh
                    .checked_mul(stride)
                    .and_then(|fb| fb.checked_mul(slots))
                    .and_then(|min_bytes| ShmMapping::open(&shm_path, min_bytes).ok());
                if let Ok(mut st) = shared.lock() {
                    if st.surface_gen != surface_gen {
                        break;
                    }
                    st.shm_path = Some(shm_path);
                    st.width = rw;
                    st.height = rh;
                    st.stride = stride;
                    st.dmabuf_active = false;
                    st.held_slots_mask = 0;
                    st.pending_dmabuf = None;
                    st.dmabuf_maps.clear();
                    st.pixels = vec![0u32; rw * rh];
                    st.has_frame = false;
                }
            }
            "frame_ready" => {
                let slot = v.get("slot").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                if dmabuf_mode {
                    if let Ok(mut st) = shared.lock() {
                        if st.surface_gen != surface_gen {
                            break;
                        }
                        st.frames_received = st.frames_received.saturating_add(1);
                        if st.dirty {
                            st.frames_coalesced = st.frames_coalesced.saturating_add(1);
                        }
                        st.active_dmabuf_slot = slot;
                        if slot < 8 {
                            st.held_slots_mask |= 1u8 << (slot as u8);
                        }
                        st.has_frame = true;
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                    continue;
                }
                let dirty_rects = parse_dirty_rects(&v);
                if let Some((ref shm_path, rw, rh, stride, slots)) = local_shm {
                    let frame_bytes = rh.saturating_mul(stride);
                    let slot_idx = if slots > 1 { slot % slots } else { 0 };
                    let slot_off = slot_idx.saturating_mul(frame_bytes);
                    let min_bytes = frame_bytes.saturating_mul(slots);
                    let map_valid = shm_map
                        .as_ref()
                        .is_some_and(|m| m.matches(shm_path, min_bytes));
                    if !map_valid {
                        shm_map = ShmMapping::open(shm_path, min_bytes).ok();
                    }
                    let mut updated = false;
                    let mut stale = false;
                    if let Ok(mut st) = shared.lock() {
                        if st.surface_gen != surface_gen {
                            stale = true;
                        } else {
                            let ok = if let Some(ref map) = shm_map {
                                map.copy_rects_into(rw, rh, stride, slot_off, &dirty_rects, &mut st.pixels)
                                    .is_ok()
                            } else {
                                read_shm_rects_into(
                                    shm_path,
                                    rw,
                                    rh,
                                    stride,
                                    slot_off,
                                    &dirty_rects,
                                    &mut st.pixels,
                                )
                                .is_ok()
                            };
                            if ok {
                                st.frames_received = st.frames_received.saturating_add(1);
                                if st.dirty {
                                    st.frames_coalesced = st.frames_coalesced.saturating_add(1);
                                }
                                st.has_frame = true;
                                st.dirty = true;
                                updated = true;
                            }
                        }
                    }
                    if stale {
                        break;
                    }
                    if updated {
                        notify_wake(&wake);
                    }
                }
            }
            "host_call" => {
                let id = v.get("id").cloned().unwrap_or(Value::Null);
                let method = v
                    .get("method")
                    .and_then(|m| m.as_str())
                    .unwrap_or("")
                    .to_string();
                let params = v.get("params").cloned().unwrap_or_else(|| json!({}));
                if !method.is_empty() {
                    if let Ok(mut st) = shared.lock() {
                        if st.surface_gen != surface_gen {
                            break;
                        }
                        st.pending_calls.push(PendingHostCall {
                            session: session.clone(),
                            id,
                            method,
                            params,
                        });
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                }
            }
            "toast" => {
                if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
                    if let Ok(mut st) = shared.lock() {
                        if st.surface_gen != surface_gen {
                            break;
                        }
                        st.toast = Some((
                            msg.to_string(),
                            Instant::now() + Duration::from_millis(2800),
                        ));
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                }
            }
            "ime_focus" => {
                if let Ok(mut st) = shared.lock() {
                    if st.surface_gen != surface_gen {
                        break;
                    }
                    st.ime_active = true;
                    st.ime_value = v
                        .get("value")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    st.ime_preedit.clear();
                    st.ime_input_type = v
                        .get("input_type")
                        .and_then(|s| s.as_str())
                        .unwrap_or("text")
                        .to_string();
                    st.dirty = true;
                }
                notify_wake(&wake);
            }
            "ime_blur" => {
                if let Ok(mut st) = shared.lock() {
                    if st.surface_gen != surface_gen {
                        break;
                    }
                    st.ime_active = false;
                    st.ime_preedit.clear();
                    st.dirty = true;
                }
                notify_wake(&wake);
            }
            "audio_open" => {
                let policy = match v.get("background_policy").and_then(|s| s.as_str()) {
                    Some("duck") => crate::web_audio::BackgroundPolicy::Duck,
                    _ => crate::web_audio::BackgroundPolicy::Pause,
                };
                let transport = v
                    .get("transport")
                    .and_then(|s| s.as_str())
                    .unwrap_or("inline");
                if transport == "memfd_spsc"
                    && let Some(fd) = rx_fds.into_iter().next()
                {
                    let _ = web_audio.open_memfd_session(&session, fd, policy);
                } else {
                    let _ = web_audio.open_session(&session, policy);
                }
            }
            "audio_block" => {
                if let Some(b64) = v.get("pcm_b64").and_then(|s| s.as_str()) {
                    let _ = web_audio.push_pcm_b64(&session, b64);
                }
            }
            "audio_close" => {
                web_audio.close_session(&session);
            }
            "close_request" => {
                web_audio.close_session(&session);
                if let Ok(mut st) = shared.lock()
                    && st.surface_gen == surface_gen
                {
                    st.active = false;
                    st.fullscreen = false;
                    st.ime_active = false;
                    st.held_slots_mask = 0;
                    if session.starts_with("app-") {
                        st.app_closed_by_page = true;
                    }
                    st.dirty = true;
                }
                notify_wake(&wake);
                break;
            }
            "error" => {
                let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("error");
                let msg = v
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("diting error");
                eprintln!("aginx-term: diting surface '{session}' error ({code}): {msg}");
                if let Ok(mut st) = shared.lock()
                    && st.surface_gen == surface_gen
                {
                    st.active = false;
                    st.fullscreen = false;
                    st.ime_active = false;
                    st.held_slots_mask = 0;
                    if session == "home" {
                        st.home_crashed = true;
                    } else if session.starts_with("app-") {
                        st.app_closed_by_page = true;
                        st.toast = Some((
                            "应用响应超时，已返回桌面".to_string(),
                            Instant::now() + Duration::from_millis(2400),
                        ));
                    }
                    st.last_error = Some(format!("diting 异常 ({code}): {msg}，已切回安全壳"));
                    st.dirty = true;
                }
                notify_wake(&wake);
                break;
            }
            _ => {}
        }
    }
}

fn parse_one_rect(d: &Value) -> Option<(usize, usize, usize, usize)> {
    Some((
        d.get("x")?.as_u64()? as usize,
        d.get("y")?.as_u64()? as usize,
        d.get("w")?.as_u64()? as usize,
        d.get("h")?.as_u64()? as usize,
    ))
}

/// Prefer `diting 2de225df+`'s disjoint `dirty_rects` array so SHM reads skip untouched
/// gaps between distant updates; falls back to legacy single `dirty` rect or full frame.
pub(crate) fn parse_dirty_rects(v: &Value) -> Vec<(usize, usize, usize, usize)> {
    if let Some(arr) = v.get("dirty_rects").and_then(|d| d.as_array()) {
        let rects: Vec<_> = arr.iter().filter_map(parse_one_rect).collect();
        if !rects.is_empty() {
            return rects;
        }
    }
    if let Some(one) = v.get("dirty").and_then(parse_one_rect) {
        return vec![one];
    }
    Vec::new()
}

pub(crate) fn read_shm_rects_into(
    path: &Path,
    width: usize,
    height: usize,
    stride: usize,
    slot_byte_offset: usize,
    dirty_rects: &[(usize, usize, usize, usize)],
    dst: &mut [u32],
) -> std::io::Result<()> {
    let mut f = File::open(path)?;
    let full = [(0, 0, width, height)];
    let rects: &[(usize, usize, usize, usize)] = if dirty_rects.is_empty() {
        &full
    } else {
        dirty_rects
    };
    let mut raw: Vec<u8> = Vec::new();
    for &(dx, dy, dw, dh) in rects {
        let x0 = dx.min(width);
        let y0 = dy.min(height);
        let x1 = dx.saturating_add(dw).min(width);
        let y1 = dy.saturating_add(dh).min(height);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let row_bytes = (x1 - x0) * 4;
        if raw.len() != row_bytes {
            raw.resize(row_bytes, 0);
        }
        for y in y0..y1 {
            let off = (slot_byte_offset + y * stride + x0 * 4) as u64;
            f.seek(SeekFrom::Start(off))?;
            f.read_exact(&mut raw)?;
            let dst_row = y * width + x0;
            let (chunks, _) = raw.as_chunks::<4>();
            for (d, c) in dst[dst_row..dst_row + chunks.len()].iter_mut().zip(chunks.iter()) {
                *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn send_bytes_with_fds(sock_fd: RawFd, payload: &[u8], fds: &[RawFd]) -> std::io::Result<usize> {
    let mut iov = libc::iovec {
        iov_base: payload.as_ptr() as *mut libc::c_void,
        iov_len: payload.len(),
    };
    let fds_bytes = std::mem::size_of_val(fds);
    let cmsg_space = if fds.is_empty() {
        0
    } else {
        unsafe { libc::CMSG_SPACE(fds_bytes as libc::c_uint) as usize }
    };
    let ctrl_words = cmsg_space.div_ceil(std::mem::size_of::<usize>()).max(1);
    let mut ctrl = vec![0usize; ctrl_words];
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    if !fds.is_empty() {
        msg.msg_control = ctrl.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = cmsg_space as _;
        unsafe {
            let cmsg = libc::CMSG_FIRSTHDR(&msg);
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(fds_bytes as libc::c_uint) as _;
            std::ptr::copy_nonoverlapping(fds.as_ptr() as *const u8, libc::CMSG_DATA(cmsg), fds_bytes);
        }
    }
    let n = unsafe { libc::sendmsg(sock_fd, &msg, 0) };
    if n < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unix_msg_line_reader_delivers_scm_rights_with_exact_coalesced_line() {
        let (tx, rx) = UnixStream::pair().unwrap();
        let dir = std::env::temp_dir().join(format!("baize-scm-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p0 = dir.join("slot0.raw");
        let p1 = dir.join("slot1.raw");
        std::fs::write(&p0, b"SLOT0-DATA").unwrap();
        std::fs::write(&p1, b"SLOT1-DATA").unwrap();
        let f0 = File::open(&p0).unwrap();
        let f1 = File::open(&p1).unwrap();

        let msg1 = b"{\"event\":\"opened\",\"dmabuf\":{\"fourcc\":\"XR24\"}}\n";
        let msg2 = b"{\"event\":\"frame_ready\",\"slot\":1}\n";
        send_bytes_with_fds(tx.as_raw_fd(), msg1, &[f0.as_raw_fd(), f1.as_raw_fd()]).unwrap();
        (&tx).write_all(msg2).unwrap();
        drop(tx);

        let mut reader = UnixMsgLineReader::new(rx);
        let mut line = String::new();
        let (n1, fds1) = reader.read_line_with_fds(&mut line).unwrap();
        assert_eq!(n1, msg1.len());
        assert!(line.contains("\"opened\""));
        assert_eq!(fds1.len(), 2);
        let mut s0 = String::new();
        let mut s1 = String::new();
        File::from(fds1[0].try_clone().unwrap()).read_to_string(&mut s0).unwrap();
        File::from(fds1[1].try_clone().unwrap()).read_to_string(&mut s1).unwrap();
        assert_eq!(s0, "SLOT0-DATA");
        assert_eq!(s1, "SLOT1-DATA");

        let (n2, fds2) = reader.read_line_with_fds(&mut line).unwrap();
        assert_eq!(n2, msg2.len());
        assert!(line.contains("\"frame_ready\""));
        assert!(fds2.is_empty());

        let (n3, _) = reader.read_line_with_fds(&mut line).unwrap();
        assert_eq!(n3, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tiled_rot90_cw_matches_exact_landscape_to_portrait_mapping() {
        // Non-multiple-of-32 dimensions + padded destination pitch + partial clip_bottom
        let (src_w, src_h) = (70usize, 37usize);
        let (dst_w, dst_h, pitch) = (37usize, 70usize, 44usize);
        let mut src_u32 = vec![0u32; src_w * src_h];
        let src_stride = (src_w + 5) * 4; // padded DMA-BUF byte stride
        let mut raw_bytes = vec![0u8; src_stride * src_h];
        for ly in 0..src_h {
            for lx in 0..src_w {
                let px = (((ly as u32 + 1) << 16) | ((lx as u32 + 1) << 4) | 0x0A) & 0x00FF_FFFF;
                src_u32[ly * src_w + lx] = px;
                let off = ly * src_stride + lx * 4;
                raw_bytes[off..off + 4].copy_from_slice(&(px | 0xFF00_0000).to_le_bytes());
            }
        }

        let mut expected = vec![0xDEAD_BEEFu32; pitch * dst_h];
        let clip_rows = 65usize;
        for ly in 0..src_h.min(dst_w) {
            let px = dst_w - 1 - ly;
            for lx in 0..src_w.min(clip_rows) {
                expected[lx * pitch + px] = src_u32[ly * src_w + lx];
            }
        }

        let mut got_shm = vec![0xDEAD_BEEFu32; pitch * dst_h];
        transpose_xrgb_rot90_cw_tiled(&src_u32, src_w, src_h, &mut got_shm, pitch, dst_w, clip_rows);
        assert_eq!(got_shm, expected);

        let p = std::env::temp_dir().join(format!("baize-rot90-dmabuf-{}.raw", std::process::id()));
        std::fs::write(&p, &raw_bytes).unwrap();
        let f = File::open(&p).unwrap();
        let map = DmaBufReadMap::open_dup(f.as_raw_fd(), src_w, src_h, src_stride).unwrap();
        let mut got_dma = vec![0xDEAD_BEEFu32; pitch * dst_h];
        map.copy_rot90_cw_into_xrgb(&mut got_dma, pitch, dst_w, dst_h, clip_rows);
        assert_eq!(got_dma, expected);

        // Also verify src_h < dst_w preserves untouched left columns [0 .. dst_w - src_h)
        let wider_dst_w = 50usize;
        let wider_pitch = 56usize;
        let mut expected_wider = vec![0xCAFE_BABEu32; wider_pitch * dst_h];
        for ly in 0..src_h {
            let px = wider_dst_w - 1 - ly;
            for lx in 0..src_w.min(clip_rows) {
                expected_wider[lx * wider_pitch + px] = src_u32[ly * src_w + lx];
            }
        }
        let mut stage_src = Vec::new();
        let mut stage_strip = Vec::new();
        let (sw, sh) = map.snapshot_xrgb_into(&mut stage_src, clip_rows, wider_dst_w);
        let mut got_wider = vec![0xCAFE_BABEu32; wider_pitch * dst_h];
        transpose_xrgb_rot90_cw_staged(
            &stage_src,
            sw,
            sh,
            &mut stage_strip,
            &mut got_wider,
            wider_pitch,
            wider_dst_w,
            clip_rows,
        );
        let _ = std::fs::remove_file(&p);
        assert_eq!(got_wider, expected_wider);
    }

    #[test]
    fn scaled_rot90_cw_upscales_landscape_to_portrait_exact_mapping() {
        // Test BOTH exact 2x (540->1080) and non-integer render_scale (e.g. 0.43 -> 43x20 to 46x100)
        for &(src_w, src_h, dst_w, dst_h, clip_h) in &[
            (50usize, 24usize, 48usize, 100usize, 100usize), // exact 2x
            (43usize, 20usize, 46usize, 100usize, 83usize),  // non-integer + clipped
        ] {
            let pitch = dst_w + 6;
            let mut src = vec![0u32; src_w * src_h];
            for ly in 0..src_h {
                for lx in 0..src_w {
                    src[ly * src_w + lx] = (((ly as u32 + 3) << 16) | ((lx as u32 + 7) << 4)) & 0x00FF_FFFF;
                }
            }
            let mut expected = vec![0xDEAD_BEEFu32; pitch * dst_h];
            for py in 0..clip_h {
                let lx = (py * src_w) / dst_h;
                for px in 0..dst_w {
                    let ly = ((dst_w - 1 - px) * src_h) / dst_w;
                    expected[py * pitch + px] = src[ly * src_w + lx];
                }
            }
            let mut strip = Vec::new();
            let mut got = vec![0xDEAD_BEEFu32; pitch * dst_h];
            transpose_xrgb_rot90_cw_scaled_staged(
                &src,
                src_w,
                src_h,
                &mut strip,
                &mut got,
                pitch,
                dst_w,
                dst_h,
                clip_h,
            );
            assert_eq!(got, expected, "mismatch for {src_w}x{src_h} -> {dst_w}x{dst_h} (clip={clip_h})");
        }
    }
}
