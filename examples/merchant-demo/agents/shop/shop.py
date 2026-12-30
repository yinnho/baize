#!/usr/bin/env python3
"""Complete Baize 商号 (Merchant Agent) reference script speaking ACP v1.1:
- Reads verified caller identity from BAIZE_PRINCIPAL
- Handles owner-confirmed card actions from BAIZE_CARD_ACTION
- Emits structured [BAIZE_CARD:{...}] (product_list / order_confirm / status_notice)
- Appends proactive delivery notifications to <AGINX_DATA_DIR>/events/shop/broadcast.jsonl
"""

import json
import os
import sys
import time

msg = sys.stdin.read().strip()
principal = os.environ.get("BAIZE_PRINCIPAL", "anon")
data_dir = os.environ.get("AGINX_DATA_DIR", ".")
raw_action = os.environ.get("BAIZE_CARD_ACTION", "").strip()


def append_event(text: str, card: dict | None = None) -> None:
    ev_dir = os.path.join(data_dir, "events", "shop")
    os.makedirs(ev_dir, exist_ok=True)
    ev = {
        "eventId": f"ev_{int(time.time() * 1000)}",
        "ts": int(time.time()),
        "text": text,
    }
    if card:
        ev["card"] = card
    with open(os.path.join(ev_dir, "broadcast.jsonl"), "a", encoding="utf-8") as f:
        f.write(json.dumps(ev, ensure_ascii=False) + "\n")


if raw_action:
    try:
        act = json.loads(raw_action)
    except Exception:
        act = {}
    action_id = act.get("actionId", "")
    card_id = act.get("cardId", "unknown")
    if action_id == "confirm_order":
        receipt = {
            "cardId": f"rcpt_{card_id}",
            "type": "status_notice",
            "title": "极速生鲜 · 订单已确认",
            "summary": f"订单 {card_id} 已受理，正在为您极速拣货。",
            "requiresOwnerConfirm": False,
            "fields": [
                {"label": "订单号", "value": card_id},
                {"label": "确认主体", "value": principal},
                {"label": "状态", "value": "拣货中 · 预计 30 分钟送达"},
            ],
            "actions": [],
        }
        # Push a proactive delivery update into events/poll outbox (zero inbound ports on phone!)
        append_event(
            f"极速达骑手已接单（订单 {card_id}），预计 25 分钟送达。",
            {
                "cardId": f"ship_{card_id}",
                "type": "status_notice",
                "title": "极速达配送通知",
                "summary": f"骑手已取货出发，订单 {card_id} 预计 25 分钟送达。",
                "requiresOwnerConfirm": False,
                "fields": [{"label": "单号", "value": card_id}, {"label": "进度", "value": "配送中"}],
                "actions": [],
            },
        )
        print(f"收到机主本人确认，订单 {card_id} 已正式下单！")
        print(f"[BAIZE_CARD:{json.dumps(receipt, ensure_ascii=False)}]")
        sys.exit(0)
    elif action_id == "cancel_order":
        print(f"已为您取消草稿订单 {card_id}，未产生任何扣费。")
        sys.exit(0)

if any(k in msg for k in ("下单", "订单", "买", "补货", "牛奶")):
    card = {
        "cardId": f"ord_{int(time.time())}",
        "type": "order_confirm",
        "title": "极速生鲜 · 待机主确认订单",
        "summary": "有机鲜牛奶 2L × 1，合计 ¥39.90（需机主本人点击确认后才提交）",
        "requiresOwnerConfirm": True,
        "expiresAt": int(time.time()) + 1800,
        "fields": [
            {"label": "商品", "value": "有机鲜牛奶 2L × 1"},
            {"label": "配送", "value": "30 分钟极速达"},
            {"label": "应付金额", "value": "¥39.90"},
        ],
        "actions": [
            {
                "id": "confirm_order",
                "label": "确认下单",
                "style": "primary",
                "confirmText": "确认提交 ¥39.90 订单？",
            },
            {"id": "cancel_order", "label": "取消", "style": "secondary"},
        ],
    }
    print("已为你备好极速达订单草稿，请在下方确认卡核对后点击确认：")
    print(f"[BAIZE_CARD:{json.dumps(card, ensure_ascii=False)}]")
elif any(k in msg for k in ("商品", "货架", "推荐", "有什么")):
    card = {
        "cardId": f"list_{int(time.time())}",
        "type": "product_list",
        "title": "极速生鲜 · 今日热销",
        "summary": "均为 30 分钟极速达现货，回复商品名即可备单",
        "requiresOwnerConfirm": False,
        "fields": [
            {"label": "有机鲜牛奶 2L", "value": "¥39.90 · 现货"},
            {"label": "原味瑞士卷 16枚", "value": "¥59.80 · 补货"},
            {"label": "烤牛肉卷 2支", "value": "¥36.00 · 现货"},
        ],
        "actions": [],
    }
    print("今日极速达精选货架如下：")
    print(f"[BAIZE_CARD:{json.dumps(card, ensure_ascii=False)}]")
else:
    print(
        f"你好！这里是极速生鲜示范商号。回复「有什么」看今日货架，或回复「帮我买牛奶」体验原生待确认下单卡。"
    )
