/* 建木 Stage 3 — App Bootstrap, Bus Event Sync & DOM Wiring */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  J.refreshOverview = function (cb) {
    if (!window.baize) return;
    window.baize.jianmuOverview().then(function (ov) {
      var st = J.state;
      st.overview = ov;
      if (ov && typeof ov.bus_seq === "number") st.busSeq = ov.bus_seq;
      if (st.curView === "chat") J.renderChatHeader();
      else if (st.curView === "main") {
        J.renderMainHeader();
        if (st.curTab === "msgs") J.renderThreadList();
        else if (st.curTab === "contacts") J.renderContacts();
        else if (st.curTab === "discover") J.renderDiscover();
        else J.renderMe();
      }
      if (document.getElementById("modalQr").className.indexOf("open") >= 0) J.pollQrState();
      if (!st.initialAutoOpened && !st.activeThreadId && ov && Array.isArray(ov.threads) && ov.threads[0]) {
        st.initialAutoOpened = true;
        var nowS = Math.floor(Date.now() / 1000);
        if (ov.threads[0].last_ts && Math.abs(nowS - ov.threads[0].last_ts) <= 6) J.openThread(ov.threads[0].id);
      }
      if (cb) cb(ov);
    }).catch(function () {});
  };

  document.getElementById("tabbar").addEventListener("click", function (e) {
    var b = e.target && e.target.closest ? e.target.closest(".tab-btn") : null;
    if (b) J.setTab(b.getAttribute("data-tab") || "msgs");
  });
  document.getElementById("statusStrip").addEventListener("click", function () { J.openChannelCodeModal("weixin", true); });
  document.getElementById("btnContactsSearch").addEventListener("click", function () {
    J.openThread("self:baize");
    setTimeout(function () { J.openKbSheet(true); }, 120);
  });
  document.getElementById("threadList").addEventListener("click", function (e) {
    var row = e.target && e.target.closest ? e.target.closest(".t-row") : null;
    if (row && row.getAttribute("data-tid")) J.openThread(row.getAttribute("data-tid"));
  });

  document.getElementById("msgScroll").addEventListener("click", function (e) {
    if (Date.now() < J.state.chatSuppressClickUntil) return;
    var el = e.target && e.target.closest ? e.target.closest("[data-act]") : null;
    if (!el) return;
    var act = el.getAttribute("data-act") || "", path = el.getAttribute("data-path") || "", name = el.getAttribute("data-name") || "";
    if (act === "quick") J.sendMessageText(el.getAttribute("data-q") || "", null);
    else if (act === "img" && path) J.openImagePreview(path, name);
    else if (act === "video" && path) {
      if (window.baize && window.baize.playVideo) {
        window.baize.playVideo(path, name || "微信视频").catch(function (err) { J.toast("无法播放视频：" + err); });
      }
    } else if (act === "file" && path) J.openFilePreview(path, name);
    else if (act === "save-img" && path) {
      el.textContent = "保存中…";
      window.baize.jianmuSaveToPhotos(path).then(function (r) {
        el.textContent = "已存相册";
        el.className = "act-link done";
        J.toast("已保存到系统相册：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (err) { el.textContent = "保存到相册"; J.toast("保存失败：" + err); });
    } else if (act === "save-file" && path) {
      el.textContent = "保存中…";
      window.baize.jianmuSaveToFiles(path).then(function (r) {
        el.textContent = "已存文件";
        el.className = "act-link done";
        J.toast("已另存到系统文件：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (err) { el.textContent = "另存到文件"; J.toast("另存失败：" + err); });
    } else if (act === "ask-img" && path) J.forwardToBaize(path, "image");
    else if (act === "ask-file" && path) J.forwardToBaize(path, "file");
    else if (act === "card-action") {
      var cardId = el.getAttribute("data-card-id") || "";
      var actionId = el.getAttribute("data-action-id") || "";
      var actionLabel = el.getAttribute("data-action-label") || "确认";
      var confirmMsg = el.getAttribute("data-confirm") || "";
      if (confirmMsg && el.getAttribute("data-armed") !== "1") {
        el.setAttribute("data-armed", "1");
        el.textContent = "再点确认 · " + actionLabel;
        J.toast(confirmMsg);
        return;
      }
      el.textContent = "提交中…";
      if (window.baize && window.baize.jianmuCardAction) {
        window.baize.jianmuCardAction(J.state.activeThreadId, cardId, actionId, actionLabel).then(function () {
          el.textContent = "已提交";
          J.toast("已向商号提交「" + actionLabel + "」");
          J.loadMessages(true);
        }).catch(function (err) {
          el.setAttribute("data-armed", "0");
          el.textContent = actionLabel;
          J.toast("提交失败：" + err);
        });
      }
    }
  });

  document.getElementById("cmBody").addEventListener("click", function (e) {
    var el = e.target && e.target.closest ? e.target.closest("[data-cm-act]") : null;
    if (!el) return;
    var act = el.getAttribute("data-cm-act") || "", path = el.getAttribute("data-path") || "", name = el.getAttribute("data-name") || "";
    if (act === "img" && path) J.openImagePreview(path, name);
    else if (act === "video" && path) {
      if (window.baize && window.baize.playVideo) {
        window.baize.playVideo(path, name || "微信视频").catch(function (err) { J.toast("无法播放视频：" + err); });
      }
    } else if (act === "file" && path) J.openFilePreview(path, name);
    else if (act === "save-img" && path) {
      el.textContent = "…";
      window.baize.jianmuSaveToPhotos(path).then(function (r) {
        el.textContent = "已存";
        J.toast("已保存到相册：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (err) { el.textContent = "存相册"; J.toast("保存失败：" + err); });
    } else if (act === "save-file" && path) {
      el.textContent = "…";
      window.baize.jianmuSaveToFiles(path).then(function (r) {
        el.textContent = "已存";
        el.className = "act-link done";
        J.toast("已另存到文件：" + ((r && r.name) || ""));
        J.refreshOverview();
      }).catch(function (err) { el.textContent = "另存"; J.toast("另存失败：" + err); });
    }
  });

  document.getElementById("pickList").addEventListener("click", function (e) {
    var item = e.target && e.target.closest ? e.target.closest(".pick-item") : null;
    if (!item || !item.getAttribute("data-pick-path")) return;
    J.setAttachment({
      path: item.getAttribute("data-pick-path"),
      name: item.getAttribute("data-pick-name") || "",
      kind: item.getAttribute("data-pick-kind") || "file"
    });
    document.getElementById("modalAttach").className = "modal-bg";
  });

  var popBg = document.getElementById("popBg");
  document.getElementById("btnPlusMenu").addEventListener("click", function () { popBg.className = popBg.className.indexOf("open") >= 0 ? "pop-bg" : "pop-bg open"; });
  popBg.addEventListener("click", function (e) { if (e.target === popBg) popBg.className = "pop-bg"; });
  document.getElementById("popWxQr").addEventListener("click", function () { popBg.className = "pop-bg"; J.openChannelCodeModal("weixin", true); });
  document.getElementById("popScan").addEventListener("click", function () { popBg.className = "pop-bg"; if (window.baize && window.baize.scanQr) window.baize.scanQr(); });
  document.getElementById("popMyCard").addEventListener("click", function () { popBg.className = "pop-bg"; J.openChannelCodeModal("agent", false); });

  document.getElementById("btnBackList").addEventListener("click", function () {
    J.closeKbSheet(true);
    J.state.activeThreadId = null;
    J.setView("main");
    J.refreshOverview();
  });
  document.getElementById("btnChatMore").addEventListener("click", J.openChatInfoPage);
  document.getElementById("btnBackFromInfo").addEventListener("click", function () {
    var inp = document.getElementById("ciAliasInput");
    if (inp) try { inp.blur(); } catch (e) {}
    J.setView("chat");
    J.renderChatHeader();
    J.loadMessages(false);
  });
  document.getElementById("btnBackFromMedia").addEventListener("click", function () { J.setView(J.state.chatMediaReturnView); });
  document.getElementById("tabCmImages").addEventListener("click", function () { J.state.chatMediaTab = "image"; J.renderChatMediaPage(); });
  document.getElementById("tabCmFiles").addEventListener("click", function () { J.state.chatMediaTab = "file"; J.renderChatMediaPage(); });

  document.getElementById("btnLeftQuick").addEventListener("click", J.triggerComposerDictation);
  document.getElementById("btnInlineMic").addEventListener("click", function (e) {
    if (e && e.stopPropagation) e.stopPropagation();
    J.triggerComposerDictation();
  });
  document.getElementById("btnToggleTray").addEventListener("click", function () {
    if (J.state.kbSheetOpen) J.closeKbSheet(true);
    J.syncComposerCapabilities();
    var tr = document.getElementById("plusTray");
    tr.className = tr.className.indexOf("open") >= 0 ? "plus-tray" : "plus-tray open";
    J.scrollChatToBottom();
  });
  document.getElementById("ptPhoto").addEventListener("click", function () {
    var caps = J.threadCaps(J.currentThread());
    if (!caps.can_send_image && !caps.can_send_video) {
      J.toast("当前渠道暂仅支持文字消息");
      return;
    }
    document.getElementById("plusTray").className = "plus-tray";
    J.state.pickTab = "photos";
    document.getElementById("tabPickPhotos").className = "seg-tab on";
    document.getElementById("tabPickFiles").className = "seg-tab";
    document.getElementById("modalAttach").className = "modal-bg open";
    J.renderPickList();
  });
  document.getElementById("ptFile").addEventListener("click", function () {
    var caps = J.threadCaps(J.currentThread());
    if (!caps.can_send_file) {
      J.toast("当前渠道暂不支持发送文件");
      return;
    }
    document.getElementById("plusTray").className = "plus-tray";
    J.state.pickTab = "files";
    document.getElementById("tabPickFiles").className = "seg-tab on";
    document.getElementById("tabPickPhotos").className = "seg-tab";
    document.getElementById("modalAttach").className = "modal-bg open";
    J.renderPickList();
  });
  document.getElementById("ptDraft").addEventListener("click", function () {
    document.getElementById("plusTray").className = "plus-tray";
    if (J.state.activeThreadId === "self:baize") { J.toast("直接和白泽说需求即可"); J.openKbSheet(); return; }
    J.requestDraftReply();
  });
  document.getElementById("ptCamera").addEventListener("click", function () { document.getElementById("plusTray").className = "plus-tray"; if (window.baize) window.baize.openApp("camera", "相机"); });
  document.getElementById("ptMedia").addEventListener("click", function () { document.getElementById("plusTray").className = "plus-tray"; if (J.state.activeThreadId) J.openChatMediaPage(J.state.activeThreadId, "chat"); });
  document.getElementById("ptScan").addEventListener("click", function () { document.getElementById("plusTray").className = "plus-tray"; if (window.baize && window.baize.scanQr) window.baize.scanQr(); });
  document.getElementById("ptInfo").addEventListener("click", function () { document.getElementById("plusTray").className = "plus-tray"; J.openChatInfoPage(); });
  document.getElementById("ptHome").addEventListener("click", function () { document.getElementById("plusTray").className = "plus-tray"; if (window.baize && window.baize.close) window.baize.close(); });

  function evClientY(e) {
    if (e.touches && e.touches.length > 0) return e.touches[0].clientY;
    if (e.changedTouches && e.changedTouches.length > 0) return e.changedTouches[0].clientY;
    return typeof e.clientY === "number" ? e.clientY : 0;
  }
  function startChatDrag(e) {
    var st = J.state;
    if (st.chatDragActive) return;
    st.chatDragActive = true;
    st.chatDragMoved = false;
    st.chatDragStartY = evClientY(e);
    st.chatDragStartScroll = st.chatScrollY;
  }
  function moveChatDrag(e) {
    var st = J.state;
    if (!st.chatDragActive) return;
    var sc = (window.baize && window.baize.display && window.baize.display.scale) || 1;
    var dy = (evClientY(e) - st.chatDragStartY) / sc;
    if (Math.abs(dy) > 10) st.chatDragMoved = true;
    if (st.chatDragMoved) J.applyChatScroll(st.chatDragStartScroll - dy);
  }
  function endChatDrag() {
    var st = J.state;
    if (!st.chatDragActive) return;
    if (st.chatDragMoved) st.chatSuppressClickUntil = Date.now() + 260;
    st.chatDragActive = false;
    st.chatDragMoved = false;
  }

  var msgScrollEl = document.getElementById("msgScroll");
  msgScrollEl.addEventListener("pointerdown", startChatDrag);
  window.addEventListener("pointermove", moveChatDrag);
  window.addEventListener("pointerup", endChatDrag);
  window.addEventListener("pointercancel", endChatDrag);
  msgScrollEl.addEventListener("touchstart", startChatDrag);
  msgScrollEl.addEventListener("touchmove", moveChatDrag);
  msgScrollEl.addEventListener("touchend", endChatDrag);
  msgScrollEl.addEventListener("touchcancel", endChatDrag);
  msgScrollEl.addEventListener("mousedown", startChatDrag);
  window.addEventListener("mousemove", moveChatDrag);
  window.addEventListener("mouseup", endChatDrag);

  document.getElementById("wxInputBox").addEventListener("click", function () { J.openKbSheet(true); });
  msgScrollEl.addEventListener("click", function () {
    if (Date.now() < J.state.chatSuppressClickUntil) return;
    if (J.state.kbSheetOpen) J.closeKbSheet(true);
    var tr = document.getElementById("plusTray");
    if (tr && tr.className.indexOf("open") >= 0) {
      tr.className = "plus-tray";
      J.scrollChatToBottom();
    }
  });
  document.getElementById("msgInput").addEventListener("focus", function () { if (!J.state.kbSheetOpen) J.openKbSheet(false); });
  document.getElementById("msgInput").addEventListener("blur", function () {
    setTimeout(function () {
      var inp = document.getElementById("msgInput");
      if (J.state.kbSheetOpen && inp && document.activeElement !== inp) J.closeKbSheet(false);
    }, 60);
  });
  document.getElementById("msgInput").addEventListener("input", J.syncComposerButton);
  document.getElementById("msgInput").addEventListener("keydown", function (e) {
    if (e.key === "Enter") J.submitComposer();
    else setTimeout(J.syncComposerButton, 20);
  });
  document.getElementById("btnSend").addEventListener("click", function () {
    var inp = document.getElementById("msgInput");
    if ((inp.value || "").trim() || J.state.pendingAttach) J.submitComposer();
    else J.openKbSheet(true);
  });
  document.getElementById("btnClearAttach").addEventListener("click", J.clearAttachment);

  document.getElementById("btnCloseQr").addEventListener("click", J.closeQrModal);
  document.getElementById("btnScanPeerFromQr").addEventListener("click", function () { J.closeQrModal(); if (window.baize && window.baize.scanQr) window.baize.scanQr(); });
  document.getElementById("btnRefreshQr").addEventListener("click", function () { J.openChannelCodeModal(J.state.activeCodeChannelId, true); });
  document.getElementById("btnCloseCmgr").addEventListener("click", function () { document.getElementById("modalChanMgr").className = "modal-bg"; });
  document.getElementById("btnCloseCmgr2").addEventListener("click", function () { document.getElementById("modalChanMgr").className = "modal-bg"; });
  document.getElementById("btnCmgrShowQr").addEventListener("click", function () {
    var cid = J.state.activeMgrChannelId;
    document.getElementById("modalChanMgr").className = "modal-bg";
    J.openChannelCodeModal(cid, true);
  });
  document.getElementById("btnSaveNick").addEventListener("click", function () {
    var n = (document.getElementById("myNickInput").value || "").trim();
    try { document.getElementById("myNickInput").blur(); } catch (e) {}
    window.baize.jianmuSetProfile(n, undefined).then(function () {
      J.toast("昵称已更新");
      J.state.lastQrSvg = "";
      J.refreshOverview(function () { J.openChannelCodeModal("agent", false); });
    }).catch(function (e) { J.toast("更新失败：" + e); });
  });
  document.getElementById("btnCloseAttach").addEventListener("click", function () { document.getElementById("modalAttach").className = "modal-bg"; });
  document.getElementById("tabPickPhotos").addEventListener("click", function () {
    J.state.pickTab = "photos";
    this.className = "seg-tab on";
    document.getElementById("tabPickFiles").className = "seg-tab";
    J.renderPickList();
  });
  document.getElementById("tabPickFiles").addEventListener("click", function () {
    J.state.pickTab = "files";
    this.className = "seg-tab on";
    document.getElementById("tabPickPhotos").className = "seg-tab";
    J.renderPickList();
  });
  document.getElementById("btnClosePreview").addEventListener("click", function () { document.getElementById("modalPreview").className = "modal-bg"; });

  if (window.baize && window.baize.onEvent) {
    window.baize.onEvent(function (type, payload) {
      var st = J.state;
      if (type === "ime_shown") {
        if (payload && typeof payload.height === "number" && payload.height > 200) st.kbHeightPx = Math.round(payload.height);
        if (st.curView === "chat") J.openKbSheet(false);
        return;
      }
      if (type === "ime_dismissed") { J.closeKbSheet(false); return; }
      if (type === "jianmu_updated") {
        if (payload && typeof payload.seq === "number" && payload.seq > 0) st.busSeq = payload.seq;
        var typingOpen = st.kbSheetOpen || st.curView === "info" || document.getElementById("modalQr").className.indexOf("open") >= 0;
        if (typingOpen) { st.pendingRefreshAfterKb = true; return; }
        J.refreshOverview();
        if (st.activeThreadId && st.curView === "chat") J.loadMessages(true);
      }
    });
  }

  J.renderTabIcons();
  J.refreshOverview();
})();
