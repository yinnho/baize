#!/usr/bin/env python3
"""Generate the 4 standalone Research Project mini-apps under seed/ui/apps/.

Single source of truth for:
  - duanju     (短剧研究   → /home/research/duanju)
  - taishigong (太史公     → /home/research/taishigong)
  - shenhua    (白泽神话   → /home/research/baize)
  - bencao     (本草研究   → /home/research/qujiu)
"""

import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
APPS_DIR = ROOT / "seed" / "ui" / "apps"

PROJECTS = [
    {
        "id": "duanju",
        "title": "短剧研究",
        "subtitle": "竖屏短剧题材 · 人设 · 套路 · 分镜军火库",
        "accent": "#db2777",
        "accent_soft": "#fdf2f8",
        "accent_border": "#fbcfe8",
        "accent_dark": "#9d174d",
        "icon_svg": '<rect x="5" y="7" width="22" height="18" rx="4" fill="rgba(255,255,255,0.22)" stroke="#fff" stroke-width="2.2"/><polygon points="14,12 14,20 21,16" fill="#fff"/>',
        "quick_topics": [
            "2026 竖屏爆款短剧新题材与前 3 秒黄金钩子拆解",
            "可灵 / 即梦 AI 漫剧与竖屏分镜提示词实战模板",
            "抖音红果短剧最新分账规则与投流转化复盘",
        ],
        "mock": {
            "archives_total": 1409,
            "done": 1408,
            "dead": 685,
            "db_mb": 102.7,
            "assets_count": 5373,
            "assets_mb": 2340.9,
            "domain_stats": [
                {"label": "角色人设", "value": 37439},
                {"label": "套路梗库", "value": 48208},
                {"label": "剧情模板", "value": 9196},
                {"label": "风格提示", "value": 24724},
            ],
        },
    },
    {
        "id": "taishigong",
        "title": "太史公",
        "subtitle": "《史记》《汉书》史料考据与剧本弹药库",
        "accent": "#b91c1c",
        "accent_soft": "#fef2f2",
        "accent_border": "#fecaca",
        "accent_dark": "#7f1d1d",
        "icon_svg": '<rect x="7" y="5" width="18" height="22" rx="3.5" fill="rgba(255,255,255,0.2)" stroke="#fff" stroke-width="2"/><path d="M12 5 V27 M16 5 V27 M20 5 V27" stroke="rgba(255,255,255,0.6)" stroke-width="1.5"/><path d="M7 12 H25 M7 20 H25" stroke="#fde68a" stroke-width="2.2"/>',
        "quick_topics": [
            "第 1 集「刀环」长安朝堂与官署器物细节考据",
            "司马迁《报任安书》与巫蛊之祸时间线细节复核",
            "汉武帝时期宫廷礼制、服饰与刑狱实景可拍素材",
        ],
        "mock": {
            "archives_total": 847,
            "done": 846,
            "dead": 1127,
            "db_mb": 7.6,
            "assets_count": 1251,
            "assets_mb": 114.0,
            "domain_stats": [
                {"label": "史料档案", "value": 847},
                {"label": "已考题目", "value": 846},
                {"label": "采集史证", "value": 1251},
            ],
        },
    },
    {
        "id": "shenhua",
        "title": "白泽神话",
        "subtitle": "《白泽图》神兽实体 · 源流 · 故事圣经库",
        "accent": "#4f46e5",
        "accent_soft": "#eef2ff",
        "accent_border": "#c7d2fe",
        "accent_dark": "#312e81",
        "icon_svg": '<circle cx="16" cy="18" r="8" fill="rgba(255,255,255,0.2)" stroke="#fff" stroke-width="2.1"/><path d="M11 11 L9 5 L14 8.5 M21 11 L23 5 L18 8.5" stroke="#fde68a" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/><circle cx="13" cy="17.5" r="1.5" fill="#fff"/><circle cx="19" cy="17.5" r="1.5" fill="#fff"/>',
        "quick_topics": [
            "敦煌残卷《白泽精怪图》精怪图谱与可拍造型考据",
            "黄帝东巡遇白泽场景节拍与档案体对话种子",
            "白泽与獬豸、麒麟职能对照及民俗驱邪口述流变",
        ],
        "mock": {
            "archives_total": 856,
            "done": 856,
            "dead": 2661,
            "db_mb": 24.1,
            "assets_count": 1285,
            "assets_mb": 142.0,
            "domain_stats": [
                {"label": "神话实体", "value": 654},
                {"label": "实体故事", "value": 2595},
                {"label": "典籍文献", "value": 154},
            ],
        },
    },
    {
        "id": "bencao",
        "title": "本草研究",
        "subtitle": "植物 · 活性成分 · 提取工艺 · 方剂药理网络",
        "accent": "#059669",
        "accent_soft": "#ecfdf5",
        "accent_border": "#a7f3d0",
        "accent_dark": "#065f46",
        "icon_svg": '<path d="M7 25 C7 13 15 6 25 6 C25 17 19 25 7 25 Z" fill="rgba(255,255,255,0.22)" stroke="#fff" stroke-width="2.1" stroke-linejoin="round"/><path d="M7 25 C12 20 17 15 22 9" stroke="#fff" stroke-width="2" stroke-linecap="round"/>',
        "quick_topics": [
            "2025 版《中国药典》新增植物基原与质量标准变化",
            "岭南特色药用植物活性成分、提取工艺与现代药理证据",
            "经典本草复方配伍机制与临床循证等级梳理",
        ],
        "mock": {
            "archives_total": 1097,
            "done": 1097,
            "dead": 549,
            "db_mb": 25.9,
            "assets_count": 2712,
            "assets_mb": 539.7,
            "domain_stats": [
                {"label": "本草植物", "value": 5263},
                {"label": "活性成分", "value": 12152},
                {"label": "关联方剂", "value": 20},
            ],
        },
    },
]


