/* 建木 Stage 3 — Main 4-Tab Views (Messages / Contacts / Discover / Me) */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  J.setView = function (name) {
    J.state.curView = name;
    document.getElementById("viewMain").className = name === "main" ? "view active" : "view";
    document.getElementById("viewChat").className = name === "chat" ? "view active" : "view";
    document.getElementById("viewChatInfo").className = name === "info" ? "view active" : "view";
    document.getElementById("viewChatMedia").className = name === "media" ? "view active" : "view";
  };

  J.renderTabIcons = function () {
    var ov = J.state.overview;
    var curTab = J.state.curTab;
    var unread = (ov && ov.unread_total) || 0;
    var badge = unread > 0 ? '<span class="tab-badge show">' + (unread > 99 ? "99+" : unread) + "</span>" : '<span class="tab-badge">0</span>';
    document.getElementById("icoTabMsgs").innerHTML = (curTab === "msgs"
      ? '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><path d="M4 6.5 C4 5.1 5.1 4 6.5 4 L17.5 4 C18.9 4 20 5.1 20 6.5 L20 14.5 C20 15.9 18.9 17 17.5 17 L10.2 17 L6 20.2 L6 17 C4.9 17 4 15.9 4 14.5 Z" fill="#07c160"/></svg>'
      : '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><path d="M4 6.5 C4 5.1 5.1 4 6.5 4 L17.5 4 C18.9 4 20 5.1 20 6.5 L20 14.5 C20 15.9 18.9 17 17.5 17 L10.2 17 L6 20.2 L6 17 C4.9 17 4 15.9 4 14.5 Z" stroke="#2c2c2e" stroke-width="1.7" stroke-linejoin="round"/></svg>') + badge;
    document.getElementById("icoTabContacts").innerHTML = curTab === "contacts"
      ? '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="9.5" cy="8" r="3.6" fill="#07c160"/><path d="M3 19.5 C3 15.8 5.9 13.8 9.5 13.8 C13.1 13.8 16 15.8 16 19.5 Z" fill="#07c160"/><path d="M16.5 8 L21 8 M16.5 11.5 L21 11.5 M16.5 15 L20 15" stroke="#07c160" stroke-width="2" stroke-linecap="round"/></svg>'
      : '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="9.5" cy="8" r="3.3" stroke="#2c2c2e" stroke-width="1.7"/><path d="M3.2 19.2 C3.2 15.9 6 14 9.5 14 C13 14 15.8 15.9 15.8 19.2" stroke="#2c2c2e" stroke-width="1.7" stroke-linecap="round"/><path d="M16.5 8.5 L21 8.5 M16.5 12 L21 12 M16.5 15.5 L20 15.5" stroke="#2c2c2e" stroke-width="1.7" stroke-linecap="round"/></svg>';
    document.getElementById("icoTabDiscover").innerHTML = curTab === "discover"
      ? '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.8" fill="#07c160"/><polygon points="15.8,8.2 13.6,13.6 8.2,15.8 10.4,10.4" fill="#FFFFFF"/></svg>'
      : '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.5" stroke="#2c2c2e" stroke-width="1.7"/><polygon points="15.5,8.5 13.4,13.4 8.5,15.5 10.6,10.6" stroke="#2c2c2e" stroke-width="1.6" stroke-linejoin="round"/></svg>';
    document.getElementById("icoTabMe").innerHTML = curTab === "me"
      ? '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="8" r="4" fill="#07c160"/><path d="M4.2 20 C4.2 16 7.7 13.8 12 13.8 C16.3 13.8 19.8 16 19.8 20 Z" fill="#07c160"/></svg>'
      : '<svg width="58" height="58" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="8" r="3.6" stroke="#2c2c2e" stroke-width="1.7"/><path d="M4.5 19.8 C4.5 16.2 7.8 14 12 14 C16.2 14 19.5 16.2 19.5 19.8" stroke="#2c2c2e" stroke-width="1.7" stroke-linecap="round"/></svg>';
  };

  J.renderMainHeader = function () {
    var ov = J.state.overview;
    var curTab = J.state.curTab;
    var unread = (ov && ov.unread_total) || 0;
    var navEl = document.getElementById("mainNav");
    var plusEl = document.getElementById("btnPlusMenu");
    var titleEl = document.getElementById("mainTitle");
    if (curTab === "me") {
      navEl.style.display = "none";
    } else {
      navEl.style.display = "flex";
      navEl.className = (curTab === "contacts") ? "nav no-border" : "nav";
      plusEl.style.display = (curTab === "msgs" || curTab === "contacts") ? "flex" : "none";
      if (curTab === "msgs") titleEl.textContent = unread > 0 ? ("建木 (" + unread + ")") : "建木";
      else if (curTab === "contacts") titleEl.textContent = "通讯录";
      else titleEl.textContent = "发现";
    }
    J.renderTabIcons();
  };

  J.setTab = function (tab) {
    J.state.curTab = tab;
    document.getElementById("tabMsgs").className = tab === "msgs" ? "tab-body active" : "tab-body";
    document.getElementById("tabContacts").className = tab === "contacts" ? "tab-body active" : "tab-body";
    document.getElementById("tabDiscover").className = tab === "discover" ? "tab-body active" : "tab-body";
    document.getElementById("tabMe").className = tab === "me" ? "tab-body active" : "tab-body";
    var btns = document.querySelectorAll("#tabbar .tab-btn");
    for (var i = 0; i < btns.length; i++) btns[i].className = btns[i].getAttribute("data-tab") === tab ? "tab-btn on" : "tab-btn";
    J.renderMainHeader();
    if (tab === "msgs") J.renderThreadList();
    else if (tab === "contacts") J.renderContacts();
    else if (tab === "discover") J.renderDiscover();
    else J.renderMe();
  };

  J.renderThreadList = function () {
    var ov = J.state.overview;
    if (!ov) return;
    J.renderMainHeader();
    var channels = J.getChannelsList();
    var totalBound = 0;
    for (var c = 0; c < channels.length; c++) totalBound += (channels[c].bound_count || 0);
    var dot = document.getElementById("statusDot");
    dot.className = totalBound > 0 ? "ss-dot" : "ss-dot off";
    document.getElementById("statusStripText").textContent = totalBound > 0
      ? ("全渠道在线 · 已连 " + totalBound + " 路 · 共支持 " + channels.length + " 渠道")
      : ("共支持 " + channels.length + " 个渠道 · 点此扫码连接");

    var threads = ov.threads || [];
    var parts = [];
    for (var i = 0; i < threads.length; i++) {
      var t = threads[i];
      var av = J.avatarSpec(t, 64);
      var cid = J.channelIdForThread(t);
      var ch = J.findChannelExact(cid);
      var badge = "";
      if (t.transport === "local_agent") {
        badge = '<span class="t-badge">AI</span>';
      } else if (J.isExternalChannel(t.transport)) {
        if (cid !== "weixin" && ch) {
          var shortTag = ch.id === "wecom" ? "企微" : (ch.short_name || ch.badge || cid);
          badge += '<span class="t-badge" style="background:' + J.esc(ch.color || "#576b95") + '">' + J.esc(shortTag) + "</span>";
        }
        if (!t.connected) badge += '<span class="t-badge warn">' + (t.expired ? "过期" : (ch && (ch.join_kind === "creator_reuse" || ch.join_kind === "android_app") ? "未登录" : "扫码")) + "</span>";
        else if (t.mode === "assistant") badge += '<span class="t-badge">主人AI</span>';
        else if (t.mode === "proxy") badge += '<span class="t-badge green">沙箱代聊</span>';
      } else if (t.transport === "agent_uri" && t.kind === "merchant") {
        badge = '<span class="t-badge" style="background:#d97706">商号</span>';
      } else if (t.transport === "agent_uri" && t.mode === "agent_proxy") {
        badge = '<span class="t-badge green">代聊</span>';
      }
      var unreadHtml = (t.unread && t.unread > 0) ? '<span class="unread-dot">' + (t.unread > 99 ? "99+" : t.unread) + "</span>" : "";
      parts.push(
        '<div class="t-row' + (t.pinned ? " pinned" : "") + '" data-tid="' + J.esc(t.id) + '">' +
          '<div class="t-av-wrap"><div class="t-av" style="background:' + av.bg + '">' + av.inner + "</div>" + unreadHtml + "</div>" +
          '<div class="t-main">' +
            '<div class="t-top"><div class="t-title-wrap"><div class="t-title">' + J.esc(t.title) + "</div>" + badge + '</div><div class="t-time">' + J.esc(J.fmtTime(t.last_ts, true)) + "</div></div>" +
            '<div class="t-prev">' + J.esc(J.stripMdPreview(t.preview || t.subtitle || "")) + "</div>" +
          "</div>" +
        "</div>"
      );
      if (i < threads.length - 1) parts.push('<div class="t-sep"></div>');
    }
    document.getElementById("threadList").innerHTML = parts.join("");
  };

  J.renderContacts = function () {
    var ov = J.state.overview;
    if (!ov) return;
    var box = document.getElementById("contactsBody");
    var wxList = ov.weixin_accounts || [];
    var wxAppContacts = ov.wechat_contacts || [];
    var peers = (ov.threads || []).filter(function (t) { return t.transport === "agent_uri" && t.kind !== "merchant"; });
    var merchants = (ov.threads || []).filter(function (t) { return t.transport === "agent_uri" && t.kind === "merchant"; });
    var html =
      '<div class="grp">' +
        '<div class="g-row" id="cInviteWx"><div class="g-ico" style="background:#f59e0b"><svg width="38" height="38" viewBox="0 0 24 24" fill="none"><circle cx="10" cy="8.5" r="3.4" fill="#FFFFFF"/><path d="M4 19 C4 15.8 6.7 14 10 14 C13.3 14 16 15.8 16 19 Z" fill="#FFFFFF"/><path d="M18.5 9.5 L18.5 14.5 M16 12 L21 12" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round"/></svg></div><div class="g-info"><div class="g-title">全渠道扫码加好友</div><div class="g-sub">微信 / 企微 / 飞书 / 钉钉 / 抖音 / 白泽号</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
        '<div class="g-sep"></div>' +
        '<div class="g-row" id="cScanAgent"><div class="g-ico" style="background:#07c160"><svg width="36" height="36" viewBox="0 0 24 24" fill="none"><path d="M4 8 L4 5 L8 5 M16 5 L20 5 L20 8 M20 16 L20 19 L16 19 M8 19 L4 19 L4 16 M5 12 L19 12" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round"/></svg></div><div class="g-info"><div class="g-title">扫一扫添加好友 / 商号</div><div class="g-sub">支持白泽号名片与商号一码双态</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
        '<div class="g-sep"></div>' +
        '<div class="g-row" id="cMyCard"><div class="g-ico" style="background:#2782d7"><svg width="36" height="36" viewBox="0 0 24 24" fill="none"><rect x="4" y="4" width="6" height="6" rx="1" stroke="#FFFFFF" stroke-width="2"/><rect x="14" y="4" width="6" height="6" rx="1" stroke="#FFFFFF" stroke-width="2"/><rect x="4" y="14" width="6" height="6" rx="1" stroke="#FFFFFF" stroke-width="2"/><rect x="14" y="14" width="6" height="6" rx="1" fill="#FFFFFF"/></svg></div><div class="g-info"><div class="g-title">我的白泽名片</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
      "</div>" +
      '<div class="grp-label" style="display:flex;align-items:center;justify-content:space-between"><span>本机微信好友（' + wxAppContacts.length + '）</span><span id="cSyncWechat" style="color:#07c160;font-weight:600;padding:4px 12px">同步好友 ↻</span></div><div class="grp">';
    if (wxAppContacts.length === 0) {
      html += '<div class="g-row" id="cSyncWechatEmpty"><div class="g-info"><div class="g-sub">暂未同步本机微信好友，点右上角「同步好友」读取通讯录</div></div></div>';
    } else {
      for (var wc = 0; wc < wxAppContacts.length; wc++) {
        var c = wxAppContacts[wc];
        html += '<div class="g-row" data-cwechat="' + J.esc(c.id || ("wechat:" + c.uid)) + '"><div class="g-ico" style="background:#07c160">' + J.esc((c.name || "微").slice(0, 1)) + '</div><div class="g-info"><div class="g-title">' + J.esc(c.name || c.uid) + '</div>' + (c.is_group ? '<div class="g-sub">微信群聊</div>' : "") + '</div><div class="g-right"><span>' + J.esc(J.modeLabel(c.mode || "direct")) + "</span>" + J.chevSvg() + "</div></div>";
        if (wc < wxAppContacts.length - 1) html += '<div class="g-sep"></div>';
      }
    }
    html += '</div><div class="grp-label">微信 iLink 联系人</div><div class="grp">';
    if (wxList.length === 0) {
      html += '<div class="g-row"><div class="g-info"><div class="g-sub">暂未接入微信，点上方扫码连接</div></div></div>';
    } else {
      for (var i = 0; i < wxList.length; i++) {
        var w = wxList[i];
        html += '<div class="g-row" data-cwx="' + J.esc(w.uid) + '"><div class="g-ico" style="background:' + (w.mode === "assistant" ? "#07c160" : J.colorFor(w.uid)) + '">' + J.esc((w.alias || "微").slice(0, 1)) + '</div><div class="g-info"><div class="g-title">' + J.esc(w.alias || "微信联系人") + '</div></div><div class="g-right"><span>' + J.esc(w.connected ? J.modeLabel(w.mode) : "已过期") + "</span>" + J.chevSvg() + "</div></div>";
        if (i < wxList.length - 1) html += '<div class="g-sep"></div>';
      }
    }
    html += '</div><div class="grp-label">商号（agent:// 服务）</div><div class="grp">';
    if (merchants.length === 0) {
      html += '<div class="g-row"><div class="g-info"><div class="g-sub">暂无接入商号，点上方「扫一扫」接入商号服务</div></div></div>';
    } else {
      for (var mc = 0; mc < merchants.length; mc++) {
        var mp = merchants[mc];
        html += '<div class="g-row" data-cpeer="' + J.esc(mp.id) + '"><div class="g-ico" style="background:#d97706">' + J.esc((mp.title || "商").slice(0, 1)) + '</div><div class="g-info"><div class="g-title">' + J.esc(mp.title) + "</div>" + (mp.tagline ? ('<div class="g-sub">' + J.esc(mp.tagline) + "</div>") : "") + '</div><div class="g-right"><span>' + (mp.has_app ? "商号 · 双态" : "商号") + "</span>" + J.chevSvg() + "</div></div>";
        if (mc < merchants.length - 1) html += '<div class="g-sep"></div>';
      }
    }
    html += '</div><div class="grp-label">agent:// 白泽好友</div><div class="grp">';
    if (peers.length === 0) {
      html += '<div class="g-row"><div class="g-info"><div class="g-sub">暂无白泽好友，点上方「扫一扫」添加</div></div></div>';
    } else {
      for (var j = 0; j < peers.length; j++) {
        var p = peers[j];
        html += '<div class="g-row" data-cpeer="' + J.esc(p.id) + '"><div class="g-ico" style="background:#5b6cf9">' + J.esc((p.title || "友").slice(0, 1)) + '</div><div class="g-info"><div class="g-title">' + J.esc(p.title) + '</div></div><div class="g-right"><span>' + J.esc(J.modeLabel(p.mode)) + "</span>" + J.chevSvg() + "</div></div>";
        if (j < peers.length - 1) html += '<div class="g-sep"></div>';
      }
    }
    html += "</div>";
    box.innerHTML = html;
    document.getElementById("cInviteWx").addEventListener("click", function () { J.openChannelCodeModal("weixin", true); });
    document.getElementById("cScanAgent").addEventListener("click", function () { if (window.baize && window.baize.scanQr) window.baize.scanQr(); });
    document.getElementById("cMyCard").addEventListener("click", function () { J.openChannelCodeModal("agent", false); });
    var wxRows = box.querySelectorAll("[data-cwx]");
    for (var k = 0; k < wxRows.length; k++) wxRows[k].addEventListener("click", function () { J.openThread("weixin:" + this.getAttribute("data-cwx")); });
    var wxAppRows = box.querySelectorAll("[data-cwechat]");
    for (var wa = 0; wa < wxAppRows.length; wa++) wxAppRows[wa].addEventListener("click", function () { J.openThread(this.getAttribute("data-cwechat")); });
    var syncWxBtn = document.getElementById("cSyncWechat");
    if (syncWxBtn) syncWxBtn.addEventListener("click", function () {
      if (!window.baize || !window.baize.jianmuWechatSyncContacts) return;
      var el = this;
      el.textContent = "同步中…";
      J.toast("后台静默读取微信好友中（不会抢屏）…");
      window.baize.jianmuWechatSyncContacts(30).then(function (res) {
        el.textContent = "同步好友 ↻";
        J.refreshOverview(function () {
          J.toast("已同步 " + ((res && res.count) || 0) + " 位本机微信好友/群");
        });
      }).catch(function (e) {
        el.textContent = "同步好友 ↻";
        J.toast("同步失败：" + e);
      });
    });
    var pRows = box.querySelectorAll("[data-cpeer]");
    for (var m = 0; m < pRows.length; m++) pRows[m].addEventListener("click", function () { J.openThread(this.getAttribute("data-cpeer")); });
  };

  J.renderDiscover = function () {
    var ov = J.state.overview;
    if (!ov) return;
    var counts = ov.counts || {};
    document.getElementById("discoverBody").innerHTML =
      '<div class="grp">' +
        '<div class="g-row" id="dPhotos"><div class="g-ico-sm"><svg width="52" height="52" viewBox="0 0 48 48" fill="none"><rect x="6" y="10" width="36" height="28" rx="6" stroke="#2782d7" stroke-width="3"/><circle cx="17" cy="20" r="3.5" fill="#f59e0b"/><path d="M9 34 L20 24 L29 31 L34 26 L40 34" stroke="#07c160" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg></div><div class="g-info"><div class="g-title">相册</div></div><div class="g-right"><span>' + (counts.photos || 0) + " 张</span>" + J.chevSvg() + "</div></div>" +
        '<div class="g-sep sm"></div>' +
        '<div class="g-row" id="dFiles"><div class="g-ico-sm"><svg width="52" height="52" viewBox="0 0 48 48" fill="none"><path d="M8 14 L20 14 L24 19 L40 19 L40 37 L8 37 Z" stroke="#f59e0b" stroke-width="3" stroke-linejoin="round"/></svg></div><div class="g-info"><div class="g-title">文件</div></div><div class="g-right"><span>' + (counts.files || 0) + " 份</span>" + J.chevSvg() + "</div></div>" +
      '</div><div class="grp-spacer"></div><div class="grp">' +
        '<div class="g-row" id="dScan"><div class="g-ico-sm"><svg width="52" height="52" viewBox="0 0 24 24" fill="none"><path d="M4 8 L4 5 L8 5 M16 5 L20 5 L20 8 M20 16 L20 19 L16 19 M8 19 L4 19 L4 16 M5 12 L19 12" stroke="#2782d7" stroke-width="2" stroke-linecap="round"/></svg></div><div class="g-info"><div class="g-title">扫一扫</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
        '<div class="g-sep sm"></div>' +
        '<div class="g-row" id="dCamera"><div class="g-ico-sm"><svg width="52" height="52" viewBox="0 0 48 48" fill="none"><rect x="6" y="14" width="36" height="24" rx="6" stroke="#fa5151" stroke-width="3"/><circle cx="24" cy="26" r="6.8" stroke="#fa5151" stroke-width="3"/><path d="M16 14 L19 9 L29 9 L32 14" stroke="#fa5151" stroke-width="2.8" stroke-linejoin="round"/></svg></div><div class="g-info"><div class="g-title">拍摄</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
      '</div><div class="grp-spacer"></div><div class="grp">' +
        '<div class="g-row" id="dMiniApps"><div class="g-ico-sm"><svg width="52" height="52" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="9" stroke="#6366f1" stroke-width="1.8"/><path d="M9.5 14.5 C8 14.5 7.5 12.2 9.2 11.2 C10.8 10.2 13.2 13.8 14.8 12.8 C16.5 11.8 16 9.5 14.5 9.5" stroke="#6366f1" stroke-width="1.9" stroke-linecap="round"/></svg></div><div class="g-info"><div class="g-title">返回桌面</div></div><div class="g-right">' + J.chevSvg() + "</div></div>" +
      "</div>";
    document.getElementById("dPhotos").addEventListener("click", function () { if (window.baize) window.baize.openApp("photos", "相册"); });
    document.getElementById("dFiles").addEventListener("click", function () { if (window.baize) window.baize.openApp("files", "文件"); });
    document.getElementById("dScan").addEventListener("click", function () { if (window.baize && window.baize.scanQr) window.baize.scanQr(); });
    document.getElementById("dCamera").addEventListener("click", function () { if (window.baize) window.baize.openApp("camera", "相机"); });
    document.getElementById("dMiniApps").addEventListener("click", function () { if (window.baize && window.baize.close) window.baize.close(); });
  };

  J.renderMe = function () {
    var ov = J.state.overview;
    if (!ov) return;
    var card = ov.my_card || {};
    var counts = ov.counts || {};
    var snd = ov.notify_sound !== false;
    var autoReply = ov.auto_reply !== false;
    var channels = J.getChannelsList();
    var totalPeers = 0;
    for (var ci = 0; ci < channels.length; ci++) totalPeers += (channels[ci].bound_count || 0);

    var chanRows = [];
    for (var i = 0; i < channels.length; i++) {
      var ch = channels[i];
      if (i > 0) chanRows.push('<div class="g-sep sm"></div>');
      var cnt = ch.bound_count || 0;
      var chipLabel = (ch.join_kind === "creator_reuse" || ch.join_kind === "android_app") ? "状态" : "亮码";
      var statusTxt = cnt > 0
        ? ("已连入 " + cnt + " 路 · 默认" + (ch.id === "wechat" ? "本人直聊" : (autoReply ? "白泽代聊" : "本人直聊")))
        : ((ch.join_kind === "creator_reuse" ? "复用抖音助手" : (ch.join_kind === "android_app" ? "本机原生微信(模式A)" : "扫码接入")) + " · 默认" + (ch.id === "wechat" ? "本人直聊" : (autoReply ? "白泽代聊" : "本人直聊")));
      chanRows.push(
        '<div class="g-row" data-chan-mgr="' + J.esc(ch.id) + '">' +
          '<div class="g-ico-sm">' + J.channelIconSvg(ch) + "</div>" +
          '<div class="g-info"><div class="g-title">' + J.esc(ch.name) + '</div><div class="g-sub">' + J.esc(statusTxt) + "</div></div>" +
          '<div class="chan-qr-chip" data-chan-qr="' + J.esc(ch.id) + '" style="color:' + J.esc(ch.color || "#07c160") + '">' + chipLabel + "</div>" +
          '<div class="g-right">' + J.chevSvg() + "</div>" +
        "</div>"
      );
    }

    var box = document.getElementById("meBody");
    box.innerHTML =
      '<div class="me-head" id="meCardRow">' +
        '<div class="me-av">' + J.baizeEmblemSvg(104) + "</div>" +
        '<div class="me-meta">' +
          '<div class="me-name">' + J.esc(card.nickname || "小白泽") + "</div>" +
          '<div class="me-id">' + J.esc(card.uri ? card.uri.replace("agent://", "") : "未配置固定 IP / 中继（可在设置中配置）") + "</div>" +
          '<div class="me-pills"><span class="me-pill">支持 ' + channels.length + " 渠道 · 已连 " + totalPeers + " 路</span></div>" +
        "</div>" +
        '<div class="me-qr-go">' +
          '<svg width="44" height="44" viewBox="0 0 24 24" fill="none"><rect x="3" y="3" width="7" height="7" rx="1.2" stroke="#07c160" stroke-width="2"/><rect x="14" y="3" width="7" height="7" rx="1.2" stroke="#07c160" stroke-width="2"/><rect x="3" y="14" width="7" height="7" rx="1.2" stroke="#07c160" stroke-width="2"/><rect x="14" y="14" width="7" height="7" rx="1.2" fill="#07c160"/></svg>' +
          J.chevSvg() +
        "</div>" +
      "</div>" +
      '<div class="grp-label">全渠道接入码（共支持 ' + channels.length + " 个渠道）</div>" +
      '<div class="grp">' + chanRows.join("") + "</div>" +
      '<div class="grp-spacer"></div>' +
      '<div class="grp">' +
        '<div class="g-row" id="meToggleDefaultProxy">' +
          '<div class="g-ico-sm"><svg width="50" height="50" viewBox="0 0 24 24" fill="none"><path d="M12 3 L19 6 V11.5 C19 16 15.8 19.6 12 21 C8.2 19.6 5 16 5 11.5 V6 L12 3 Z" stroke="#07c160" stroke-width="1.9" stroke-linejoin="round"/><path d="M9 12 L11.2 14.2 L15.5 9.8" stroke="#07c160" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></div>' +
          '<div class="g-info"><div class="g-title">新好友默认白泽代聊</div><div class="g-sub">扫码加入默认白泽代聊，随时可切本人直聊</div></div>' +
          '<div class="wx-switch' + (autoReply ? " on" : "") + '"><div class="wx-knob"></div></div>' +
        "</div>" +
        '<div class="g-sep sm"></div>' +
        '<div class="g-row" id="meToggleSnd">' +
          '<div class="g-ico-sm"><svg width="50" height="50" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="3.2" stroke="#2782d7" stroke-width="1.9"/><path d="M12 3.5 L12 6 M12 18 L12 20.5 M3.5 12 L6 12 M18 12 L20.5 12 M6 6 L7.8 7.8 M16.2 16.2 L18 18 M18 6 L16.2 7.8 M7.8 16.2 L6 18" stroke="#2782d7" stroke-width="1.9" stroke-linecap="round"/></svg></div>' +
          '<div class="g-info"><div class="g-title">新消息提示音</div></div>' +
          '<div class="wx-switch' + (snd ? " on" : "") + '"><div class="wx-knob"></div></div>' +
        "</div>" +
      "</div>" +
      '<div class="grp-spacer"></div>' +
      '<div class="grp">' +
        '<div class="g-row" id="mePhotos"><div class="g-ico-sm"><svg width="50" height="50" viewBox="0 0 48 48" fill="none"><rect x="6" y="10" width="36" height="28" rx="6" stroke="#2782d7" stroke-width="3"/><circle cx="17" cy="20" r="3.4" fill="#2782d7"/><path d="M9 34 L20 24 L29 31 L34 26 L40 34" stroke="#2782d7" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg></div><div class="g-info"><div class="g-title">相册</div></div><div class="g-right"><span>' + (counts.photos || 0) + " 张</span>" + J.chevSvg() + "</div></div>" +
        '<div class="g-sep sm"></div>' +
        '<div class="g-row" id="meFiles"><div class="g-ico-sm"><svg width="50" height="50" viewBox="0 0 48 48" fill="none"><path d="M8 14 L20 14 L24 19 L40 19 L40 37 L8 37 Z" stroke="#f59e0b" stroke-width="3" stroke-linejoin="round"/></svg></div><div class="g-info"><div class="g-title">文件</div></div><div class="g-right"><span>' + (counts.files || 0) + " 份</span>" + J.chevSvg() + "</div></div>" +
      "</div>";

    document.getElementById("meCardRow").addEventListener("click", function () { J.openChannelCodeModal(channels[0].id, true); });
    var qrChips = box.querySelectorAll("[data-chan-qr]");
    for (var qi = 0; qi < qrChips.length; qi++) {
      qrChips[qi].addEventListener("click", function (e) {
        if (e && e.stopPropagation) e.stopPropagation();
        J.openChannelCodeModal(this.getAttribute("data-chan-qr") || "weixin", true);
      });
    }
    var mgrRows = box.querySelectorAll("[data-chan-mgr]");
    for (var mi = 0; mi < mgrRows.length; mi++) {
      mgrRows[mi].addEventListener("click", function () {
        J.openChannelMgrModal(this.getAttribute("data-chan-mgr") || "weixin");
      });
    }
    document.getElementById("meToggleDefaultProxy").addEventListener("click", function () {
      var nextVal = !autoReply;
      window.baize.jianmuSetAutoReply(nextVal).then(function () {
        J.toast(nextVal ? "新好友默认白泽代聊" : "新好友默认本人直聊");
        J.refreshOverview();
      }).catch(function (e) { J.toast("设置失败：" + e); });
    });
    document.getElementById("meToggleSnd").addEventListener("click", function () {
      window.baize.jianmuSetProfile(undefined, !snd).then(function () {
        J.toast(!snd ? "已开启提示音" : "已切为静音");
        J.refreshOverview();
      }).catch(function () {});
    });
    document.getElementById("mePhotos").addEventListener("click", function () { if (window.baize) window.baize.openApp("photos", "相册"); });
    document.getElementById("meFiles").addEventListener("click", function () { if (window.baize) window.baize.openApp("files", "文件"); });
  };
})();
