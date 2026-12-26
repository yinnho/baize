#!/usr/bin/env python3
"""Generate baize's offline full-sentence Pinyin dictionary (`pinyin-dict.tsv.gz`).

Provenance (100% permissive Apache-2.0 + MIT):
1. AOSP Google Pinyin `rawdict_utf16_65105_freq.txt` (Apache License 2.0):
   55,000+ simplified Chinese characters & phrases with statistical frequencies.
2. Existing `system/crates/term/data/pinyin.tsv` (MIT — mozillazg/pinyin-data + Jun Da):
   guarantees every GB2312 syllable has clean single-character top rankings.
3. Curated modern 2020s daily / tech / baize supplement (MIT — authored in-repo):
   fills modern vocabulary absent from the 2009 AOSP corpus (`白泽`, `微信`, `大模型`, `数独`, etc.).

Every output entry is strictly filtered to GB2312 characters so `agterm-cjk.otf`
can render 100% of candidates without missing-glyph boxes.
"""

from __future__ import annotations

import gzip
import math
import pathlib
import sys
import urllib.request

AOSP_URL = (
    "https://raw.githubusercontent.com/qt/qtvirtualkeyboard/dev/"
    "src/plugins/pinyin/3rdparty/pinyin/data/rawdict_utf16_65105_freq.txt"
)

