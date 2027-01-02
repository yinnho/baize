/* 建木 Stage 3 — Multi-Channel QR Modal, Channel Manager, Picker & Previews */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  function renderCodeTabs() {
    var list = J.getChannelsList(), wrap = document.getElementById("codeTabs"), html = [];
    for (var i = 0; i < list.length; i++) {
      var ch = list[i], on = ch.id === J.state.activeCodeChannelId;
      var style = on ? (' style="background:' + J.esc(ch.color || "#07c160") + ';color:#ffffff"') : "";
      html.push('<div class="code-tab' + (on ? " on" : "") + '" data-codetab="' + J.esc(ch.id) + '"' + style + ">" + J.esc(ch.short_name || ch.name) + "</div>");
    }
    wrap.innerHTML = html.join("");
    var tabs = wrap.querySelectorAll("[data-codetab]");
    for (var ti = 0; ti < tabs.length; ti++) {
      tabs[ti].addEventListener("click", function () {
        var nextCid = this.getAttribute("data-codetab") || "weixin";
        if (nextCid !== J.state.activeCodeChannelId) J.openChannelCodeModal(nextCid, true);
      });
    }
  }

  J.stopQrPoll = function () {
    if (J.state.qrPollTimer) { clearInterval(J.state.qrPollTimer); J.state.qrPollTimer = null; }
  };

  J.renderChannelCodeState = function (res) {
    var st = J.state;
    var stage = document.getElementById("qrStage"), stEl = document.getElementById("qrStatus");
    var hintEl = document.getElementById("qrHint"), pill = document.getElementById("qrPolicyPill");
    if (!res || typeof res !== "object") { stEl.textContent = "正在申请接入码…"; return; }
    if (res.channel_id && res.channel_id !== st.activeCodeChannelId) return;

    var autoOn = res.default_mode !== "direct";
    pill.textContent = autoOn ? "新好友默认：白泽代聊 · 可随时切本人直聊" : "新好友默认：本人直聊（白泽不插嘴）";
    pill.className = autoOn ? "policy-pill" : "policy-pill direct";
    if (res.hint) hintEl.textContent = res.hint;
    if (res.svg && res.svg !== st.lastQrSvg) { st.lastQrSvg = res.svg; stage.innerHTML = res.svg; }

    if (res.join_kind === "android_app") {
      J.stopQrPoll();
      var wxOk = !!res.connected || res.status === "connected";
      stEl.textContent = wxOk
        ? ("本机微信在线（" + (res.mode_a ? "模式A常驻" : "按需唤醒") + " · " + (res.contacts_count || 0) + " 好友）")
        : "需先在桌面打开「微信」登录";
      stEl.style.color = wxOk ? "#07c160" : "#f59e0b";
      stage.innerHTML =
        '<div style="padding:32px 24px;text-align:center;color:' + (wxOk ? "#07c160" : "#f59e0b") + ';font-size:30px;font-weight:700">' +
        (wxOk ? "✓ 已连接本机微信（模式A）" : "请先登录本机微信") +
        '<div style="margin-top:14px;font-size:23px;font-weight:400;color:#555;line-height:1.5">' + J.esc(res.message || "") + "</div>" +
        '<div style="margin-top:24px;display:flex;justify-content:center;gap:16px">' +
        '<button id="btnSyncWxContacts" style="padding:14px 28px;border:none;border-radius:14px;background:#07c160;color:#fff;font-size:25px;font-weight:600">同步好友名单</button>' +
        '<button id="btnOpenWxApp" style="padding:14px 28px;border:1px solid #d1d5db;border-radius:14px;background:#fff;color:#191919;font-size:25px;font-weight:600">打开微信</button>' +
        "</div></div>";
      var syncBtn = document.getElementById("btnSyncWxContacts");
      if (syncBtn) syncBtn.addEventListener("click", function () {
        if (!window.baize || !window.baize.jianmuWechatSyncContacts) return;
        syncBtn.textContent = "后台同步中…";
        window.baize.jianmuWechatSyncContacts(30).then(function (sr) {
          J.closeQrModal();
          J.refreshOverview(function () {
            J.toast("已同步 " + ((sr && sr.count) || 0) + " 位本机微信好友/群");
          });
        }).catch(function (e) {
          syncBtn.textContent = "同步好友名单";
          J.toast("同步失败：" + e);
        });
      });
      var openBtn = document.getElementById("btnOpenWxApp");
      if (openBtn) openBtn.addEventListener("click", function () {
        J.closeQrModal();
        if (window.baize && window.baize.openApp) window.baize.openApp("android:com.tencent.mm", "微信");
      });
      return;
    }

    if (res.join_kind === "creator_reuse") {
      J.stopQrPoll();
      var ok = !!res.connected || res.status === "connected";
      stEl.textContent = ok
        ? ((res.nickname ? res.nickname + " · " : "") + "已复用抖音助手登录态")
        : "尚未登录抖音创作者中心";
      stEl.style.color = ok ? "#07c160" : (res.color || "#fe2c55");
      stage.innerHTML = ok
        ? '<div style="padding:36px 24px;text-align:center;color:#07c160;font-size:32px;font-weight:700">✓ 已连接抖音私信<div style="margin-top:16px;font-size:24px;font-weight:400;color:#555">' + J.esc(res.message || "") + "</div></div>"
        : '<div style="padding:32px 24px;text-align:center;color:#fe2c55;font-size:28px;font-weight:600">需先在「抖音助手」登录<div style="margin-top:16px;font-size:23px;font-weight:400;color:#555;line-height:1.5">' + J.esc(res.message || "") + '</div><button id="btnOpenDyHelper" style="margin-top:24px;padding:14px 32px;border:none;border-radius:14px;background:#fe2c55;color:#fff;font-size:26px;font-weight:600">打开抖音助手</button></div>';
      var dyBtn = document.getElementById("btnOpenDyHelper");
      if (dyBtn) dyBtn.addEventListener("click", function () {
        J.closeQrModal();
        if (window.baize && window.baize.openApp) window.baize.openApp("douyin", "抖音助手");
      });
      return;
    }

    if (res.join_kind === "static_qr") {
      J.stopQrPoll();
      stEl.textContent = res.channel_id === "agent" ? ((res.nickname || "小白泽") + " · 扫码直连") : ((res.name || res.channel_id) + " · 扫码加入");
      stEl.style.color = res.color || "#2782d7";
      if (res.uri) hintEl.textContent = res.uri + "\n" + (res.hint || "");
      return;
    }

    stEl.style.color = res.color || "#07c160";
    if (res.status === "qr" || res.status === "ready") stEl.textContent = "请用 " + (res.short_name || res.name || "微信") + " 扫一扫加入";
    else if (res.status === "scanned" || res.status === "scaned") stEl.textContent = "已扫码 · 请在手机上点确认";
    else if ((res.status === "ok" || res.status === "confirmed") && res.ts && res.ts !== st.handledQrTs) {
      st.handledQrTs = res.ts;
      stEl.textContent = "接入成功！";
      J.stopQrPoll();
      var newUid = res.uid || "", chName = res.short_name || res.name || "新渠道";
      setTimeout(function () {
        J.closeQrModal();
        J.refreshOverview(function () {
          J.toast("已通过「" + chName + "」连入 · 默认" + (autoOn ? "白泽代聊" : "本人直聊"));
          if (res.channel_id === "weixin" && newUid) { st.activeThreadId = "weixin:" + newUid; J.openChatInfoPage(); }
          else if (res.channel_id) J.openChannelMgrModal(res.channel_id);
        });
      }, 650);
    } else if (res.status === "expired") stEl.textContent = "二维码已过期，点下方刷新";
    else if (res.status === "error") stEl.textContent = "获取失败：" + (res.error || res.message || "网络异常");
    else stEl.textContent = res.message || ("正在向" + (res.short_name || "渠道") + "申请接入码…");
  };

  J.pollQrState = function () {
    if (!window.baize || !window.baize.jianmuChannelCode) return;
    var cid = J.state.activeCodeChannelId;
    window.baize.jianmuChannelCode(cid, false).then(function (res) {
      if (document.getElementById("modalQr").className.indexOf("open") >= 0 && J.state.activeCodeChannelId === cid) {
        J.renderChannelCodeState(res);
      }
    }).catch(function () {});
  };

  J.startQrPoll = function () {
    J.stopQrPoll();
    J.state.qrPollTimer = setInterval(J.pollQrState, 1400);
  };

  J.openChannelCodeModal = function (channelId, forceStart) {
    var ch = J.findChannel(channelId || "weixin");
    var ov = J.state.overview;
    J.state.activeCodeChannelId = ch.id;
    J.state.lastQrSvg = "";
    J.stopQrPoll();
    renderCodeTabs();
    var isAgent = ch.id === "agent", isStatic = ch.join_kind === "static_qr", isReuse = ch.join_kind === "creator_reuse" || ch.join_kind === "android_app";
    document.getElementById("qrStage").innerHTML = '<div style="color:#888;font-size:27px">' + (ch.join_kind === "android_app" ? "正在读取本机微信状态…" : (isReuse ? "正在读取「抖音助手」登录态…" : ("正在生成「" + J.esc(ch.short_name || ch.name) + "」码…"))) + "</div>";
    document.getElementById("qrStatus").textContent = isReuse ? "检查登录态…" : (isStatic ? "生成中…" : "正在申请实时二维码…");
    document.getElementById("qrHint").textContent = ch.hint || "";
    document.getElementById("qrNickRow").style.display = isAgent ? "grid" : "none";
    if (isAgent) document.getElementById("myNickInput").value = (ov && ov.my_card && ov.my_card.nickname) || "";
    document.getElementById("btnRefreshQr").textContent = isReuse ? "刷新状态" : (isStatic ? "重新生成" : "刷新接入码");
    document.getElementById("modalQr").className = "modal-bg open";
    if (window.baize && window.baize.jianmuChannelCode) {
      window.baize.jianmuChannelCode(ch.id, !isStatic && !isReuse && !!forceStart).then(function (res) {
        J.renderChannelCodeState(res);
        if (!isStatic && !isReuse) { J.startQrPoll(); setTimeout(J.pollQrState, 650); }
      }).catch(function (e) { document.getElementById("qrStatus").textContent = "申请失败：" + e; });
    }
  };

  J.closeQrModal = function () {
    J.stopQrPoll();
    J.state.lastQrSvg = "";
    try { document.getElementById("myNickInput").blur(); } catch (e) {}
    document.getElementById("qrStage").innerHTML = "";
    document.getElementById("modalQr").className = "modal-bg";
  };

  J.openChannelMgrModal = function (channelId) {
    var ch = J.findChannel(channelId || "weixin");
    J.state.activeMgrChannelId = ch.id;
    document.getElementById("cmgrTitle").textContent = ch.name + "（已连 " + (ch.bound_count || 0) + " 路）";
    var list = document.getElementById("cmgrList"), peers = Array.isArray(ch.peers) ? ch.peers : [];
    var botCnt = ch.bot_count || 0;
    if (peers.length === 0) {
      list.innerHTML = (botCnt > 0 && ch.id !== "agent")
        ? '<div style="padding:52px 20px;text-align:center;color:#191919;font-size:29px">已连入 ' + botCnt + " 路「" + J.esc(ch.short_name || ch.name) + '」通道<br/><span style="color:#76767a;font-size:25px">好友发来消息后将自动出现，默认白泽代聊</span></div>'
        : '<div style="padding:56px 20px;text-align:center;color:#9b9b9b;font-size:28px">暂无通过「' + J.esc(ch.short_name || ch.name) + "」连入的好友<br/>点下方「亮码邀请新好友」即可扫码加入</div>";
    } else {
      var rows = [];
      for (var i = 0; i < peers.length; i++) {
        var p = peers[i], m = p.mode || "proxy", isDirect = m === "direct", isOwn = !!(p.is_owner || p.is_primary);
        var sub = p.expired ? "令牌已过期 · 请重扫续期" : (isDirect ? "本人直聊 · 白泽不插嘴" : (m === "assistant" ? "个人助手 · 主人全权限" : "白泽代聊 · 零工具/零记忆沙箱"));
        rows.push(
          '<div class="chan-peer-row"><div class="chan-peer-meta" data-open-peer="' + J.esc(p.id) + '"><div class="chan-peer-name">' + J.esc(p.title || p.uid || p.id) + '</div><div class="chan-peer-sub">' + J.esc(sub) + "</div></div>" +
          '<div class="mode-pill-btn' + (isDirect ? " direct" : "") + '" data-toggle-chan="' + J.esc(ch.id) + '" data-uid="' + J.esc(p.uid || p.peer_id || "") + '" data-title="' + J.esc(p.title || "") + '" data-mode="' + J.esc(m) + '" data-primary="' + (isOwn ? "1" : "0") + '">' + J.esc(J.modeLabel(m)) + " ⇄</div></div>"
        );
      }
      list.innerHTML = rows.join("");
      var openers = list.querySelectorAll("[data-open-peer]");
      for (var oi = 0; oi < openers.length; oi++) {
        openers[oi].addEventListener("click", function () {
          var tid = this.getAttribute("data-open-peer");
          document.getElementById("modalChanMgr").className = "modal-bg";
          if (tid) J.openThread(tid);
        });
      }
      var toggles = list.querySelectorAll("[data-toggle-chan]");
      for (var ti = 0; ti < toggles.length; ti++) {
        toggles[ti].addEventListener("click", function () {
          var cid = this.getAttribute("data-toggle-chan"), uid = this.getAttribute("data-uid") || "", title = this.getAttribute("data-title") || "", curM = this.getAttribute("data-mode") || "proxy", isPrimary = this.getAttribute("data-primary") === "1";
          var chObj = J.findChannelExact(cid);
          var allowOwner = !!(chObj && chObj.capabilities && chObj.capabilities.supports_owner_assistant);
          if (cid === "agent" && uid) {
            var nextP = curM === "direct" ? "agent_proxy" : "direct";
            window.baize.jianmuSetPeerMode(uid, nextP).then(function () {
              J.toast("「" + title + "」已切为" + J.modeLabel(nextP));
              J.refreshOverview(function () { J.openChannelMgrModal(cid); });
            }).catch(function (e) { J.toast("切换失败：" + e); });
          } else if (uid) {
            var nextM = curM === "direct" ? (allowOwner && isPrimary ? "assistant" : "proxy") : "direct";
            window.baize.jianmuSetContact(uid, title, nextM, "", cid).then(function () {
              J.toast("「" + title + "」已切为" + J.modeLabel(nextM));
              J.refreshOverview(function () { J.openChannelMgrModal(cid); });
            }).catch(function (e) { J.toast("切换失败：" + e); });
          }
        });
      }
    }
    document.getElementById("modalChanMgr").className = "modal-bg open";
  };

  J.renderPickList = function () {
    var list = document.getElementById("pickList");
    var pickTab = J.state.pickTab;
    list.innerHTML = '<div style="padding:40px;text-align:center;color:#9b9b9b;font-size:28px">加载中…</div>';
    var p = pickTab === "photos" ? window.baize.photosList() : window.baize.filesList();
    p.then(function (r) {
      var items = pickTab === "photos" ? ((r && r.photos) || []) : ((r && r.files) || []);
      if (items.length === 0) {
        list.innerHTML = '<div style="padding:56px 20px;text-align:center;color:#9b9b9b;font-size:28px">' + (pickTab === "photos" ? "相册暂无照片" : "文件库暂无文件") + "</div>";
        return;
      }
      var pparts = [];
      for (var i = 0; i < items.length; i++) {
        var it = items[i];
        var kind = pickTab === "photos"
          ? (it.kind === "video" ? "video" : "image")
          : (it.is_video ? "video" : (it.is_image ? "image" : "file"));
        var meta = (kind === "video" ? "视频 · " : "") + J.fmtSize(it.size);
        pparts.push('<div class="pick-item" data-pick-path="' + J.esc(it.path) + '" data-pick-name="' + J.esc(it.name) + '" data-pick-kind="' + kind + '"><div class="pick-name">' + J.softBreakHtml(it.name) + '</div><div class="pick-meta">' + J.esc(meta) + "</div></div>");
      }
      list.innerHTML = pparts.join("");
    }).catch(function () {});
  };

  J.openImagePreview = function (path, name) {
    document.getElementById("prevTitle").textContent = name || "照片";
    var body = document.getElementById("prevContent");
    body.innerHTML = '<div class="preview-body">加载原图中…</div>';
    document.getElementById("prevBtns").innerHTML = '<div class="btn-big" id="pClose">关闭</div><div class="btn-big primary" id="pSavePh">保存到相册</div><div class="btn-big" id="pToPhotos">打开相册</div>';
    document.getElementById("pClose").addEventListener("click", function () { document.getElementById("modalPreview").className = "modal-bg"; });
    document.getElementById("pSavePh").addEventListener("click", function () {
      var b = this; b.textContent = "保存中…";
      window.baize.jianmuSaveToPhotos(path).then(function (r) {
        b.textContent = "已存相册";
        J.toast("已保存到系统相册：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (e) { b.textContent = "保存到相册"; J.toast("保存失败：" + e); });
    });
    document.getElementById("pToPhotos").addEventListener("click", function () { if (window.baize) window.baize.openApp("photos", "相册"); });
    document.getElementById("modalPreview").className = "modal-bg open";
    window.baize.mediaRead(path, 1080).then(function (r) {
      if (r && r.data_url) body.innerHTML = '<img class="preview-img" src="' + r.data_url + '" />';
    }).catch(function (e) { body.innerHTML = '<div class="preview-body">读取失败：' + J.esc(e) + "</div>"; });
  };

  J.openFilePreview = function (path, name) {
    document.getElementById("prevTitle").textContent = name || "文件";
    var body = document.getElementById("prevContent");
    body.innerHTML = '<div class="preview-body">读取文件中…</div>';
    document.getElementById("prevBtns").innerHTML = '<div class="btn-big" id="pClose">关闭</div><div class="btn-big primary" id="pSaveFile">另存到文件</div><div class="btn-big" id="pAsk">交给白泽</div>';
    document.getElementById("pClose").addEventListener("click", function () { document.getElementById("modalPreview").className = "modal-bg"; });
    document.getElementById("pSaveFile").addEventListener("click", function () {
      var b = this; b.textContent = "保存中…";
      window.baize.jianmuSaveToFiles(path).then(function (r) {
        b.textContent = "已存文件";
        J.toast("已另存到系统文件：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (e) { b.textContent = "另存到文件"; J.toast("另存失败：" + e); });
    });
    document.getElementById("pAsk").addEventListener("click", function () {
      document.getElementById("modalPreview").className = "modal-bg";
      J.forwardToBaize(path, "file");
    });
    document.getElementById("modalPreview").className = "modal-bg open";
    window.baize.filePreview(path).then(function (r) {
      if (!r) return;
      if (r.kind === "image" && r.data_url) body.innerHTML = '<img class="preview-img" src="' + r.data_url + '" />';
      else if (r.kind === "binary") body.innerHTML = '<div class="preview-body">文件：' + J.esc(r.name) + "\n大小：" + J.esc(J.fmtSize(r.size)) + "\n\n点下方「另存到文件」收藏到系统文件库，或交给白泽处理。</div>";
      else body.innerHTML = '<div class="preview-body">' + J.esc(r.text || "（空文件）") + (r.truncated ? "\n\n…（仅预览前 16 KB）" : "") + "</div>";
    }).catch(function (e) { body.innerHTML = '<div class="preview-body">读取失败：' + J.esc(e) + "</div>"; });
  };
})();
