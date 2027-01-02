/* 建木 Stage 3 — Capability-Driven Channel & Thread Descriptors */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});
  var WX_COLORS = ["#07c160", "#2782d7", "#f59e0b", "#0ea5e9", "#6366f1", "#ef4444"];

  J.currentThread = function () {
    var ov = J.state.overview;
    if (!ov) return null;
    if (Array.isArray(ov.threads)) {
      for (var i = 0; i < ov.threads.length; i++) {
        if (ov.threads[i].id === J.state.activeThreadId) return ov.threads[i];
      }
    }
    if (J.state.activeThreadId && String(J.state.activeThreadId).indexOf("wechat:") === 0 && Array.isArray(ov.wechat_contacts)) {
      var targetUid = String(J.state.activeThreadId).slice("wechat:".length);
      for (var j = 0; j < ov.wechat_contacts.length; j++) {
        var c = ov.wechat_contacts[j];
        if (c && c.uid === targetUid) {
          var ch = J.findChannelExact("wechat");
          return {
            id: c.id || ("wechat:" + c.uid),
            channel_id: "wechat",
            title: c.name || c.uid,
            subtitle: c.is_group ? "微信群 · 本人直聊" : "微信 · 本人直聊",
            transport: "wechat_app",
            peer_uri: "wechat://" + (c.name || c.uid),
            uid: c.uid,
            is_group: !!c.is_group,
            mode: c.mode || "direct",
            connected: c.connected !== false,
            capabilities: (ch && ch.capabilities) || {
              can_send_text: true, can_send_image: false, can_send_video: false, can_send_file: false,
              supports_auto_reply: true, supports_owner_assistant: false, supports_qr_login: false,
              delivery_mode: "android_wechat"
            }
          };
        }
      }
    }
    return null;
  };

  J.modeLabel = function (m) {
    if (m === "assistant") return "个人助手";
    if (m === "proxy" || m === "agent_proxy") return "白泽代聊·沙箱";
    return "本人直聊";
  };

  J.getChannelsList = function () {
    var ov = J.state.overview;
    if (ov && Array.isArray(ov.channels) && ov.channels.length > 0) return ov.channels;
    var autoOn = !ov || ov.auto_reply !== false;
    return [
      {
        id: "weixin", name: "微信 (iLink)", short_name: "微信 iLink", badge: "iLink", color: "#07c160",
        join_kind: "qr_login", default_mode: autoOn ? "proxy" : "direct", bound_count: 0, peers: [],
        hint: "对方用微信扫一扫即可连入建木；默认白泽代聊，随时可切本人直聊",
        capabilities: { can_send_text: true, can_send_image: true, can_send_video: true, can_send_file: true, supports_auto_reply: true, supports_owner_assistant: true, supports_qr_login: true, delivery_mode: "ilink" }
      },
      {
        id: "agent", name: "白泽互联 (agent://)", short_name: "白泽号", badge: "agent://", color: "#2782d7",
        join_kind: "static_qr", default_mode: autoOn ? "proxy" : "direct", bound_count: 0, peers: [],
        hint: "用另一台白泽手机扫一扫即可互加好友，默认白泽代聊",
        capabilities: { can_send_text: true, can_send_image: true, can_send_video: true, can_send_file: true, supports_auto_reply: true, supports_owner_assistant: false, supports_qr_login: false, delivery_mode: "acp" }
      }
    ];
  };

  J.findChannel = function (cid) {
    var list = J.getChannelsList();
    for (var i = 0; i < list.length; i++) if (list[i].id === cid) return list[i];
    return list[0];
  };

  J.findChannelExact = function (cid) {
    var list = J.getChannelsList();
    for (var i = 0; i < list.length; i++) if (list[i].id === cid) return list[i];
    return null;
  };

  J.channelIdForThread = function (t) {
    if (!t) return "weixin";
    if (t.channel_id) return t.channel_id;
    if (t.transport === "weixin_ilink") return "weixin";
    if (t.transport === "wechat_app") return "wechat";
    if (t.transport === "douyin_dm") return "douyin";
    if (t.transport === "agent_uri") return "agent";
    return t.transport || "weixin";
  };

  J.isExternalChannel = function (tr) {
    return tr !== "local_agent" && tr !== "agent_uri" && !!tr;
  };

  J.threadCaps = function (t) {
    if (t && t.capabilities && typeof t.capabilities === "object") return t.capabilities;
    if (!t || t.transport === "local_agent") {
      return { can_send_text: true, can_send_image: true, can_send_video: true, can_send_file: true, supports_auto_reply: false, supports_owner_assistant: true, supports_qr_login: false, delivery_mode: "local" };
    }
    var ch = J.findChannelExact(J.channelIdForThread(t));
    if (ch && ch.capabilities) return ch.capabilities;
    var isWx = t.transport === "weixin_ilink" || t.transport === "agent_uri";
    return {
      can_send_text: true,
      can_send_image: isWx,
      can_send_video: isWx,
      can_send_file: isWx,
      supports_auto_reply: true,
      supports_owner_assistant: t.transport === "weixin_ilink",
      supports_qr_login: t.transport !== "douyin_dm" && t.transport !== "douyin" && t.transport !== "wechat_app" && t.transport !== "wechat" && t.transport !== "agent_uri",
      delivery_mode: "direct_ws"
    };
  };

  J.colorFor = function (key) {
    var s = String(key || ""), h = 0;
    for (var i = 0; i < s.length; i++) h = ((h << 5) - h + s.charCodeAt(i)) | 0;
    return WX_COLORS[Math.abs(h) % WX_COLORS.length];
  };

  J.baizeEmblemSvg = function (sz) {
    return '<svg width="' + sz + '" height="' + sz + '" viewBox="0 0 64 64" fill="none">' +
      '<path d="M32 52 L32 16 M32 34 L18 22 M32 28 L46 18 M20 52 L44 52" stroke="#38BDF8" stroke-width="4.5" stroke-linecap="round"/>' +
      '<circle cx="32" cy="14" r="5.5" fill="#FBBF24"/>' +
      '<circle cx="17" cy="20" r="4" fill="#34D399"/>' +
      '<circle cx="47" cy="17" r="4" fill="#60A5FA"/></svg>';
  };

  J.chevSvg = function () {
    return '<svg width="34" height="34" viewBox="0 0 24 24" fill="none"><path d="M9 5 L16 12 L9 19" stroke="#c7c7cc" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  };

  J.avatarSpec = function (t, iconSz) {
    var sz = iconSz || 76;
    if (!t || t.transport === "local_agent") {
      return { bg: "linear-gradient(145deg,#172b4d,#0b1628)", inner: J.baizeEmblemSvg(sz) };
    }
    var cid = J.channelIdForThread(t);
    if (cid === "weixin") {
      return { bg: t.mode === "assistant" ? "#07c160" : J.colorFor(t.uid || t.title), inner: J.esc((t.title || "微").slice(0, 1)) };
    }
    if (cid === "agent") {
      return { bg: t.kind === "merchant" ? "#d97706" : "#5b6cf9", inner: J.esc((t.title || (t.kind === "merchant" ? "商" : "友")).slice(0, 1)) };
    }
    var ch = J.findChannelExact(cid);
    return { bg: (ch && ch.color) || J.colorFor(t.uid || t.title), inner: J.esc((t.title || (ch && ch.short_name) || "友").slice(0, 1)) };
  };

  J.myAvatarSpec = function () {
    var ov = J.state.overview;
    var nick = (ov && ov.my_card && ov.my_card.nickname) || "我";
    return { bg: "linear-gradient(145deg,#3b5998,#274073)", inner: J.esc(nick.slice(0, 1) || "我") };
  };

  J.channelIconSvg = function (ch) {
    var col = (ch && ch.color) || "#07c160";
    if (ch && (ch.id === "weixin" || ch.id === "wechat")) {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><path d="M9.5 4.5 C5.4 4.5 2.2 7.2 2.2 10.6 C2.2 12.4 3.1 14 4.6 15.1 L4 17.5 L6.8 16.2 C7.6 16.5 8.5 16.6 9.5 16.6 C13.6 16.6 16.8 13.9 16.8 10.6 C16.8 7.2 13.6 4.5 9.5 4.5 Z" stroke="' + col + '" stroke-width="1.9" stroke-linejoin="round"/><circle cx="7.2" cy="9.8" r="1.1" fill="' + col + '"/><circle cx="11.8" cy="9.8" r="1.1" fill="' + col + '"/></svg>';
    }
    if (ch && ch.id === "wecom") {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4.5" width="17" height="14" rx="4" stroke="' + col + '" stroke-width="1.9"/><path d="M8 10.5 H16 M8 14 H13" stroke="' + col + '" stroke-width="1.9" stroke-linecap="round"/><circle cx="17.5" cy="18.5" r="2.2" fill="' + col + '"/></svg>';
    }
    if (ch && ch.id === "feishu") {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><path d="M4 17 L12 4 L20 11 L13 13 L11 20 Z" stroke="' + col + '" stroke-width="1.9" stroke-linejoin="round"/></svg>';
    }
    if (ch && ch.id === "dingtalk") {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><path d="M5 7 L19 5 L15 12 L19 13 L10 20 L11.5 13.5 L6.5 12 Z" stroke="' + col + '" stroke-width="1.9" stroke-linejoin="round"/></svg>';
    }
    if (ch && ch.id === "douyin") {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><path d="M14 4 V14.5 C14 16.9 12.1 18.8 9.8 18.8 C7.5 18.8 5.8 17 5.8 14.8 C5.8 12.6 7.5 11 9.8 11 C10.3 11 10.8 11.1 11.2 11.3 M14 4 C14.6 6.4 16.5 8 19 8.2" stroke="' + col + '" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    }
    if (ch && ch.id === "agent") {
      return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.8" stroke="' + col + '" stroke-width="1.9"/><path d="M8 12 L11 15 L16.5 9" stroke="' + col + '" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    }
    return '<svg width="52" height="52" viewBox="0 0 24 24" fill="none"><rect x="4" y="4" width="16" height="16" rx="4" stroke="' + col + '" stroke-width="1.9"/><path d="M8 12 L16 12 M12 8 L12 16" stroke="' + col + '" stroke-width="1.9" stroke-linecap="round"/></svg>';
  };
})();