# Curated modern Chinese + AI + baize high-frequency supplement (word, space-separated pinyin, freq)
MODERN_SUPPLEMENT: list[tuple[str, str, float]] = [
    # baize / device / voice / apps
    ("白泽", "bai ze", 18000.0),
    ("小白泽", "xiao bai ze", 16000.0),
    ("微应用", "wei ying yong", 9000.0),
    ("数独", "shu du", 12000.0),
    ("极速飞车", "ji su fei che", 9000.0),
    ("贪吃蛇", "tan chi she", 8000.0),
    ("俄罗斯方块", "e luo si fang kuai", 8000.0),
    ("五子棋", "wu zi qi", 8000.0),
    ("读晨报", "du chen bao", 9000.0),
    ("晨报", "chen bao", 12000.0),
    ("看状态", "kan zhuang tai", 8000.0),
    ("智能体", "zhi neng ti", 14000.0),
    ("大模型", "da mo xing", 15000.0),
    ("人工智能", "ren gong zhi neng", 14000.0),
    ("机器学习", "ji qi xue xi", 9000.0),
    ("深度学习", "shen du xue xi", 9000.0),
    ("提示词", "ti shi ci", 11000.0),
    ("上下文", "shang xia wen", 10000.0),
    ("知识库", "zhi shi ku", 11000.0),
    ("工作流", "gong zuo liu", 10000.0),
    ("自动化", "zi dong hua", 9000.0),
    ("豆包", "dou bao", 14000.0),
    ("硅基流动", "gui ji liu dong", 10000.0),
    ("深度求索", "shen du qiu suo", 9000.0),
    ("千问", "qian wen", 8000.0),
    ("输入法", "shu ru fa", 16000.0),
    ("全拼", "quan pin", 9000.0),
    ("双拼", "shuang pin", 9000.0),
    ("简拼", "jian pin", 9000.0),
    ("听写", "ting xie", 11000.0),
    ("语音输入", "yu yin shu ru", 12000.0),
    ("语音识别", "yu yin shi bie", 12000.0),
    ("语音听写", "yu yin ting xie", 12000.0),
    ("唤醒词", "huan xing ci", 10000.0),
    ("唤醒", "huan xing", 11000.0),
    ("词库", "ci ku", 10000.0),
    ("键盘", "jian pan", 14000.0),
    ("收起键盘", "shou qi jian pan", 9000.0),
    ("主屏", "zhu ping", 11000.0),
    ("应用桌面", "ying yong zhuo mian", 9000.0),
    ("扫码安装", "sao ma an zhuang", 9500.0),
    ("扫码", "sao ma", 15000.0),
    ("二维码", "er wei ma", 15000.0),
    ("截屏", "jie ping", 12000.0),
    ("截图", "jie tu", 14000.0),
    ("录屏", "lu ping", 10000.0),
    ("浮窗", "fu chuang", 9000.0),
    ("静音", "jing yin", 11000.0),
    ("蓝牙", "lan ya", 12000.0),
    ("热点", "re dian", 12000.0),
    ("无线网", "wu xian wang", 10000.0),
    ("电量", "dian liang", 13000.0),
    ("充电", "chong dian", 13000.0),
    ("亮度", "liang du", 11000.0),
    ("音量", "yin liang", 12000.0),
    ("暗色", "an se", 8000.0),
    ("浅色", "qian se", 8000.0),
    ("深色模式", "shen se mo shi", 9000.0),
    ("禅意", "chan yi", 9000.0),
    # modern daily Chinese & internet apps
    ("微信", "wei xin", 22000.0),
    ("朋友圈", "peng you quan", 14000.0),
    ("公众号", "gong zhong hao", 12000.0),
    ("小程序", "xiao cheng xu", 14000.0),
    ("支付宝", "zhi fu bao", 18000.0),
    ("淘宝", "tao bao", 15000.0),
    ("京东", "jing dong", 14000.0),
    ("拼多多", "pin duo duo", 12000.0),
    ("抖音", "dou yin", 16000.0),
    ("小红书", "xiao hong shu", 14000.0),
    ("快手", "kuai shou", 11000.0),
    ("美团", "mei tuan", 13000.0),
    ("外卖", "wai mai", 15000.0),
    ("快递", "kuai di", 15000.0),
    ("高铁", "gao tie", 15000.0),
    ("地铁", "di tie", 15000.0),
    ("网约车", "wang yue che", 10000.0),
    ("打车", "da che", 13000.0),
    ("导航", "dao hang", 14000.0),
    ("红包", "hong bao", 14000.0),
    ("转账", "zhuan zhang", 13000.0),
    ("付款", "fu kuan", 13000.0),
    ("收款", "shou kuan", 12000.0),
    ("点赞", "dian zan", 13000.0),
    ("转发", "zhuan fa", 13000.0),
    ("评论", "ping lun", 14000.0),
    ("收藏", "shou cang", 13000.0),
    ("关注", "guan zhu", 14000.0),
    ("直播", "zhi bo", 14000.0),
    ("短视频", "duan shi pin", 12000.0),
    ("视频", "shi pin", 18000.0),
    ("奶茶", "nai cha", 13000.0),
    ("咖啡", "ka fei", 14000.0),
    ("火锅", "huo guo", 13000.0),
    ("烧烤", "shao kao", 12000.0),
    ("电动车", "dian dong che", 11000.0),
    ("新能源", "xin neng yuan", 12000.0),
    ("无人机", "wu ren ji", 11000.0),
    ("自媒体", "zi mei ti", 9000.0),
    ("在线", "zai xian", 15000.0),
    ("离线", "li xian", 13000.0),
    ("云端", "yun duan", 11000.0),
    ("本地", "ben di", 15000.0),
    # programming / Linux / engineering
    ("终端", "zhong duan", 14000.0),
    ("开源", "kai yuan", 14000.0),
    ("代码", "dai ma", 17000.0),
    ("编程", "bian cheng", 14000.0),
    ("编译器", "bian yi qi", 10000.0),
    ("编译", "bian yi", 13000.0),
    ("调试", "tiao shi", 13000.0),
    ("部署", "bu shu", 14000.0),
    ("重启", "chong qi", 15000.0),
    ("安装", "an zhuang", 16000.0),
    ("卸载", "xie zai", 13000.0),
    ("升级", "sheng ji", 14000.0),
    ("更新", "geng xin", 16000.0),
    ("同步", "tong bu", 14000.0),
    ("备份", "bei fen", 13000.0),
    ("恢复", "hui fu", 14000.0),
    ("删除", "shan chu", 16000.0),
    ("新建", "xin jian", 14000.0),
    ("修改", "xiu gai", 16000.0),
    ("保存", "bao cun", 16000.0),
    ("退出", "tui chu", 15000.0),
    ("返回", "fan hui", 16000.0),
    ("搜索", "sou suo", 16000.0),
    ("查询", "cha xun", 15000.0),
    ("日志", "ri zhi", 14000.0),
    ("报错", "bao cuo", 13000.0),
    ("接口", "jie kou", 14000.0),
    ("架构", "jia gou", 14000.0),
    ("框架", "kuang jia", 14000.0),
    ("模块", "mo kuai", 13000.0),
    ("进程", "jin cheng", 13000.0),
    ("线程", "xian cheng", 12000.0),
    ("内存", "nei cun", 14000.0),
    ("硬盘", "ying pan", 12000.0),
    ("磁盘", "ci pan", 12000.0),
    ("缓存", "huan cun", 13000.0),
    ("代理", "dai li", 14000.0),
    ("网关", "wang guan", 13000.0),
    ("路由器", "lu you qi", 13000.0),
    ("服务器", "fu wu qi", 15000.0),
    ("数据库", "shu ju ku", 15000.0),
    ("配置文件", "pei zhi wen jian", 11000.0),
    ("环境变量", "huan jing bian liang", 10000.0),
    ("命令行", "ming ling hang", 11000.0),
    ("脚本", "jiao ben", 13000.0),
    ("权限", "quan xian", 14000.0),
    ("认证", "ren zheng", 13000.0),
    ("密钥", "mi yao", 12000.0),
    ("沙箱", "sha xiang", 11000.0),
    ("性能", "xing neng", 14000.0),
    ("优化", "you hua", 15000.0),
    ("重构", "chong gou", 13000.0),
    ("审查", "shen cha", 13000.0),
    ("精简", "jing jian", 12000.0),
    ("测试", "ce shi", 16000.0),
    ("验证", "yan zheng", 14000.0),
    ("提交", "ti jiao", 15000.0),
    ("推送", "tui song", 13000.0),
    ("拉取", "la qu", 11000.0),
    ("分支", "fen zhi", 12000.0),
    ("合并", "he bing", 13000.0),
    # ultra-common conversational expressions
    ("你好", "ni hao", 35000.0),
    ("谢谢", "xie xie", 30000.0),
    ("好的", "hao de", 32000.0),
    ("没问题", "mei wen ti", 20000.0),
    ("怎么样", "zen me yang", 22000.0),
    ("为什么", "wei shen me", 24000.0),
    ("什么", "shen me", 36000.0),
    ("可以", "ke yi", 35000.0),
    ("不行", "bu xing", 20000.0),
    ("帮我", "bang wo", 26000.0),
    ("看一下", "kan yi xia", 22000.0),
    ("试一下", "shi yi xia", 18000.0),
    ("写一个", "xie yi ge", 18000.0),
    ("做一个", "zuo yi ge", 18000.0),
    ("打开", "da kai", 25000.0),
    ("关闭", "guan bi", 22000.0),
    ("今天", "jin tian", 32000.0),
    ("明天", "ming tian", 28000.0),
    ("昨天", "zuo tian", 22000.0),
    ("现在", "xian zai", 32000.0),
    ("天气", "tian qi", 24000.0),
    ("时间", "shi jian", 28000.0),
    ("方案", "fang an", 22000.0),
    ("需要", "xu yao", 30000.0),
    ("觉得", "jue de", 26000.0),
    ("理解", "li jie", 22000.0),
    ("明白", "ming bai", 22000.0),
    ("确认", "que ren", 20000.0),
    ("继续", "ji xu", 24000.0),
    ("开始", "kai shi", 26000.0),
    ("完成", "wan cheng", 24000.0),
    ("成功", "cheng gong", 24000.0),
    ("失败", "shi bai", 20000.0),
    ("问题", "wen ti", 30000.0),
    ("原因", "yuan yin", 24000.0),
    ("手机", "shou ji", 28000.0),
    ("电脑", "dian nao", 24000.0),
    ("系统", "xi tong", 28000.0),
    ("界面", "jie mian", 22000.0),
    ("功能", "gong neng", 25000.0),
    ("效果", "xiao guo", 22000.0),
    ("速度", "su du", 22000.0),
]


