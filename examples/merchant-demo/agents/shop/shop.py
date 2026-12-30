#!/usr/bin/env python3
"""Minimal Baize 商号 (Merchant Agent) demo script speaking ACP v1.1 stdout + [BAIZE_CARD]."""

import json
import sys
import time

msg = sys.stdin.read().strip()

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
else:
    print(f"你好！这里是极速生鲜示范商号。收到你的消息「{msg[:40]}」，回复「帮我买牛奶」可体验原生待确认下单卡。")