HTML_TEMPLATE = """<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0, user-scalable=no" />
<title>__TITLE__</title>
<style>
  :root {
    --bg: #f2f2f7;
    --card: #ffffff;
    --ink: #16161a;
    --ink2: #52525b;
    --dim: #8e8e93;
    --line: #e5e5ea;
    --accent: __ACCENT__;
    --accent-soft: __ACCENT_SOFT__;
    --accent-border: __ACCENT_BORDER__;
    --accent-dark: __ACCENT_DARK__;
    --green: #07c160;
    --amber: #d97706;
    --red: #e5484d;
    --blue: #007aff;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; user-select: none; -webkit-tap-highlight-color: transparent; }
  html, body {
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--bg);
    color: var(--ink);
    font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Noto Sans CJK SC", sans-serif;
  }
  .app { width: 100%; height: 100%; position: relative; overflow: hidden; background: var(--bg); }
  .view { display: none; position: absolute; inset: 0; overflow: hidden; background: var(--bg); }
  .view.active { display: block; }

  /* Top Navigation Bar */
  .nav {
    position: absolute;
    top: 0; left: 0; right: 0;
    height: 112px;
    padding: 0 28px;
    background: #ffffff;
    border-bottom: 1px solid var(--line);
    display: flex;
    align-items: center;
    justify-content: space-between;
    z-index: 20;
  }
  .nav-brand { display: flex; align-items: center; gap: 18px; min-width: 0; }
  .nav-ico-box {
    width: 64px; height: 64px;
    border-radius: 18px;
    background: var(--accent);
    display: flex; align-items: center; justify-content: center;
    flex-shrink: 0;
  }
  .nav-title-wrap { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .nav-title { font-size: 42px; font-weight: 700; color: var(--ink); line-height: 1.15; white-space: nowrap; }
  .nav-sub { font-size: 24px; color: var(--dim); white-space: nowrap; overflow: hidden; }
  .nav-btn {
    height: 70px;
    padding: 0 24px;
    border-radius: 18px;
    background: #f2f2f7;
    color: var(--ink);
    font-size: 32px;
    font-weight: 600;
    display: flex; align-items: center; justify-content: center; gap: 8px;
    flex-shrink: 0;
  }
  .nav-back {
    height: 72px;
    padding: 0 20px;
    border-radius: 16px;
    color: var(--accent);
    font-size: 36px;
    font-weight: 600;
    display: flex; align-items: center; gap: 6px;
  }

  /* Custom JS-translated viewport (scrollTop stays 0 for diting safety) */
  .vscroll {
    position: absolute;
    top: 112px; left: 0; right: 0; bottom: 0;
    overflow: hidden;
    background: var(--bg);
    touch-action: none;
  }
  .vinner {
    width: 100%;
    padding: 24px 24px 96px;
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .card {
    background: var(--card);
    border-radius: 26px;
    padding: 28px;
    border: 1px solid rgba(0, 0, 0, 0.05);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  /* Hero Control Card */
  .hero-top { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    padding: 12px 24px;
    border-radius: 999px;
    font-size: 30px;
    font-weight: 700;
  }
  .badge.on { background: rgba(7, 193, 96, 0.14); color: #059669; }
  .badge.off { background: rgba(217, 119, 6, 0.14); color: #b45309; }
  .badge.busy { background: rgba(0, 122, 255, 0.14); color: #0066d6; }
  .b-dot { width: 14px; height: 14px; border-radius: 999px; background: currentColor; flex-shrink: 0; }

  .meta-line { font-size: 28px; color: var(--ink2); line-height: 1.45; }

  .ctrl-row { display: grid; grid-template-columns: 1.35fr 1fr; gap: 16px; }
  .btn-main {
    height: 82px;
    border-radius: 22px;
    font-size: 34px;
    font-weight: 700;
    color: #ffffff;
    display: flex; align-items: center; justify-content: center; gap: 10px;
  }
  .btn-main.start { background: var(--green); }
  .btn-main.stop { background: var(--red); }
  .btn-main.disabled { opacity: 0.55; }
  .btn-sec {
    height: 82px;
    border-radius: 22px;
    background: var(--accent-soft);
    border: 2px solid var(--accent-border);
    color: var(--accent-dark);
    font-size: 32px;
    font-weight: 700;
    display: flex; align-items: center; justify-content: center; gap: 8px;
  }

  .hint-box {
    display: none;
    border-radius: 18px;
    background: #fffbeb;
    border: 1.5px solid #fde68a;
    padding: 20px 22px;
    font-size: 29px;
    line-height: 1.5;
    color: #92400e;
  }
  .hint-box.show { display: block; }

  /* 2x2 KPI Grid */
  .kpi-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  .kpi {
    background: #f8f8fb;
    border: 1px solid #ececf2;
    border-radius: 20px;
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .kpi-lbl { font-size: 27px; color: var(--dim); font-weight: 600; }
  .kpi-val { font-size: 48px; font-weight: 800; color: var(--ink); line-height: 1.1; }
  .kpi-sub { font-size: 25px; color: var(--ink2); }

  /* Domain Stats Strip */
  .dom-strip { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; }
  .dom-strip.cols4 { grid-template-columns: repeat(2, 1fr); }
  .dom-pill {
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    border-radius: 18px;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .dom-lbl { font-size: 25px; color: var(--accent-dark); font-weight: 600; }
  .dom-val { font-size: 38px; font-weight: 800; color: var(--accent); }

  /* Segmented Tabs */
  .tabs {
    background: #e9e9ef;
    border-radius: 20px;
    padding: 7px;
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 6px;
  }
  .tab {
    height: 70px;
    border-radius: 15px;
    font-size: 31px;
    font-weight: 600;
    color: var(--ink2);
    display: flex; align-items: center; justify-content: center;
  }
  .tab.active {
    background: #ffffff;
    color: var(--accent);
    font-weight: 700;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
  }
  .panel { display: none; flex-direction: column; gap: 20px; }
  .panel.active { display: flex; }

  /* Inputs */
  .search-row { display: flex; gap: 12px; align-items: center; }
  .inp-wrap {
    flex: 1;
    min-width: 0;
    background: #f5f5f9;
    border: 1.5px solid var(--line);
    border-radius: 18px;
    padding: 0 22px;
    height: 78px;
    display: flex;
    align-items: center;
  }
  .inp {
    width: 100%;
    height: 100%;
    border: none;
    outline: none;
    background: transparent;
    font-size: 33px;
    color: var(--ink);
    font-family: inherit;
    user-select: text;
  }
  .btn-sm {
    height: 78px;
    padding: 0 28px;
    border-radius: 18px;
    background: var(--accent);
    color: #ffffff;
    font-size: 31px;
    font-weight: 700;
    display: flex; align-items: center; justify-content: center;
    flex-shrink: 0;
  }
  .btn-ghost {
    height: 78px;
    padding: 0 22px;
    border-radius: 18px;
    background: #ebebf0;
    color: var(--ink2);
    font-size: 30px;
    font-weight: 600;
    display: flex; align-items: center; justify-content: center;
    flex-shrink: 0;
  }

  /* Quick Topic Chips */
  .chip-list { display: flex; flex-direction: column; gap: 12px; }
  .chip {
    background: #f8f8fb;
    border: 1.5px solid var(--line);
    border-radius: 18px;
    padding: 18px 22px;
    font-size: 30px;
    color: var(--ink);
    line-height: 1.4;
    display: flex; align-items: center; justify-content: space-between; gap: 14px;
  }
  .chip-tag {
    padding: 6px 16px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 25px;
    font-weight: 700;
    flex-shrink: 0;
  }

  /* Archive & Queue Rows */
  .sec-title { font-size: 34px; font-weight: 700; color: var(--ink); display: flex; align-items: center; justify-content: space-between; }
  .sec-count { font-size: 27px; color: var(--dim); font-weight: 600; }
  .item-list { display: flex; flex-direction: column; gap: 16px; }
  .arch-row {
    background: #f9f9fc;
    border: 1px solid #e9e9f0;
    border-radius: 20px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .arch-meta { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 25px; color: var(--dim); }
  .arch-id {
    padding: 4px 14px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent-dark);
    font-weight: 700;
  }
  .arch-title { font-size: 35px; font-weight: 700; color: var(--ink); line-height: 1.38; word-break: break-word; }
  .arch-prev { font-size: 30px; color: var(--ink2); line-height: 1.5; word-break: break-word; }

  .q-row {
    background: #f9f9fc;
    border: 1px solid #e9e9f0;
    border-radius: 18px;
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .q-text { font-size: 32px; color: var(--ink); line-height: 1.45; word-break: break-word; }
  .q-meta { font-size: 25px; color: var(--dim); display: flex; justify-content: space-between; }
  .q-pill { color: var(--green); font-weight: 700; }

  .empty-txt { font-size: 31px; color: var(--dim); text-align: center; padding: 36px 16px; line-height: 1.5; }

  /* Log & Program Charter */
  .code-box {
    background: #14171f;
    color: #e4e4e7;
    border-radius: 20px;
    padding: 24px;
    font-size: 26px;
    line-height: 1.58;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .prog-box {
    font-size: 31px;
    line-height: 1.65;
    color: var(--ink2);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }

  /* Reader View */
  .reader-title { font-size: 40px; font-weight: 800; color: var(--ink); line-height: 1.35; word-break: break-word; }
  .reader-meta { font-size: 27px; color: var(--dim); line-height: 1.5; word-break: break-word; }
  .reader-body {
    font-size: 34px;
    line-height: 1.72;
    color: var(--ink);
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
</style>
</head>
<body>
<div class="app">

  <!-- VIEW 1: Research Project Workbench -->
  <div class="view active" id="viewMain">
    <div class="nav">
      <div class="nav-brand">
        <div class="nav-ico-box">
          <svg width="38" height="38" viewBox="0 0 32 32" fill="none">__ICON_SVG__</svg>
        </div>
        <div class="nav-title-wrap">
          <div class="nav-title">__TITLE__</div>
          <div class="nav-sub">__SUBTITLE__</div>
        </div>
      </div>
      <div class="nav-btn" id="btnRefresh">
        <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><polyline points="21 3 21 9 15 9"/></svg>
        <span>刷新</span>
      </div>
    </div>

    <div class="vscroll" id="scrollMain">
      <div class="vinner" id="innerMain">

        <!-- Hero Control Card -->
        <div class="card">
          <div class="hero-top">
            <div class="badge off" id="stBadge"><span class="b-dot"></span><span id="stText">读取中…</span></div>
          </div>
          <div class="meta-line" id="metaLine">正在连接本地研究库…</div>
          <div class="ctrl-row">
            <div class="btn-main start" id="btnToggle">开始研究</div>
            <div class="btn-sec" id="btnRunOnce">仅跑一轮</div>
          </div>
          <div class="hint-box" id="emptyQueueHint">
            当前待研队列为 0：请先切到「研究队列」输入新课题或点一条快捷选题，再点「开始研究」或「仅跑一轮」。
          </div>
          <div class="kpi-grid">
            <div class="kpi">
              <div class="kpi-lbl">已归档成果</div>
              <div class="kpi-val" id="kArchives">--</div>
              <div class="kpi-sub" id="kArchivesSub">今日新增 --</div>
            </div>
            <div class="kpi">
              <div class="kpi-lbl">待研究队列</div>
              <div class="kpi-val" id="kPending">--</div>
              <div class="kpi-sub" id="kDoneSub">已完成 -- · 淘汰 --</div>
            </div>
            <div class="kpi">
              <div class="kpi-lbl">研究数据库</div>
              <div class="kpi-val" id="kDb">-- MB</div>
              <div class="kpi-sub" id="kDbSub">总题目 --</div>
            </div>
            <div class="kpi">
              <div class="kpi-lbl">采集附件</div>
              <div class="kpi-val" id="kAssets">--</div>
              <div class="kpi-sub" id="kAssetsSub">占用 -- MB</div>
            </div>
          </div>
          <div class="dom-strip" id="domStrip"></div>
        </div>

        <!-- Tabs -->
        <div class="tabs">
          <div class="tab active" data-tab="archives">最新成果</div>
          <div class="tab" data-tab="queue">研究队列</div>
          <div class="tab" data-tab="meta">日志与纲领</div>
        </div>

        <!-- Tab 1: Archives -->
        <div class="panel active" id="panelArchives">
          <div class="card">
            <div class="search-row">
              <div class="inp-wrap"><input id="inpSearch" class="inp" type="text" placeholder="搜索成果标题或摘要…" /></div>
              <div class="btn-sm" id="btnSearch">搜索</div>
              <div class="btn-ghost" id="btnClearSearch" style="display:none">清空</div>
            </div>
            <div class="sec-title"><span>研究成果列表</span><span class="sec-count" id="archCount"></span></div>
            <div class="item-list" id="archList"><div class="empty-txt">正在加载研究档案…</div></div>
          </div>
        </div>

        <!-- Tab 2: Queue -->
        <div class="panel" id="panelQueue">
          <div class="card">
            <div class="sec-title"><span>添加新研究课题</span></div>
            <div class="search-row">
              <div class="inp-wrap"><input id="inpQuestion" class="inp" type="text" placeholder="输入想让白泽深挖的问题…" /></div>
              <div class="btn-sm" id="btnAddQ">入队</div>
            </div>
            <div class="sec-title" style="font-size:29px;color:var(--ink2)"><span>快捷选题（点选直接入队）</span></div>
            <div class="chip-list" id="quickChips"></div>
          </div>
          <div class="card">
            <div class="sec-title"><span>待研究队列</span><span class="sec-count" id="pendingCount">0 条</span></div>
            <div class="item-list" id="pendingList"><div class="empty-txt">队列为空</div></div>
          </div>
          <div class="card">
            <div class="sec-title"><span>最近已完成题目</span><span class="sec-count" id="doneCount"></span></div>
            <div class="item-list" id="doneList"></div>
          </div>
        </div>

        <!-- Tab 3: Logs & Charter -->
        <div class="panel" id="panelMeta">
          <div class="card">
            <div class="sec-title"><span>最近运行日志</span></div>
            <div class="code-box" id="logBox">暂无日志</div>
          </div>
          <div class="card">
            <div class="sec-title"><span>研究纲领（program.md）</span></div>
            <div class="prog-box" id="progBox">读取中…</div>
          </div>
        </div>

      </div>
    </div>
  </div>

  <!-- VIEW 2: Archive Full-Text Reader -->
  <div class="view" id="viewReader">
    <div class="nav">
      <div class="nav-back" id="btnBackReader">‹ 返回列表</div>
      <div class="nav-title" style="font-size:38px">研究档案全文</div>
      <div style="width:120px"></div>
    </div>
    <div class="vscroll" id="scrollReader">
      <div class="vinner" id="innerReader">
        <div class="card">
          <div class="reader-title" id="rdTitle">读取中…</div>
          <div class="reader-meta" id="rdMeta"></div>
          <div class="reader-body" id="rdBody"></div>
        </div>
      </div>
    </div>
  </div>

</div>

<script>
(function () {
  var PROJECT = __PROJECT_JSON__;
  var snap = null;
  var curTab = "archives";
  var curView = "main";
  var searchQuery = "";
  var busyToggle = false;
  var kbHeightPx = 806;
  var kbOpen = false;

  function toast(m) { if (window.baize && window.baize.toast) window.baize.toast(m); }
  function esc(s) {
    return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function softBreakHtml(s) {
    var clean = String(s || "").replace(/\\u0000/g, "");
    clean = clean.replace(/([\\/._\\-?&=#:%@+,;:])(?=[A-Za-z0-9])/g, "$1\\u0000");
    clean = clean.replace(/[A-Za-z0-9]{14,}/g, function (tok) {
      return tok.replace(/(.{10})(?=.)/g, "$1\\u0000");
    });
    return esc(clean).replace(/\\u0000/g, "<wbr>");
  }
  function fmtNum(n) {
    var v = Number(n || 0);
    if (v >= 10000) return (v / 10000).toFixed(1).replace(/\\.0$/, "") + "万";
    return v.toLocaleString ? v.toLocaleString("en-US") : String(v);
  }

  // Virtual Scroll Controller (scrollTop stays 0 for diting)
  var scrollers = {};
  function bindVScroll(scrollId, innerId) {
    var box = document.getElementById(scrollId);
    var inner = document.getElementById(innerId);
    var st = { box: box, inner: inner, y: 0, dragging: false, moved: false, startY: 0, startScroll: 0, suppressUntil: 0 };
    scrollers[scrollId] = st;
    function maxScroll() {
      var ch = box.clientHeight || 2000;
      var ih = Math.max(inner.offsetHeight || 0, inner.scrollHeight || 0);
      return Math.max(0, ih - ch);
    }
    st.setY = function (ny) {
      st.y = Math.max(0, Math.min(maxScroll(), Math.round(ny)));
      inner.style.marginTop = (-st.y) + "px";
    };
    st.reset = function () { st.setY(0); };
    function evY(e) {
      if (e.touches && e.touches.length) return e.touches[0].clientY;
      if (e.changedTouches && e.changedTouches.length) return e.changedTouches[0].clientY;
      return typeof e.clientY === "number" ? e.clientY : 0;
    }
    function onDown(e) {
      if (st.dragging) return;
      st.dragging = true; st.moved = false; st.startY = evY(e); st.startScroll = st.y;
    }
    function onMove(e) {
      if (!st.dragging) return;
      var dy = evY(e) - st.startY;
      if (Math.abs(dy) > 10) st.moved = true;
      if (st.moved) st.setY(st.startScroll - dy);
    }
    function onUp() {
      if (!st.dragging) return;
      if (st.moved) st.suppressUntil = Date.now() + 250;
      st.dragging = false; st.moved = false;
    }
    box.addEventListener("pointerdown", onDown);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    box.addEventListener("touchstart", onDown);
    box.addEventListener("touchmove", onMove);
    box.addEventListener("touchend", onUp);
    box.addEventListener("mousedown", onDown);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }
  bindVScroll("scrollMain", "innerMain");
  bindVScroll("scrollReader", "innerReader");

  function isSuppressed(scrollId) {
    var st = scrollers[scrollId];
    return st && Date.now() < st.suppressUntil;
  }
  function applyKbPadding() {
    var pad = kbOpen ? (kbHeightPx + 120) + "px" : "96px";
    Object.keys(scrollers).forEach(function (k) {
      scrollers[k].inner.style.paddingBottom = pad;
      scrollers[k].setY(scrollers[k].y);
    });
  }
  function ensureFocusedVisible() {
    var el = document.activeElement;
    if (!el || (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA")) return;
    var st = scrollers[curView === "reader" ? "scrollReader" : "scrollMain"];
    if (!st) return;
    setTimeout(function () {
      var rect = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
      var visBot = (window.innerHeight || 2200) - kbHeightPx - 80;
      if (rect && rect.bottom > visBot) st.setY(st.y + (rect.bottom - visBot) + 40);
    }, 60);
  }

  function setView(v) {
    curView = v;
    document.getElementById("viewMain").className = v === "main" ? "view active" : "view";
    document.getElementById("viewReader").className = v === "reader" ? "view active" : "view";
    if (v === "reader" && scrollers.scrollReader) scrollers.scrollReader.reset();
  }

  function setTab(t) {
    curTab = t;
    var tabs = document.querySelectorAll(".tab");
    for (var i = 0; i < tabs.length; i++) {
      var k = tabs[i].getAttribute("data-tab");
      tabs[i].className = k === t ? "tab active" : "tab";
    }
    document.getElementById("panelArchives").className = t === "archives" ? "panel active" : "panel";
    document.getElementById("panelQueue").className = t === "queue" ? "panel active" : "panel";
    document.getElementById("panelMeta").className = t === "meta" ? "panel active" : "panel";
    if (scrollers.scrollMain) scrollers.scrollMain.setY(scrollers.scrollMain.y);
  }

  function renderQuickChips() {
    var html = "";
    var list = PROJECT.quick_topics || [];
    for (var i = 0; i < list.length; i++) {
      html += '<div class="chip" data-quick-idx="' + i + '"><span>' + esc(list[i]) + '</span><span class="chip-tag">+ 入队</span></div>';
    }
    document.getElementById("quickChips").innerHTML = html;
  }

  function render(d) {
    snap = d || {};
    var running = !!d.running;
    var activeRound = !!d.active_round;
    var q = d.questions || { pending: 0, done: 0, dead: 0, total: 0 };
    var pending = Number(q.pending || 0);

    var badge = document.getElementById("stBadge");
    var txt = document.getElementById("stText");
    var btn = document.getElementById("btnToggle");
    if (activeRound) {
      badge.className = "badge busy";
      txt.textContent = running ? "后台研究中 · 本轮执行中" : "手动单轮执行中…";
    } else if (running) {
      badge.className = pending === 0 ? "badge busy" : "badge on";
      txt.textContent = pending === 0 ? "后台已开启 · 待研队列空" : "后台自动研究中";
    } else {
      badge.className = "badge off";
      txt.textContent = "已暂停（零消耗）";
    }
    btn.className = running ? "btn-main stop" : "btn-main start";
    btn.textContent = running ? "暂停研究" : "开始研究";

    var lastAt = d.last_collected_at ? String(d.last_collected_at).slice(0, 16) : "暂无";
    document.getElementById("metaLine").textContent = "最近归档：" + lastAt + " · 点上方按钮随时启停";

    var hint = document.getElementById("emptyQueueHint");
    hint.className = pending === 0 ? "hint-box show" : "hint-box";

    document.getElementById("kArchives").textContent = fmtNum(d.archives_total || 0);
    document.getElementById("kArchivesSub").textContent = "今日新增 " + (d.archives_today || 0) + " 条";
    document.getElementById("kPending").textContent = String(pending);
    document.getElementById("kDoneSub").textContent = "已完成 " + fmtNum(q.done || 0) + " · 淘汰 " + fmtNum(q.dead || 0);
    document.getElementById("kDb").textContent = (d.db_mb || 0) + " MB";
    document.getElementById("kDbSub").textContent = "总题目 " + fmtNum(q.total || 0);
    document.getElementById("kAssets").textContent = fmtNum(d.assets_count || 0) + " 份";
    document.getElementById("kAssetsSub").textContent = "附件约 " + (d.assets_mb || 0) + " MB";

    var doms = Array.isArray(d.domain_stats) ? d.domain_stats : [];
    var domEl = document.getElementById("domStrip");
    domEl.className = doms.length >= 4 ? "dom-strip cols4" : "dom-strip";
    var dh = "";
    for (var i = 0; i < doms.length; i++) {
      dh += '<div class="dom-pill"><div class="dom-lbl">' + esc(doms[i].label) + '</div><div class="dom-val">' + fmtNum(doms[i].value) + '</div></div>';
    }
    domEl.innerHTML = dh;

    // Archives list
    var archs = Array.isArray(d.recent_archives) ? d.recent_archives : [];
    document.getElementById("archCount").textContent = searchQuery
      ? ("匹配 " + archs.length + " 条")
      : ("最新 " + archs.length + " / " + fmtNum(d.archives_total || 0));
    document.getElementById("btnClearSearch").style.display = searchQuery ? "flex" : "none";
    if (archs.length === 0) {
      document.getElementById("archList").innerHTML = '<div class="empty-txt">' + (searchQuery ? "未搜到匹配成果，试试更短关键词" : "暂无已归档成果") + '</div>';
    } else {
      var ah = "";
      for (var j = 0; j < archs.length; j++) {
        var a = archs[j];
        var dt = String(a.collected_at || "").slice(0, 16);
        var pv = String(a.preview || "").replace(/#+\\s*/g, "").replace(/\\s+/g, " ").trim();
        ah += '<div class="arch-row" data-arch-id="' + esc(a.id) + '">'
          + '<div class="arch-meta"><span class="arch-id">#' + esc(a.id) + '</span><span>' + esc(dt) + ' ›</span></div>'
          + '<div class="arch-title">' + softBreakHtml(a.title || "未命名档案") + '</div>'
          + (pv ? '<div class="arch-prev">' + softBreakHtml(pv) + '</div>' : '')
          + '</div>';
      }
      document.getElementById("archList").innerHTML = ah;
    }

    // Queue list
    var pList = Array.isArray(d.queue_pending) ? d.queue_pending : [];
    document.getElementById("pendingCount").textContent = pList.length + " 条待研";
    if (pList.length === 0) {
      document.getElementById("pendingList").innerHTML = '<div class="empty-txt">当前没有待研究题目——在上方输入新课题或点一条快捷选题即可入队</div>';
    } else {
      var ph = "";
      for (var p = 0; p < pList.length; p++) {
        var item = pList[p];
        ph += '<div class="q-row"><div class="q-text">' + softBreakHtml(item.text) + '</div>'
          + '<div class="q-meta"><span class="q-pill">待研究 · 优先级 ' + esc(item.priority) + '</span><span>' + esc(String(item.created_at || "").slice(0, 16)) + '</span></div></div>';
      }
      document.getElementById("pendingList").innerHTML = ph;
    }

    var dList = Array.isArray(d.queue_recent_done) ? d.queue_recent_done : [];
    document.getElementById("doneCount").textContent = "总完成 " + fmtNum(q.done || 0);
    if (dList.length === 0) {
      document.getElementById("doneList").innerHTML = '<div class="empty-txt">暂无记录</div>';
    } else {
      var qh = "";
      for (var r = 0; r < dList.length; r++) {
        var dq = dList[r];
        qh += '<div class="q-row"><div class="q-text">' + softBreakHtml(dq.text) + '</div>'
          + '<div class="q-meta"><span>已完成</span><span>' + esc(String(dq.updated_at || "").slice(0, 16)) + '</span></div></div>';
      }
      document.getElementById("doneList").innerHTML = qh;
    }

    document.getElementById("logBox").innerHTML = softBreakHtml(d.recent_log || "（暂无运行日志）");
    document.getElementById("progBox").innerHTML = softBreakHtml(d.program_excerpt || "（未找到研究纲领）");
    if (scrollers.scrollMain) scrollers.scrollMain.setY(scrollers.scrollMain.y);
  }

  function load(silent) {
    if (!window.baize || !window.baize.researchSnapshot) {
      render({
        running: false,
        paused: true,
        active_round: false,
        db_mb: PROJECT.mock.db_mb,
        assets_count: PROJECT.mock.assets_count,
        assets_mb: PROJECT.mock.assets_mb,
        archives_total: PROJECT.mock.archives_total,
        archives_today: 0,
        last_collected_at: "2026-10-26 14:21:03",
        questions: { pending: 0, done: PROJECT.mock.done, dead: PROJECT.mock.dead, total: PROJECT.mock.done + PROJECT.mock.dead },
        domain_stats: PROJECT.mock.domain_stats,
        recent_archives: [
          { id: PROJECT.mock.archives_total, title: PROJECT.title + " · 示例最新研究成果", preview: "已暂停待命，打开应用后可随时搜索归档成果、添加新课题或一键启动研究。", collected_at: "2026-10-26 14:21:03" }
        ],
        queue_pending: [],
        queue_recent_done: [],
        recent_log: "已按指令暂停后台研究循环。",
        program_excerpt: PROJECT.subtitle
      });
      return;
    }
    window.baize.researchSnapshot(PROJECT.id, searchQuery).then(render).catch(function (e) {
      if (!silent) toast("读取失败：" + e);
    });
  }

  function openArchive(id) {
    if (!window.baize || !window.baize.researchArchive) return;
    document.getElementById("rdTitle").textContent = "加载档案 #" + id + "…";
    document.getElementById("rdMeta").textContent = "";
    document.getElementById("rdBody").textContent = "";
    setView("reader");
    window.baize.researchArchive(PROJECT.id, id).then(function (row) {
      document.getElementById("rdTitle").innerHTML = softBreakHtml(row.title || ("档案 #" + id));
      var meta = "编号 #" + row.id + " · " + (row.collected_at || "");
      if (row.source_url) meta += "\\n来源：" + row.source_url;
      document.getElementById("rdMeta").innerHTML = softBreakHtml(meta);
      document.getElementById("rdBody").innerHTML = softBreakHtml(row.content || row.summary || "（无正文）");
      if (scrollers.scrollReader) scrollers.scrollReader.reset();
    }).catch(function (e) {
      toast("读取正文失败：" + e);
      setView("main");
    });
  }

  function addQuestion(text) {
    var q = String(text || "").trim();
    if (!q) { toast("请先输入研究课题"); return; }
    if (!window.baize || !window.baize.researchAddQuestion) return;
    window.baize.researchAddQuestion(PROJECT.id, q).then(function () {
      document.getElementById("inpQuestion").value = "";
      toast("已加入待研究队列");
      load(true);
    }).catch(function (e) { toast("加入失败：" + e); });
  }

  // Event Bindings
  document.getElementById("btnRefresh").addEventListener("click", function () { toast("刷新中…"); load(false); });
  document.getElementById("btnBackReader").addEventListener("click", function () { setView("main"); });

  document.getElementById("btnToggle").addEventListener("click", function () {
    if (isSuppressed("scrollMain") || busyToggle || !window.baize || !window.baize.researchToggle) return;
    var next = !(snap && snap.running);
    busyToggle = true;
    window.baize.researchToggle(PROJECT.id, next).then(function () {
      busyToggle = false;
      toast(next ? ("已开启「" + PROJECT.title + "」后台研究") : ("已暂停「" + PROJECT.title + "」"));
      load(true);
    }).catch(function (e) {
      busyToggle = false;
      toast("操作失败：" + e);
    });
  });

  document.getElementById("btnRunOnce").addEventListener("click", function () {
    if (isSuppressed("scrollMain") || !window.baize || !window.baize.researchRunOnce) return;
    window.baize.researchRunOnce(PROJECT.id).then(function () {
      toast("已启动单轮研究，可稍后点刷新看结果");
      setTimeout(function () { load(true); }, 1200);
    }).catch(function (e) { toast(String(e)); });
  });

  document.getElementById("innerMain").addEventListener("click", function (e) {
    if (isSuppressed("scrollMain")) return;
    var t = e.target && e.target.closest ? e.target.closest(".tab") : null;
    if (t) { setTab(t.getAttribute("data-tab")); return; }
    var arch = e.target && e.target.closest ? e.target.closest("[data-arch-id]") : null;
    if (arch) { openArchive(Number(arch.getAttribute("data-arch-id"))); return; }
    var chip = e.target && e.target.closest ? e.target.closest("[data-quick-idx]") : null;
    if (chip) {
      var idx = Number(chip.getAttribute("data-quick-idx"));
      var topic = (PROJECT.quick_topics || [])[idx];
      if (topic) addQuestion(topic);
      return;
    }
  });

  document.getElementById("btnSearch").addEventListener("click", function () {
    if (isSuppressed("scrollMain")) return;
    searchQuery = (document.getElementById("inpSearch").value || "").trim();
    load(false);
  });
  document.getElementById("btnClearSearch").addEventListener("click", function () {
    if (isSuppressed("scrollMain")) return;
    searchQuery = "";
    document.getElementById("inpSearch").value = "";
    load(false);
  });
  document.getElementById("btnAddQ").addEventListener("click", function () {
    if (isSuppressed("scrollMain")) return;
    addQuestion(document.getElementById("inpQuestion").value);
  });

  document.addEventListener("focusin", function () { ensureFocusedVisible(); });
  document.addEventListener("focusout", function () {
    setTimeout(function () {
      var a = document.activeElement;
      if (!a || (a.tagName !== "INPUT" && a.tagName !== "TEXTAREA")) {
        if (kbOpen) { kbOpen = false; applyKbPadding(); }
      }
    }, 80);
  });
  if (window.baize && window.baize.onEvent) {
    window.baize.onEvent(function (type, payload) {
      if (type === "ime_shown") {
        if (payload && typeof payload.height === "number" && payload.height > 200) kbHeightPx = Math.round(payload.height);
        kbOpen = true;
        applyKbPadding();
        ensureFocusedVisible();
      } else if (type === "ime_dismissed") {
        kbOpen = false;
        applyKbPadding();
      }
    });
  }

  renderQuickChips();
  load(false);
})();
</script>
</body>
</html>
"""