def is_gb2312(s: str) -> bool:
    try:
        s.encode("gb2312")
        return True
    except UnicodeEncodeError:
        return False


def quantize_weight(freq: float) -> int:
    return max(1, int(round(math.log2(max(freq, 0.5) + 1.0) * 100.0)))


def main() -> int:
    repo = pathlib.Path(__file__).resolve().parents[1]
    data_dir = repo / "crates" / "term" / "data"
    single_tsv = data_dir / "pinyin.tsv"
    out_gz = data_dir / "pinyin-dict.tsv.gz"

    src_path = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path("/tmp/test-aosp-dict.txt")
    if not src_path.is_file():
        print(f"Downloading AOSP Google Pinyin dictionary to {src_path} ...")
        urllib.request.urlretrieve(AOSP_URL, src_path)

    # Map (pinyin, word) -> max weight
    entries: dict[tuple[str, str], int] = {}

    # 1. Load AOSP Apache-2.0 65,105 frequency table (GB2312 simplified only)
    aosp_text = src_path.read_bytes().decode("utf-16")
    for line in aosp_text.splitlines():
        parts = line.strip().split()
        if len(parts) < 4:
            continue
        word, freq_s, flag = parts[0], parts[1], parts[2]
        if flag != "0" or not is_gb2312(word):
            continue
        syls = [s.lower().replace("u:", "v") for s in parts[3:]]
        if len(syls) != len(word) or not all(s.isalpha() and s.isascii() for s in syls):
            continue
        py = " ".join(syls)
        w = quantize_weight(float(freq_s))
        key = (py, word)
        if w > entries.get(key, 0):
            entries[key] = w

    # 2. Ensure every single-character reading in MIT pinyin.tsv is covered cleanly
    if single_tsv.is_file():
        for line in single_tsv.read_text(encoding="utf-8").splitlines():
            if "\t" not in line:
                continue
            syl, chars = line.split("\t", 1)
            syl = syl.strip()
            for rank, ch in enumerate(chars.strip()):
                if not is_gb2312(ch):
                    continue
                # Gentle floor weight preserving Jun Da ordering for missing/low single chars
                floor_w = max(50, 950 - rank * 55)
                key = (syl, ch)
                if floor_w > entries.get(key, 0):
                    entries[key] = floor_w

    # 3. Merge curated modern Chinese / AI / baize supplement
    for word, py, freq in MODERN_SUPPLEMENT:
        if not is_gb2312(word):
            continue
        key = (py, word)
        w = quantize_weight(freq)
        if w > entries.get(key, 0):
            entries[key] = w

    # Group by pinyin sorted descending by weight, capping noisy tails
    by_py: dict[str, list[tuple[int, str]]] = {}
    for (py, word), w in entries.items():
        by_py.setdefault(py, []).append((w, word))

    rows: list[str] = []
    single_n = 0
    phrase_n = 0
    for py in sorted(by_py.keys()):
        items = sorted(by_py[py], key=lambda t: (-t[0], t[1]))
        cap = 48 if " " not in py else 12
        for w, word in items[:cap]:
            rows.append(f"{py}\t{word}\t{w}")
            if " " not in py:
                single_n += 1
            else:
                phrase_n += 1

    raw = ("\n".join(rows) + "\n").encode("utf-8")
    # Deterministic gzip header (mtime=0) so regenerated artifact is bit-identical
    gz_bytes = gzip.compress(raw, compresslevel=9, mtime=0)
    out_gz.write_bytes(gz_bytes)
    print(
        f"Wrote {out_gz}: {len(rows)} entries ({single_n} single, {phrase_n} phrases), "
        f"raw={len(raw)/1024:.1f} KB, gz={len(gz_bytes)/1024:.1f} KB"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
