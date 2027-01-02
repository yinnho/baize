/* 建木 Stage 3 — Chat Stream, Capability-Aware Composer, Scroll & Send */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  J.syncComposerCapabilities = function () {
    var t = J.currentThread();
    var caps = J.threadCaps(t);
    var ptPhoto = document.getElementById("ptPhoto");
    var ptFile = document.getElementById("ptFile");
    if (ptPhoto) ptPhoto.className = (caps.can_send_image || caps.can_send_video) ? "pt-btn" : "pt-btn disabled";
    if (ptFile) ptFile.className = caps.can_send_file ? "pt-btn" : "pt-btn disabled";
  };

  J.renderChatHeader = function () {
    var t = J.currentThread();
    if (!t) return;
    document.getElementById("chatTitle").textContent = t.title || t.id;
    var pill = document.getElementById("chatAiPill");
    pill.className = "ai-pill";
    if (t.transport === "local_agent") {
      pill.textContent = "AI";
      pill.style.display = "inline-block";
    } else if (J.isExternalChannel(t.transport) && t.mode === "assistant") {
      pill.textContent = "AI 助手";
      pill.style.display = "inline-block";
    } else if ((J.isExternalChannel(t.transport) && t.mode === "proxy") || (t.transport === "agent_uri" && t.mode === "agent_proxy")) {
      pill.textContent = "代聊";
      pill.className = "ai-pill green";
      pill.style.display = "inline-block";
    } else if (J.isExternalChannel(t.transport) && t.mode === "direct") {
      pill.textContent = "直聊";
      pill.className = "ai-pill muted";
      pill.style.display = "inline-block";
    } else {
      pill.style.display = "none";
    }
    J.syncComposerCapabilities();
  };

  J.syncComposerButton = function () {
    var inp = document.getElementById("msgInput");
    var v = (inp && inp.value ? inp.value : "").trim();
    var row = document.getElementById("composerRow");
    var plusBtn = document.getElementById("btnToggleTray");
    var sb = document.getElementById("btnSend");
    if (J.state.sending || v || J.state.pendingAttach) {
      row.className = "composer can-send";
      plusBtn.style.display = "none";
      sb.style.display = "flex";
      sb.className = J.state.sending ? "wx-send-btn busy" : "wx-send-btn";
      sb.textContent = J.state.sending ? "发送中" : "发送";
    } else {
      row.className = "composer";
      plusBtn.style.display = "flex";
      sb.style.display = "none";
    }
  };

  J.chatVisibleHeight = function () {
    var sc = document.getElementById("msgScroll");
    var cw = document.getElementById("composerWrap");
    if (!sc) return 1000;
    var cwH = cw ? (cw.offsetHeight || 154) : 154;
    var occ = cwH + (J.state.kbSheetOpen ? J.state.kbHeightPx : 0);
    return Math.max(200, (sc.clientHeight || 2000) - occ);
  };

  J.chatMaxScroll = function () {
    var inner = document.getElementById("msgInner");
    if (!inner) return 0;
    var contentH = Math.max(inner.offsetHeight || 0, inner.scrollHeight || 0) + 26;
    return Math.max(0, contentH - J.chatVisibleHeight());
  };

  J.applyChatScroll = function (y) {
    var inner = document.getElementById("msgInner");
    if (!inner) return;
    var maxY = J.chatMaxScroll();
    J.state.chatScrollY = Math.max(0, Math.min(maxY, Math.round(y)));
    inner.style.marginTop = (-J.state.chatScrollY) + "px";
  };

  J.scrollChatToBottom = function () {
    var pin = function () { J.applyChatScroll(J.chatMaxScroll()); };
    pin();
    if (window.requestAnimationFrame) {
      requestAnimationFrame(function () { pin(); requestAnimationFrame(pin); });
    }
    setTimeout(pin, 55);
    setTimeout(pin, 160);
  };

  J.renderMessages = function (scrollBottom, force) {
    var st = J.state;
    var messages = st.messages;
    var lastM = (messages && messages.length > 0) ? messages[messages.length - 1] : null;
    var lastId = lastM ? ((lastM.id || "") + ":" + (lastM.status || "")) : "";
    var actedCount = st.actedCards ? Object.keys(st.actedCards).length : 0;
    var key = (st.activeThreadId || "") + "|" + (messages ? messages.length : 0) + "|" + lastId + "|" + actedCount + "|" + (st.sending ? "1" : "0");
    if (!force && key === st.lastMsgRenderKey) return;
    st.lastMsgRenderKey = key;

    var t = J.currentThread();
    var box = document.getElementById("msgScroll");
    J.resetMediaQueue();
    var parts = [], pendingImgs = [];

    if (!messages || messages.length === 0) {
      if (t && t.transport === "local_agent") {
        parts.push(
          '<div class="empty-chat"><div class="empty-title">白泽</div><div class="empty-desc">直接发消息、发图或文件给白泽处理</div>' +
          '<div class="quick-chips"><div class="q-chip" data-act="quick" data-q="给我一份极简晨报摘要">今天晨报</div><div class="q-chip" data-act="quick" data-q="汇报一下本机当前状态、相册和文件情况">系统状态</div><div class="q-chip" data-act="quick" data-q="查看 /home/files 目录里有哪些文件">查看文件</div></div></div>'
        );
      } else if (t) {
        parts.push('<div class="empty-chat"><div class="empty-title">' + J.esc(t.title) + '</div><div class="empty-desc">' + J.esc(t.connected ? ("会话已就绪（" + J.modeLabel(t.mode) + "）") : (t.peer_uri || "请先扫码接入")) + "</div></div>");
      }
    } else {
      var peerAv = J.avatarSpec(t, 52);
      var meAv = J.myAvatarSpec();
      var baizeAv = { bg: "linear-gradient(145deg,#172b4d,#0b1628)", inner: J.baizeEmblemSvg(52) };
      var lastShownTs = 0;
      var viewMsgs = messages.length > 18 ? messages.slice(messages.length - 18) : messages;
      if (messages.length > 18) parts.push('<div class="time-pill">仅展示最近 18 条 · 历史媒体见右上角「···」</div>');

      for (var i = 0; i < viewMsgs.length; i++) {
        var m = viewMsgs[i];
        if (m.kind !== "image" && m.kind !== "video" && m.kind !== "file" && !(m.text || "").trim()) continue;
        if (m.ts && (lastShownTs === 0 || (m.ts - lastShownTs) >= 300)) {
          lastShownTs = m.ts;
          parts.push('<div class="time-pill">' + J.esc(J.fmtTime(m.ts, false)) + "</div>");
        }
        var isOut = m.direction === "out";
        var avData = isOut ? (m.sender === "白泽" ? baizeAv : meAv) : (m.sender === "白泽" ? baizeAv : peerAv);
        var avHtml = '<div class="m-av" style="background:' + avData.bg + '">' + avData.inner + "</div>";
        var colHtml = "";

        if (m.kind === "image" && m.saved_path) {
          var imgId = "jm_img_" + i, sp = J.esc(m.saved_path), fn = J.esc(m.filename || "照片");
          colHtml += '<div class="img-msg">';
          if (m.file_exists) {
            colHtml += '<img id="' + imgId + '" class="img-thumb" alt="' + fn + '" data-act="img" data-path="' + sp + '" data-name="' + fn + '" />';
            pendingImgs.push({ id: imgId, path: m.saved_path, dim: 360, metaId: "" });
            colHtml += '<div class="sub-acts"><span class="act-link green" data-act="save-img" data-path="' + sp + '">保存到相册</span>' +
              (st.activeThreadId !== "self:baize" ? ('<span class="act-link" data-act="ask-img" data-path="' + sp + '">问白泽</span>') : "") + "</div>";
          } else {
            colHtml += '<div class="img-missing">图片已清理</div>';
          }
          colHtml += "</div>";
        } else if (m.kind === "video" && m.saved_path) {
          var vidId = "jm_vid_" + i, vmetaId = "jm_vmeta_" + i, vsp = J.esc(m.saved_path), vfn = J.esc(m.filename || "微信视频");
          colHtml += '<div class="img-msg">';
          if (m.file_exists) {
            colHtml += '<div class="vid-card" data-act="video" data-path="' + vsp + '" data-name="' + vfn + '">' +
              '<img id="' + vidId + '" class="vid-thumb" alt="' + vfn + '" />' +
              '<div class="vid-play-btn"><svg width="46" height="46" viewBox="0 0 24 24" fill="none"><polygon points="8,5 19,12 8,19" fill="#FFFFFF"/></svg></div>' +
              '<div class="vid-meta-pill" id="' + vmetaId + '">' + J.esc(J.fmtSize(m.size) || "视频") + "</div>" +
              "</div>";
            pendingImgs.push({ id: vidId, path: m.saved_path, dim: 480, metaId: vmetaId });
            colHtml += '<div class="sub-acts"><span class="act-link green" data-act="save-img" data-path="' + vsp + '">保存到相册</span>' +
              '<span class="act-link" data-act="video" data-path="' + vsp + '" data-name="' + vfn + '">播放</span></div>';
          } else {
            colHtml += '<div class="img-missing">视频已清理</div>';
          }
          colHtml += "</div>";
        } else if (m.kind === "file" && m.saved_path) {
          var fsp = J.esc(m.saved_path), ffn = J.esc(m.filename || "未命名文件"), ffnDisp = J.softBreakHtml(m.filename || "未命名文件");
          colHtml += '<div class="wx-file-card"><div class="wfc-top"' + (m.file_exists ? (' data-act="file" data-path="' + fsp + '" data-name="' + ffn + '"') : "") + ">" +
            '<div class="wfc-info"><div class="wfc-name">' + ffnDisp + '</div><div class="wfc-size">' + (m.file_exists ? J.esc(J.fmtSize(m.size)) : "文件已清理") + "</div></div>" +
            '<div class="wfc-ico ' + J.fileIconClass(m.filename) + '">' + J.esc(J.extTag(m.filename)) + "</div></div>";
          if (m.file_exists) {
            colHtml += '<div class="wfc-foot"><span class="wfc-brand">会话文件</span><div class="wfc-acts"><span class="act-link green" data-act="save-file" data-path="' + fsp + '">另存到文件</span>' +
              (st.activeThreadId !== "self:baize" ? ('<span class="act-link" data-act="ask-file" data-path="' + fsp + '">问白泽</span>') : "") + "</div></div>";
          }
          colHtml += "</div>";
        } else if (m.kind === "card") {
          var cardObj = null;
          try { cardObj = JSON.parse(m.text || "{}"); } catch (e) {}
          if (cardObj && cardObj.title) {
            var needConfirm = !!(cardObj.requiresOwnerConfirm || cardObj.type === "order_confirm" || cardObj.type === "action_confirm");
            var fHtml = "";
            if (Array.isArray(cardObj.fields)) {
              for (var fi = 0; fi < cardObj.fields.length; fi++) {
                fHtml += '<div style="display:flex;justify-content:space-between;gap:14px;font-size:26px;color:#333;padding:6px 0;border-top:1px solid #f0f0f0"><span style="color:#76767a">' + J.esc(cardObj.fields[fi].label || "") + '</span><span style="font-weight:500;text-align:right">' + J.esc(cardObj.fields[fi].value || "") + "</span></div>";
              }
            }
            var aHtml = "";
            var cid = cardObj.cardId || "";
            var actedRec = (cid && st.actedCards && st.actedCards[cid]) ? st.actedCards[cid] : null;
            var isExpired = !!(cardObj.expiresAt && cardObj.expiresAt > 0 && Math.floor(Date.now() / 1000) > cardObj.expiresAt);
            if (actedRec) {
              aHtml = '<div style="margin-top:14px;padding:14px 18px;border-radius:14px;background:#ecfdf5;color:#047857;font-size:26px;font-weight:600;text-align:center">✓ 已完成：' + J.esc(actedRec.label || actedRec.action_id || "已确认") + "</div>";
            } else if (isExpired) {
              aHtml = '<div style="margin-top:14px;padding:14px 18px;border-radius:14px;background:#f2f2f7;color:#8e8e93;font-size:26px;font-weight:600;text-align:center">卡片已过期 · 请向商号重新备单</div>';
            } else if (Array.isArray(cardObj.actions) && cardObj.actions.length > 0) {
              aHtml += '<div style="display:flex;gap:12px;margin-top:14px;flex-wrap:wrap">';
              for (var ai = 0; ai < cardObj.actions.length; ai++) {
                var ac = cardObj.actions[ai];
                var isPrim = ac.style === "primary";
                aHtml += '<div data-act="card-action" data-card-id="' + J.esc(cid) + '" data-action-id="' + J.esc(ac.id || "") + '" data-action-label="' + J.esc(ac.label || "") + '" data-confirm="' + J.esc(ac.confirmText || (needConfirm ? ("确认执行「" + (ac.label || "") + "」？") : "")) + '" style="flex:1;min-width:160px;text-align:center;padding:16px 18px;border-radius:14px;font-size:27px;font-weight:600;background:' + (isPrim ? "#07c160" : "#f2f2f7") + ";color:" + (isPrim ? "#ffffff" : "#191919") + '">' + J.esc(ac.label || "确认") + "</div>";
              }
              aHtml += "</div>";
            }
            colHtml += '<div style="background:#ffffff;border-radius:20px;padding:22px 24px;min-width:520px;max-width:740px;border:1px solid ' + (needConfirm ? "#f59e0b" : "#e5e5ea") + '">' +
              '<div style="display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:8px"><div style="font-size:30px;font-weight:700;color:#191919">' + J.esc(cardObj.title) + "</div>" +
              (needConfirm ? '<span style="font-size:21px;padding:4px 12px;border-radius:999px;background:#fef3c7;color:#b45309;font-weight:600">需本机确认</span>' : "") + "</div>" +
              (cardObj.summary ? ('<div style="font-size:26px;color:#555;margin-bottom:10px">' + J.esc(cardObj.summary) + "</div>") : "") +
              fHtml + aHtml + "</div>";
          } else {
            colHtml += '<div class="bubble">' + J.formatBubbleHtml(m.text || "") + "</div>";
          }
        } else {
          colHtml += '<div class="bubble">' + J.formatBubbleHtml(m.text || "") + "</div>";
        }

        if (isOut && m.status === "failed") {
          colHtml += '<div style="font-size:24px;color:var(--jm-red);font-weight:600;margin-top:4px">! 发送失败</div>';
        } else if (isOut && m.status === "sending") {
          colHtml += '<div style="font-size:24px;color:var(--jm-dim);margin-top:4px">发送中…</div>';
        }

        parts.push(isOut
          ? ('<div class="m-row out"><div class="m-col">' + colHtml + "</div>" + avHtml + "</div>")
          : ('<div class="m-row in">' + avHtml + '<div class="m-col">' + colHtml + "</div></div>"));
      }
    }

    if (st.sending && st.activeThreadId === "self:baize") {
      parts.push('<div class="m-row in"><div class="m-av" style="background:linear-gradient(145deg,#172b4d,#0b1628)">' + J.baizeEmblemSvg(52) + '</div><div class="m-col"><div class="bubble thinking">白泽思考中…</div></div></div>');
    }

    box.innerHTML = '<div class="msg-inner" id="msgInner">' + parts.join("") + "</div>";
    for (var p = 0; p < pendingImgs.length; p++) {
      J.queueLazyImageById(pendingImgs[p].id, pendingImgs[p].path, pendingImgs[p].dim || 360, scrollBottom ? J.scrollChatToBottom : null, true, pendingImgs[p].metaId || "");
    }
    if (scrollBottom) J.scrollChatToBottom();
    else J.applyChatScroll(st.chatScrollY);
    setTimeout(J.flushMediaQueue, 50);
  };

  J.openThread = function (tid) {
    if (tid === "weixin:unbound") { J.openChannelCodeModal("weixin", true); return; }
    J.closeKbSheet(false);
    J.state.chatScrollY = 0;
    J.state.activeThreadId = tid;
    J.state.lastMsgRenderKey = "";
    J.clearAttachment();
    document.getElementById("plusTray").className = "plus-tray";
    J.setView("chat");
    J.renderChatHeader();
    J.syncComposerButton();
    J.loadMessages(true);
  };

  J.loadMessages = function (scrollBottom) {
    var st = J.state;
    if (!st.activeThreadId || !window.baize) return;
    var tid = st.activeThreadId;
    window.baize.jianmuMessages(tid, 80).then(function (r) {
      if (st.activeThreadId !== tid) return;
      var pending = st.sending ? st.messages.filter(function (m) { return m && String(m.id || "").indexOf("tmp_") === 0; }) : [];
      var fetched = (r && Array.isArray(r.messages)) ? r.messages : [];
      if (pending.length > 0) {
        var lastFetched = fetched.length > 0 ? fetched[fetched.length - 1] : null;
        for (var pi = 0; pi < pending.length; pi++) {
          var pm = pending[pi];
          var already = lastFetched && lastFetched.direction === "out" && (lastFetched.text || "") === (pm.text || "");
          if (!already) fetched.push(pm);
        }
      }
      st.messages = fetched;
      st.actedCards = (r && r.acted_cards && typeof r.acted_cards === "object") ? r.acted_cards : {};
      var latestTs = st.messages.length > 0 ? (st.messages[st.messages.length - 1].ts || 0) : 0;
      if (latestTs > (st.markedReadTs[tid] || 0) && window.baize.jianmuMarkRead) {
        st.markedReadTs[tid] = latestTs;
        window.baize.jianmuMarkRead(tid).catch(function () {});
      }
      J.renderMessages(scrollBottom, false);
    }).catch(function () {});
  };

  J.setAttachment = function (att) {
    J.state.pendingAttach = att;
    var pill = document.getElementById("attachPill");
    if (att) {
      var lbl = att.kind === "video" ? "已选视频：" : (att.kind === "image" ? "已选照片：" : "已选文件：");
      document.getElementById("attachLabel").textContent = lbl + att.name;
      pill.className = "attach-pill show";
    } else {
      pill.className = "attach-pill";
    }
    J.syncComposerButton();
  };

  J.clearAttachment = function () { J.setAttachment(null); };

  J.forwardToBaize = function (path, kind) {
    var prompt = kind === "image" ? "请查看并分析这张图片的内容与关键信息" : "请查看这份文件，总结要点并告诉我是否需要安装或配置";
    J.state.activeThreadId = "self:baize";
    J.setView("chat");
    J.renderChatHeader();
    J.sendMessageText(prompt, { path: path, kind: kind, name: path.split("/").pop() });
  };

  J.sendMessageText = function (text, att) {
    var st = J.state;
    if (!st.activeThreadId || !window.baize || st.sending) return;
    var cleanText = (text || "").trim();
    if (!cleanText && !att) return;
    st.sending = true;
    J.syncComposerButton();
    st.messages.push({
      id: "tmp_" + Date.now(), direction: "out", sender: "我", ts: Math.floor(Date.now() / 1000),
      kind: att ? att.kind : "text", text: cleanText, saved_path: att ? att.path : null,
      filename: att ? att.name : null, file_exists: !!att, status: "sending"
    });
    J.renderMessages(true, true);
    window.baize.jianmuSend(st.activeThreadId, cleanText, att ? att.path : "", att ? att.kind : "").then(function () {
      st.sending = false;
      J.syncComposerButton();
      J.refreshOverview();
      J.loadMessages(true);
    }).catch(function (err) {
      st.sending = false;
      J.syncComposerButton();
      J.toast("发送失败：" + err);
      J.loadMessages(true);
    });
  };

  J.openKbSheet = function (doFocus) {
    if (doFocus === undefined) doFocus = true;
    var st = J.state;
    st.kbSheetOpen = true;
    if (st.kbGuardTimer) { clearTimeout(st.kbGuardTimer); st.kbGuardTimer = null; }
    document.getElementById("plusTray").className = "plus-tray";
    var cw = document.getElementById("composerWrap");
    if (cw) cw.style.bottom = st.kbHeightPx + "px";
    J.scrollChatToBottom();
    if (doFocus) {
      setTimeout(function () {
        var inp = document.getElementById("msgInput");
        try { if (inp) inp.focus(); } catch (e) {}
      }, 20);
      st.kbGuardTimer = setTimeout(function () {
        st.kbGuardTimer = null;
        var inp = document.getElementById("msgInput");
        if (st.kbSheetOpen && inp && document.activeElement !== inp) J.closeKbSheet(false);
      }, 320);
    }
  };

  J.closeKbSheet = function (notifyHost) {
    var st = J.state;
    if (st.kbGuardTimer) { clearTimeout(st.kbGuardTimer); st.kbGuardTimer = null; }
    try { document.getElementById("msgInput").blur(); } catch (e) {}
    var wasOpen = st.kbSheetOpen;
    st.kbSheetOpen = false;
    var cw = document.getElementById("composerWrap");
    if (cw) cw.style.bottom = "0px";
    if (notifyHost && window.baize && window.baize.dismissIme) window.baize.dismissIme();
    J.syncComposerButton();
    if (wasOpen && st.curView === "chat") J.scrollChatToBottom();
    if (st.pendingRefreshAfterKb) {
      st.pendingRefreshAfterKb = false;
      J.refreshOverview();
      if (st.activeThreadId && st.curView === "chat") J.loadMessages(true);
    }
  };

  J.triggerComposerDictation = function () {
    J.openKbSheet(true);
    if (window.baize && window.baize.toggleDictation) {
      setTimeout(function () { window.baize.toggleDictation(); }, 60);
    }
  };

  J.submitComposer = function () {
    var inp = document.getElementById("msgInput");
    var txt = (inp.value || "").trim(), att = J.state.pendingAttach;
    if (!txt && !att) { J.closeKbSheet(true); return; }
    inp.value = "";
    J.closeKbSheet(true);
    J.clearAttachment();
    J.sendMessageText(txt, att);
  };

  J.requestDraftReply = function () {
    var st = J.state;
    if (!st.activeThreadId || st.activeThreadId === "self:baize" || !window.baize) return;
    J.toast("白泽正在拟稿…");
    window.baize.jianmuDraftReply(st.activeThreadId).then(function (r) {
      if (r && r.draft) {
        document.getElementById("msgInput").value = r.draft;
        J.openKbSheet();
        J.toast("草稿已填入");
      }
    }).catch(function (e) { J.toast("拟稿失败：" + e); });
  };
})();