def main() -> None:
    for p in PROJECTS:
        out_dir = APPS_DIR / p["id"]
        out_dir.mkdir(parents=True, exist_ok=True)
        meta = {
            "name": p["title"],
            "kind": "flow",
            "icon": p["id"],
            "author": "白泽研究",
        }
        (out_dir / "app.json").write_text(
            json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        proj_js = json.dumps(
            {
                "id": p["id"],
                "title": p["title"],
                "subtitle": p["subtitle"],
                "quick_topics": p["quick_topics"],
                "mock": p["mock"],
            },
            ensure_ascii=False,
        )
        html = (
            HTML_TEMPLATE.replace("__TITLE__", p["title"])
            .replace("__SUBTITLE__", p["subtitle"])
            .replace("__ACCENT__", p["accent"])
            .replace("__ACCENT_SOFT__", p["accent_soft"])
            .replace("__ACCENT_BORDER__", p["accent_border"])
            .replace("__ACCENT_DARK__", p["accent_dark"])
            .replace("__ICON_SVG__", p["icon_svg"])
            .replace("__PROJECT_JSON__", proj_js)
        )
        (out_dir / "index.html").write_text(html, encoding="utf-8")
        print(f"generated {out_dir}/{{app.json,index.html}} ({len(html)} bytes)")


if __name__ == "__main__":
    main()
