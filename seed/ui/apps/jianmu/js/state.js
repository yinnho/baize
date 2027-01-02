/* 建木 Stage 3 — Shared App State, Text Formatters & Lazy Media Queue */
(function () {
  var J = (window.Jianmu = window.Jianmu || {});

  J.state = {
    overview: null,
    busSeq: 0,
    curTab: "msgs",
    curView: "main",
    activeThreadId: null,
    messages: [],
    actedCards: {},
    sending: false,
    pendingAttach: null,
    pickTab: "photos",
    mediaCache: {},
    qrPollTimer: null,
    lastQrSvg: "",
    activeCodeChannelId: "weixin",
    activeMgrChannelId: "weixin",
    handledQrTs: 0,
    removeArmed: false,
    clearArmed: false,
    chatMediaItems: [],
    chatMediaTab: "image",
    chatMediaReturnView: "info",
    initialAutoOpened: false,
    kbSheetOpen: false,
    kbHeightPx: 806,
    chatScrollY: 0,
    chatDragActive: false,
    chatDragMoved: false,
    chatDragStartY: 0,
    chatDragStartScroll: 0,
    chatSuppressClickUntil: 0,
    pendingRefreshAfterKb: false,
    lastMsgRenderKey: "",
    markedReadTs: {},
    kbGuardTimer: null
  };

  J.esc = function (s) {
    return String(s || "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  };

  J.stripMdPreview = function (s) {
    return String(s || "")
      .replace(/\*\*([^*]+)\*\*/g, "$1")
      .replace(/`([^`]+)`/g, "$1")
      .replace(/^#+\s+/gm, "")
      .replace(/\s+/g, " ")
      .trim();
  };

  J.softBreakHtml = function (s) {
    var clean = String(s || "").replace(/\u0000/g, "");
    clean = clean.replace(/([\/._\-?&=:;+])(?=[A-Za-z0-9])/g, "$1\u0000");
    clean = clean.replace(/[A-Za-z0-9]{14,}/g, function (tok) {
      return tok.replace(/([A-Za-z0-9]{10})(?=[A-Za-z0-9])/g, "$1\u0000");
    });
    return J.esc(clean).replace(/\u0000/g, "<wbr>");
  };

  function formatInlineSegment(seg) {
    var h = J.softBreakHtml(seg || "");
    h = h.replace(/(^|\n)#{1,4}\s+([^\n]+)/g, "$1<strong>$2</strong>");
    h = h.replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>");
    h = h.replace(/`([^`\n]+)`/g, "<code>$1</code>");
    h = h.replace(/(^|\n)[-*]\s+/g, "$1• ");
    h = h.replace(/\n{2,}/g, '<span class="b-pbreak"></span>');
    return h;
  }

  J.formatBubbleHtml = function (s) {
    var raw = String(s || "").replace(/\r\n/g, "\n").replace(/^\n+|\n+$/g, "");
    var out = [], re = /```[^\n]*\n([\s\S]*?)```/g, last = 0, m;
    while ((m = re.exec(raw)) !== null) {
      if (m.index > last) out.push(formatInlineSegment(raw.slice(last, m.index).replace(/\n+$/g, "")));
      out.push('<div class="b-pre">' + J.softBreakHtml((m[1] || "").replace(/\n+$/g, "")) + "</div>");
      last = re.lastIndex;
    }
    if (last < raw.length) {
      var tail = raw.slice(last);
      if (last > 0) tail = tail.replace(/^\n+/g, "");
      out.push(formatInlineSegment(tail));
    }
    return out.join("");
  };

  J.fmtSize = function (n) {
    if (!n || n <= 0) return "";
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KB";
    return (n / (1024 * 1024)).toFixed(2) + " MB";
  };

  J.fmtDur = function (secs) {
    var s = Math.floor(Number(secs) || 0);
    if (s <= 0) return "";
    var m = Math.floor(s / 60), r = s % 60;
    return m + ":" + (r < 10 ? "0" : "") + r;
  };

  J.fmtTime = function (ts, shortOnly) {
    if (!ts) return "";
    var d = new Date((ts + 8 * 3600) * 1000);
    var now = new Date(Date.now() + 8 * 3600 * 1000);
    var hh = String(d.getUTCHours()).padStart(2, "0");
    var mm = String(d.getUTCMinutes()).padStart(2, "0");
    if (d.getUTCDate() === now.getUTCDate() && d.getUTCMonth() === now.getUTCMonth()) return hh + ":" + mm;
    var md = (d.getUTCMonth() + 1) + "月" + d.getUTCDate() + "日";
    return shortOnly ? md : (md + " " + hh + ":" + mm);
  };

  J.extTag = function (name) {
    var s = String(name || ""), dot = s.lastIndexOf(".");
    return (dot < 0 || dot >= s.length - 1) ? "FILE" : s.slice(dot + 1, dot + 5).toUpperCase();
  };

  J.fileIconClass = function (name) {
    var l = String(name || "").toLowerCase();
    if (l.endsWith(".pdf")) return "pdf";
    if (l.endsWith(".doc") || l.endsWith(".docx") || l.endsWith(".txt") || l.endsWith(".md") || l.endsWith(".pptx")) return "doc";
    if (l.endsWith(".xls") || l.endsWith(".xlsx") || l.endsWith(".csv")) return "sheet";
    if (l.indexOf("auth") >= 0 || l.indexOf("token") >= 0 || l.endsWith(".pem") || l.endsWith(".key") || l.endsWith(".env")) return "cred";
    if (l.endsWith(".json") || l.endsWith(".rs") || l.endsWith(".py") || l.endsWith(".js") || l.endsWith(".sh") || l.endsWith(".toml")) return "code";
    return "";
  };

  J.toast = function (m) {
    if (window.baize && window.baize.toast) window.baize.toast(m);
  };

  var mediaQueue = [], mediaQueueActive = false, mediaQueueGen = 0;

  J.resetMediaQueue = function () {
    mediaQueueGen++;
    mediaQueue = [];
    mediaQueueActive = false;
  };

  function drainMediaQueue(gen) {
    if (gen !== mediaQueueGen) return;
    if (mediaQueue.length === 0) { mediaQueueActive = false; return; }
    mediaQueueActive = true;
    var job = mediaQueue.shift();
    var el = job && job.imgId ? document.getElementById(job.imgId) : null;
    if (!el) { setTimeout(function () { drainMediaQueue(gen); }, 10); return; }
    var ck = job.path + "@" + (job.dim || 360);
    if (J.state.mediaCache[ck]) {
      var cached = J.state.mediaCache[ck];
      el.src = typeof cached === "string" ? cached : cached.url;
      if (job.metaId && cached && cached.dur > 0) {
        var mb0 = document.getElementById(job.metaId);
        if (mb0) mb0.textContent = J.fmtDur(cached.dur);
      }
      if (job.onDone) job.onDone();
      setTimeout(function () { drainMediaQueue(gen); }, 35);
      return;
    }
    window.baize.mediaRead(job.path, job.dim || 360).then(function (r) {
      if (gen !== mediaQueueGen) return;
      var targetEl = document.getElementById(job.imgId);
      if (r && r.data_url && targetEl) {
        J.state.mediaCache[ck] = { url: r.data_url, dur: Number(r.duration_secs) || 0 };
        targetEl.src = r.data_url;
        if (job.metaId && r.duration_secs > 0) {
          var mb = document.getElementById(job.metaId);
          if (mb) mb.textContent = J.fmtDur(r.duration_secs);
        }
        if (job.onDone) setTimeout(job.onDone, 30);
      }
      setTimeout(function () { drainMediaQueue(gen); }, 70);
    }).catch(function () {
      if (gen === mediaQueueGen) setTimeout(function () { drainMediaQueue(gen); }, 70);
    });
  }

  J.queueLazyImageById = function (imgId, path, dim, onDone, front, metaId) {
    if (!path || !window.baize) return;
    var job = { imgId: imgId, path: path, dim: dim || 360, onDone: onDone, metaId: metaId || "" };
    if (front) mediaQueue.unshift(job);
    else mediaQueue.push(job);
  };

  J.flushMediaQueue = function () {
    if (!mediaQueueActive && mediaQueue.length > 0) drainMediaQueue(mediaQueueGen);
  };
})();
