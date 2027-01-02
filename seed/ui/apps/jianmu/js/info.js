/* 建木 Stage 3 — Capability-Driven Chat Info & Per-Chat Media Browser */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  J.openChatInfoPage = function () {
    var t = J.currentThread();
    if (!t) return;
    J.state.removeArmed = false;
    J.state.clearArmed = false;
    var av = J.avatarSpec(t, 60);
    var caps = J.threadCaps(t);
    var body = document.getElementById("chatInfoBody");
    var html =
      '<div class="ci-member-strip"><div class="t-av" style="width:100px;height:100px;background:' + av.bg + '">' + av.inner + "</div>" +
      '<div class="g-info"><div class="g-title" style="font-size:34px;font-weight:600">' + J.esc(t.title) + '</div><div class="g-sub">' + J.esc(t.peer_uri || "local://baize") + "</div></div></div>" +
      '<div class="grp-spacer"></div><div class="grp"><div class="g-row" id="ciOpenMedia"><div class="g-info"><div class="g-title">查找聊天图片与文件</div><div class="g-sub">按本会话独立归档的图片与文档</div></div><div class="g-right">' + J.chevSvg() + "</div></div></div>";

    if (J.isExternalChannel(t.transport) && t.uid) {
      var curMode = t.mode || "proxy";
      var cidPreview = J.channelIdForThread(t);
      var chMeta = J.findChannelExact(cidPreview);
      var isOwner = !!(caps.supports_owner_assistant && t.is_owner);
      var tierDesc = isOwner
        ? "机主本人微信 · 已绑定主号，允许开启个人助手（全权限）"
        : "外部联系人 · 内核级硬隔离（零本机工具、零私有记忆、禁止发本地文件）";
      html +=
        '<div class="grp-label">安全权限级别</div><div class="grp"><div class="g-row"><div class="g-info"><div class="g-title">' + (isOwner ? "机主主号" : "外部沙箱隔离") + '</div><div class="g-sub">' + J.esc(tierDesc) + "</div></div></div></div>" +
        '<div class="grp-label">备注名</div><div class="grp"><div class="g-row"><div class="ci-edit-row"><input id="ciAliasInput" class="ci-input" type="text" placeholder="设置备注名" value="' + J.esc(t.title || "") + '" /><div class="ci-save-btn" id="ciSaveAlias">保存</div></div></div></div>' +
        '<div class="grp-label">会话模式</div><div class="grp">' +
          '<div class="g-row" data-cimode="direct"><div class="g-info"><div class="g-title">本人直聊</div><div class="g-sub">由你亲自沟通，白泽不自动回复也不执行任何操作</div></div><div class="check-mark">' + (curMode === "direct" ? "✓" : "") + '</div></div><div class="g-sep plain"></div>' +
          '<div class="g-row" data-cimode="proxy"><div class="g-info"><div class="g-title">白泽代聊（零工具沙箱）</div><div class="g-sub">隔离沙箱礼貌代回并转达，绝不读取本机隐私或执行命令</div></div><div class="check-mark">' + (curMode === "proxy" ? "✓" : "") + "</div></div>" +
          (isOwner
            ? '<div class="g-sep plain"></div><div class="g-row" data-cimode="assistant"><div class="g-info"><div class="g-title">个人助手（主人全权限）</div><div class="g-sub">仅机主本人微信可用，自动调用白泽本机全能力</div></div><div class="check-mark">' + (curMode === "assistant" ? "✓" : "") + "</div></div>"
            : "") +
        "</div>";
      if (caps.supports_owner_assistant) {
        html += '<div class="grp-spacer"></div><div class="grp"><div class="g-row" id="ciToggleOwner"><div class="g-info"><div class="g-title">' + (isOwner ? "取消主号权限绑定" : "设为主人本人微信") + '</div><div class="g-sub">' + (isOwner ? "取消后该微信号将降级为普通联系人" : "仅本机主本人微信号应开启，切勿授予他人") + '</div></div><div class="g-right">' + J.chevSvg() + "</div></div></div>";
      }
      var rescanTitle = (chMeta && chMeta.join_kind === "creator_reuse") ? "查看通道登录态" : "重扫续期 / 新增接入";
      var rescanSub = (chMeta && chMeta.join_kind === "creator_reuse") ? "复用抖音助手创作者登录态，点此查看或跳转登录" : "令牌到期或新增渠道账号时重新扫码";
      html += '<div class="grp-spacer"></div><div class="grp"><div class="g-row" id="ciRescan"><div class="g-info"><div class="g-title">' + rescanTitle + '</div><div class="g-sub">' + rescanSub + '</div></div><div class="g-right">' + J.chevSvg() + "</div></div></div>";
    } else if (t.transport === "agent_uri" && t.peer_id && t.kind === "merchant") {
      html +=
        '<div class="grp-label">商号安全边界</div><div class="grp"><div class="g-row"><div class="g-info"><div class="g-title">单向最小授权商号</div><div class="g-sub">商号无法读取你的本地记忆、短信与照片；高危下单与隐私授权必须由你在本机卡片上亲自点击确认</div></div></div></div>';
      if (t.app_id) {
        html += '<div class="grp-spacer"></div><div class="grp"><div class="g-row" id="ciOpenMerchantApp"><div class="g-info"><div class="g-title">打开配套桌面应用</div><div class="g-sub">已固定到桌面（一码双态：图形货架 + 建木对话互通）</div></div><div class="g-right">' + J.chevSvg() + "</div></div></div>";
      } else if (t.app_manifest_url) {
        html += '<div class="grp-spacer"></div><div class="grp"><div class="g-row" id="ciInstallMerchantApp"><div class="g-info"><div class="g-title">固定为桌面应用</div><div class="g-sub">下载并校验商号配套 baize.app.v1 应用包到主屏</div></div><div class="g-right">' + J.chevSvg() + "</div></div></div>";
      }
    } else if (t.transport === "agent_uri" && t.peer_id) {
      var pMode = t.mode || "agent_proxy";
      html +=
        '<div class="grp-label">会话模式</div><div class="grp">' +
          '<div class="g-row" data-peermode="agent_proxy"><div class="g-info"><div class="g-title">白泽代聊（默认）</div><div class="g-sub">对方消息默认由白泽安全代为接待回复</div></div><div class="check-mark">' + (pMode === "agent_proxy" ? "✓" : "") + '</div></div><div class="g-sep plain"></div>' +
          '<div class="g-row" data-peermode="direct"><div class="g-info"><div class="g-title">本人直聊</div><div class="g-sub">由你亲自和对方沟通，白泽不自动插嘴</div></div><div class="check-mark">' + (pMode === "direct" ? "✓" : "") + "</div></div>" +
        "</div>";
    }

    html += '<div class="grp-spacer"></div><div class="grp"><div class="g-action-red" id="ciClearChat">清空聊天记录</div></div>';
    if (J.isExternalChannel(t.transport) && t.uid) html += '<div class="grp-spacer"></div><div class="grp"><div class="g-action-red" id="ciRemoveWx">移除该联系人</div></div>';
    else if (t.transport === "agent_uri" && t.peer_id) html += '<div class="grp-spacer"></div><div class="grp"><div class="g-action-red" id="ciRemovePeer">移除白泽好友</div></div>';

    body.innerHTML = html;
    J.setView("info");
    document.getElementById("ciOpenMedia").addEventListener("click", function () { J.openChatMediaPage(t.id, "info"); });

    if (J.isExternalChannel(t.transport) && t.uid) {
      var uid = t.uid, cidAct = J.channelIdForThread(t), curModeVal = t.mode || "proxy";
      document.getElementById("ciSaveAlias").addEventListener("click", function () {
        var inp = document.getElementById("ciAliasInput"), alias = (inp.value || "").trim();
        try { inp.blur(); } catch (e) {}
        window.baize.jianmuSetContact(uid, alias, curModeVal, "", cidAct).then(function () {
          J.toast("备注名已更新");
          J.refreshOverview(J.openChatInfoPage);
        }).catch(function (e) { J.toast("保存失败：" + e); });
      });
      var mRows = body.querySelectorAll("[data-cimode]");
      for (var mi = 0; mi < mRows.length; mi++) {
        mRows[mi].addEventListener("click", function () {
          var nextMode = this.getAttribute("data-cimode") || "proxy";
          var alias = (document.getElementById("ciAliasInput").value || t.title || "").trim();
          window.baize.jianmuSetContact(uid, alias, nextMode, "", cidAct).then(function () {
            J.toast("已切换为「" + J.modeLabel(nextMode) + "」");
            J.refreshOverview(J.openChatInfoPage);
          }).catch(function (e) { J.toast("切换失败：" + e); });
        });
      }
      var ownerBtn = document.getElementById("ciToggleOwner");
      if (ownerBtn) {
        var ownerArmed = false;
        ownerBtn.addEventListener("click", function () {
          var isCurOwner = !!t.is_owner;
          if (!ownerArmed) {
            ownerArmed = true;
            J.toast(isCurOwner ? "再次点击确认：取消主号权限" : "再次点击确认：仅授予机主本人微信全权限");
            return;
          }
          var nextOwner = isCurOwner ? "" : uid;
          if (window.baize && window.baize.jianmuSetOwnerWeixin) {
            window.baize.jianmuSetOwnerWeixin(nextOwner).then(function () {
              J.toast(nextOwner ? "已绑定为主人微信" : "已取消主号权限");
              J.refreshOverview(J.openChatInfoPage);
            }).catch(function (e) { J.toast("操作失败：" + e); });
          }
        });
      }
      document.getElementById("ciRescan").addEventListener("click", function () { J.openChannelCodeModal(cidAct, true); });
      document.getElementById("ciRemoveWx").addEventListener("click", function () {
        if (!J.state.removeArmed) { J.state.removeArmed = true; this.textContent = "再次点击确认移除"; return; }
        window.baize.jianmuRemoveContact(uid, cidAct).then(function () {
          J.toast("已移除联系人");
          J.state.activeThreadId = null;
          J.setView("main");
          J.refreshOverview();
        }).catch(function (e) { J.toast("移除失败：" + e); });
      });
    } else if (t.transport === "agent_uri" && t.peer_id) {
      var pid = t.peer_id;
      var openAppBtn = document.getElementById("ciOpenMerchantApp");
      if (openAppBtn && t.app_id) {
        openAppBtn.addEventListener("click", function () {
          if (window.baize && window.baize.openApp) window.baize.openApp(t.app_id, t.title || "商号应用");
        });
      }
      var instBtn = document.getElementById("ciInstallMerchantApp");
      if (instBtn && t.app_manifest_url) {
        instBtn.addEventListener("click", function () {
          J.toast("正在校验并安装商号桌面应用…");
          if (window.baize && window.baize.jianmuInstallMerchantApp) {
            window.baize.jianmuInstallMerchantApp(pid).then(function (r) {
              J.toast("已固定到桌面：" + ((r && r.title) || t.title));
              J.refreshOverview(J.openChatInfoPage);
            }).catch(function (e) { J.toast("安装失败：" + e); });
          }
        });
      }
      var pmRows = body.querySelectorAll("[data-peermode]");
      for (var pmi = 0; pmi < pmRows.length; pmi++) {
        pmRows[pmi].addEventListener("click", function () {
          var nextMode = this.getAttribute("data-peermode") || "agent_proxy";
          window.baize.jianmuSetPeerMode(pid, nextMode).then(function () {
            J.toast("已切换为「" + J.modeLabel(nextMode) + "」");
            J.refreshOverview(J.openChatInfoPage);
          }).catch(function (e) { J.toast("切换失败：" + e); });
        });
      }
      document.getElementById("ciRemovePeer").addEventListener("click", function () {
        if (!J.state.removeArmed) { J.state.removeArmed = true; this.textContent = "再次点击确认移除"; return; }
        window.baize.jianmuDeletePeer(pid).then(function () {
          J.toast("已移除好友");
          J.state.activeThreadId = null;
          J.setView("main");
          J.refreshOverview();
        }).catch(function (e) { J.toast("移除失败：" + e); });
      });
    }

    document.getElementById("ciClearChat").addEventListener("click", function () {
      if (!J.state.clearArmed) {
        J.state.clearArmed = true;
        this.textContent = "再次点击确认清空";
        J.toast("仅清本会话记录，系统相册/文件保留");
        return;
      }
      window.baize.jianmuClearChat(t.id).then(function () {
        J.toast("已清空聊天记录");
        J.state.lastMsgRenderKey = "";
        J.state.messages = [];
        J.setView("chat");
        J.refreshOverview();
        J.loadMessages(true);
      }).catch(function (e) { J.toast("清空失败：" + e); });
    });
  };

  J.renderChatMediaPage = function () {
    var st = J.state;
    var body = document.getElementById("cmBody");
    var imgs = st.chatMediaItems.filter(function (x) { return x.kind === "image" || x.kind === "video"; });
    var files = st.chatMediaItems.filter(function (x) { return x.kind !== "image" && x.kind !== "video"; });
    document.getElementById("tabCmImages").textContent = "图片与视频（" + imgs.length + "）";
    document.getElementById("tabCmFiles").textContent = "文件（" + files.length + "）";
    document.getElementById("tabCmImages").className = st.chatMediaTab === "image" ? "seg-tab on" : "seg-tab";
    document.getElementById("tabCmFiles").className = st.chatMediaTab === "file" ? "seg-tab on" : "seg-tab";
    body.innerHTML = "";
    if (st.chatMediaTab === "image") {
      if (imgs.length === 0) {
        body.innerHTML = '<div style="padding:120px 40px;text-align:center;color:#9b9b9b;font-size:28px">本会话暂无图片或视频</div>';
        return;
      }
      J.resetMediaQueue();
      var gparts = ['<div class="cm-grid">'];
      for (var i = 0; i < imgs.length; i++) {
        var it = imgs[i], isVid = it.kind === "video";
        gparts.push(
          '<div class="cm-tile"><img id="jm_cm_' + i + '" alt="' + J.esc(it.name) + '" data-cm-act="' + (isVid ? "video" : "img") + '" data-path="' + J.esc(it.path) + '" data-name="' + J.esc(it.name) + '" />' +
          (isVid ? '<div class="cm-vid-play"><svg width="32" height="32" viewBox="0 0 24 24" fill="none"><polygon points="8,5 19,12 8,19" fill="#FFFFFF"/></svg></div>' : "") +
          '<div class="cm-save-chip" data-cm-act="save-img" data-path="' + J.esc(it.path) + '">存相册</div></div>'
        );
      }
      gparts.push("</div>");
      body.innerHTML = gparts.join("");
      for (var k = 0; k < imgs.length; k++) J.queueLazyImageById("jm_cm_" + k, imgs[k].path, 360, null, false);
      setTimeout(J.flushMediaQueue, 40);
    } else {
      if (files.length === 0) {
        body.innerHTML = '<div style="padding:120px 40px;text-align:center;color:#9b9b9b;font-size:28px">本会话暂无文件</div>';
        return;
      }
      var fparts = ['<div class="grp">'];
      for (var j = 0; j < files.length; j++) {
        var f = files[j];
        fparts.push(
          '<div class="g-row"><div class="wfc-ico ' + J.fileIconClass(f.name) + '" style="width:82px;height:94px;font-size:21px">' + J.esc(J.extTag(f.name)) + '</div>' +
          '<div class="g-info" data-cm-act="file" data-path="' + J.esc(f.path) + '" data-name="' + J.esc(f.name) + '"><div class="g-title" style="white-space:normal;word-break:break-all">' + J.esc(f.name) + '</div><div class="g-sub">' + J.esc((f.month ? (f.month + " · ") : "") + J.fmtSize(f.size)) + "</div></div>" +
          '<div class="act-link green" style="flex-shrink:0" data-cm-act="save-file" data-path="' + J.esc(f.path) + '">另存</div></div>'
        );
        if (j < files.length - 1) fparts.push('<div class="g-sep"></div>');
      }
      fparts.push("</div>");
      body.innerHTML = fparts.join("");
    }
  };

  J.openChatMediaPage = function (tid, returnView) {
    J.state.chatMediaReturnView = returnView || "info";
    J.state.chatMediaTab = "image";
    document.getElementById("cmBody").innerHTML = '<div style="padding:100px;text-align:center;color:#9b9b9b;font-size:27px">加载中…</div>';
    J.setView("media");
    window.baize.jianmuChatMedia(tid).then(function (r) {
      J.state.chatMediaItems = (r && Array.isArray(r.items)) ? r.items : [];
      if (J.state.chatMediaItems.filter(function (x) { return x.kind === "image" || x.kind === "video"; }).length === 0 && J.state.chatMediaItems.length > 0) {
        J.state.chatMediaTab = "file";
      }
      J.renderChatMediaPage();
    }).catch(function () {
      J.state.chatMediaItems = [];
      J.renderChatMediaPage();
    });
  };
})();
