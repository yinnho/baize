//! Chinese ASR post-processing (homophone & hotword cleanup, hallucination filter)
//! and TTS pre-processing (long digit-chain expansion, natural clause splitting).

use std::fs;

/// 借鉴 dsh-skydive-win/asr.py 的 SenseVoice 后处理流水线（纯 Rust 零开销）：
/// 1. 剥离 SenseVoice `<|...|>` 标签、句首语气口头禅（嗯/呃/啊/哦/那个/就是）与汉字间误插空格
/// 2. 应用内置高频同音纠偏表 + `/home/ui/voice-hotwords.txt`（支持每行 `错词=正词` 或热词模糊吸附）
pub fn tidy_asr_text(raw: &str) -> String {
    let home = std::env::var("AGINX_HOME")
        .or_else(|_| std::env::var("BAIZE_HOME"))
        .unwrap_or_else(|_| "/home".to_string());
    let custom = std::path::PathBuf::from(home).join("ui/voice-hotwords.txt");
    tidy_asr_text_with_file(raw, Some(&custom))
}

fn tidy_asr_text_with_file(raw: &str, hotwords_path: Option<&std::path::Path>) -> String {
    // 1. 去掉 `<|zh|><|NEUTRAL|><|Speech|>` 等 SenseVoice 内部标签
    let mut s = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(a) = rest.find("<|") {
        s.push_str(&rest[..a]);
        if let Some(b) = rest[a + 2..].find("|>") {
            rest = &rest[a + 2 + b + 2..];
        } else {
            rest = "";
            break;
        }
    }
    s.push_str(rest);

    // 2. 去掉两个汉字之间的多余空格
    let chars: Vec<char> = s.trim().chars().collect();
    let mut compact = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' '
            && i > 0
            && i + 1 < chars.len()
            && is_cjk(chars[i - 1])
            && is_cjk(chars[i + 1])
        {
            continue;
        }
        compact.push(c);
    }

    // 3. 剥离句首口头禅填充词（如「嗯，」「那个，」「呃」）
    let mut text = compact.trim().to_string();
    loop {
        let before = text.clone();
        let trimmed = text.trim_start_matches(['，', ',', '。', '！', '？', '、', '：', ':', ' ']);
        text = trimmed.to_string();
        for head in ["那个", "然后", "就是", "这个", "嗯", "呃", "啊", "哦", "唉", "哎"] {
            if let Some(after) = text.strip_prefix(head) {
                let after_clean = after.trim_start_matches(['，', ',', '。', '！', '？', '、', '：', ':', ' ']);
                // 仅当后面还有实质内容时才剥离句首口头禅，避免把纯单字误删成空串
                if !after_clean.is_empty() {
                    text = after_clean.to_string();
                    break;
                }
            }
        }
        if text == before {
            break;
        }
    }

    // 4. 内置白泽高频同音纠偏（SenseVoice int8 真机实测高频错词）
    const BUILTIN_FIXES: &[(&str, &str)] = &[
        ("百择", "白泽"),
        ("白则", "白泽"),
        ("百泽", "白泽"),
        ("拜泽", "白泽"),
        ("基面", "界面"),
        ("镜面", "界面"),
        ("把姿势放大", "把字号放大"),
        ("把姿势调大", "把字号调大"),
        ("字耗", "字号"),
        ("禅艺大师中", "禅意大时钟"),
        ("禅一档时钟", "禅意大时钟"),
        ("禅意大师中", "禅意大时钟"),
        ("禅意大师钟", "禅意大时钟"),
        ("禅艺大时钟", "禅意大时钟"),
        ("速读游戏", "数独游戏"),
        ("速读小游戏", "数独小游戏"),
        ("速度游戏", "数独游戏"),
        ("速度小游戏", "数独小游戏"),
        ("数读游戏", "数独游戏"),
        ("数读小游戏", "数独小游戏"),
        ("数读有戏", "数独游戏"),
        ("数独有戏", "数独游戏"),
        ("数读", "数独"),
        ("玩速读", "玩数独"),
        ("打开速读", "打开数独"),
        ("开速读", "开数独"),
        ("做速读", "做数独"),
        ("做个速读", "做个数独"),
        ("做一个速读", "做一个数独"),
        ("来局速读", "来局数独"),
        ("那个速读", "那个数独"),
        ("玩速度", "玩数独"),
        ("打开速度", "打开数独"),
        ("开速度", "开数独"),
        ("做个速度", "做个数独"),
        ("做一个速度", "做一个数独"),
        ("已军训", "已就绪"),
        ("赛博监控仓", "赛博监控舱"),
        ("极光生命和", "极光生命核"),
    ];
    for &(wrong, right) in BUILTIN_FIXES {
        if text.contains(wrong) {
            text = text.replace(wrong, right);
        }
    }
    // 4b. 句内含「九宫格」且误识为「速读」/「速度」，或整句仅喊「速读」→「数独」
    if text.contains("九宫格") && (text.contains("速读") || text.contains("速度")) {
        text = text.replace("速读", "数独").replace("速度", "数独");
    }
    let bare = text.trim_end_matches(['。', '？', '！', '，', ',', '.', '!', '?', ' ']);
    if matches!(bare, "速读" | "数读" | "素读") {
        let suffix = &text[bare.len()..];
        text = format!("数独{suffix}");
    }

    // 5. 热词与用户自定义映射（/home/ui/voice-hotwords.txt：每行 `错词=正词` 或单个热词）
    let mut hotwords: Vec<String> = vec![
        "白泽".into(),
        "禅意大时钟".into(),
        "赛博监控舱".into(),
        "极光生命核".into(),
        "常驻对话流".into(),
        "数独游戏".into(),
        "极简晨报".into(),
        "变形换脸".into(),
    ];
    // 同步吸纳用户自定义唤醒词（/home/ui/voice.toml 的 wake_words），确保 3~6 字自定义唤醒词也享受模糊吸附
    if let Some(hw_path) = hotwords_path {
        if let Some(ui_dir) = hw_path.parent() {
            if let Some(home_dir) = ui_dir.parent() {
                let vcfg = crate::wake::VoiceConfig::load(home_dir);
                for w in vcfg.wake_words {
                    if !hotwords.iter().any(|h| h == &w) {
                        hotwords.push(w);
                    }
                }
            }
        }
    }
    if let Some(p) = hotwords_path {
        if let Ok(content) = fs::read_to_string(p) {
            for line in content.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                if let Some((w, r)) = l.split_once('=') {
                    let (w, r) = (w.trim(), r.trim());
                    if !w.is_empty() && !r.is_empty() && text.contains(w) {
                        text = text.replace(w, r);
                    }
                } else if !hotwords.iter().any(|h| h == l) {
                    hotwords.push(l.to_string());
                }
            }
        }
    }

    // 3..=6 字中文热词高相似度窗口吸附（≥75% 字一致且非完全相同，同 dsh-skydive-win nearby）
    for term in hotwords.iter().filter(|t| !t.is_ascii()) {
        let tchars: Vec<char> = term.chars().collect();
        let n = tchars.len();
        if !(3..=6).contains(&n) {
            continue;
        }
        let mut tvec: Vec<char> = text.chars().collect();
        if tvec.len() < n {
            continue;
        }
        for i in 0..=(tvec.len() - n) {
            let win = &tvec[i..i + n];
            if win == tchars.as_slice() || win.iter().any(|c| !is_cjk(*c)) {
                continue;
            }
            let same = win.iter().zip(tchars.iter()).filter(|(a, b)| a == b).count();
            if same * 4 >= n * 3 {
                tvec.splice(i..i + n, tchars.iter().copied());
                text = tvec.into_iter().collect();
                break;
            }
        }
    }

    text
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// sense-voice 在静音/低电平按屏杂音上会幻听出 Oh/The/I/"。"/"嗯。"。
/// 中文机只收下有效汉字或较长文本，并拒收单字语气词杂音幻听。
pub(crate) fn asr_text_ok(text: &str) -> bool {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(c))
        .collect();
    if kept.is_empty() {
        return false;
    }
    let n = kept.chars().count();
    if n <= 3 && kept.is_ascii() {
        return false;
    }
    if n == 1 && matches!(kept.as_str(), "嗯" | "啊" | "哦" | "呃" | "唉" | "唔" | "哼" | "呀" | "嘛") {
        return false;
    }
    true
}

/// TTS 前文本整形：长数字链（电话/IP/日期等，链内总位数 ≥5）展开成空格
/// 分隔的逐位数字。melo 的 number.fst 把 11 位连写当整数读——ASR 回环收据
/// 「13800138000」→「138亿0138000」，连字符/空格分段同病（8000→「八千」）；
/// 空格分隔的 ASCII 数字实测逐位念（回环纯数位、无亿万，2026-09-04）。
/// 短链（≤4 位：数量/年份/小数）保持原样交给前端按数读。
pub(crate) fn expand_digit_chains(text: &str) -> String {
    const SEP: &str = "-. "; // 链内组间分隔：连字符/点/空格
    const MIN_DIGITS: usize = 5;
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // 吞整条链：数字组 (分隔 run + 数字组)*。分隔 run 只有后随数字才算
        // 链内（「第 3 章」的空格不会把 3 和别的数粘起来）。
        let mut j = i;
        let mut groups: Vec<(usize, usize)> = Vec::new();
        loop {
            let gs = j;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            groups.push((gs, j));
            let ss = j;
            while j < chars.len() && SEP.contains(chars[j]) {
                j += 1;
            }
            if !(j < chars.len() && chars[j].is_ascii_digit()) {
                j = ss; // 分隔不属于链，吐回去
                break;
            }
        }
        let total: usize = groups.iter().map(|(a, b)| b - a).sum();
        if total >= MIN_DIGITS {
            // 整链逐位单空格分隔（组界不再多补）
            for &(a, b) in &groups {
                for &c in &chars[a..b] {
                    out.push(c);
                    out.push(' ');
                }
            }
            out.pop(); // 尾随空格
        } else {
            // 短链原样（含组间分隔）—— chars[i..j] 正是整条链的原文跨度
            out.extend(chars[i..j].iter());
        }
        i = j;
    }
    out
}

/// 分句：只在句读（。！？；及 ASCII 对应）切，句 ≥4 字（太短并前句——
/// 放音 <0.5s 会踩接棒宽限期），无标点长段每 60 字硬切，且永不落在数字
/// 链中间（切断 = 两段各自又被前端按整数读）。逗号不是切点——M42e 时为
/// kokoro 慢合成压首响拆得细，melo 常驻后拆太散断语气（用户收据
/// 2026-09-04「不用拆句拆的太散」）。
pub(crate) fn split_clauses(text: &str) -> Vec<String> {
    const MIN: usize = 4;
    const MAX: usize = 60;
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut n = 0;
    for (idx, &ch) in chars.iter().enumerate() {
        cur.push(ch);
        n += 1;
        let stop = matches!(ch, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';');
        let next_digit = chars.get(idx + 1).is_some_and(|c| c.is_ascii_digit());
        if (stop && n >= MIN || n >= MAX) && !next_digit {
            out.push(std::mem::take(&mut cur));
            n = 0;
        }
    }
    if !cur.is_empty() {
        if cur.chars().count() < MIN {
            match out.last_mut() {
                Some(l) => l.push_str(&cur),
                None => out.push(cur),
            }
        } else {
            out.push(cur);
        }
    }
    if out.is_empty() {
        out.push(text.to_string());
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_clauses_punctuation_and_limits() {
        // 句读切句；尾句 3 字 <4 并前句
        assert_eq!(
            split_clauses("已连接无线网络。现在可以开始，对话。"),
            vec!["已连接无线网络。", "现在可以开始，对话。"]
        );
        // 逗号不是切点（melo 常驻后拆散断语气，2026-09-04）——整句一口气
        let cs = split_clauses("无线网络已经连接成功，现在可以。");
        assert_eq!(cs, vec!["无线网络已经连接成功，现在可以。"]);
        // 无标点长段 60 字硬切，内容不丢
        let long = "字".repeat(130);
        let cs = split_clauses(&long);
        assert!(cs.iter().all(|c| c.chars().count() <= 60));
        assert_eq!(cs.concat(), long);
        // 硬切不落数字链中间：链后补刀，链完整进前句或后句
        let t = format!("{}电话{}", "字".repeat(58), "13800138000");
        let cs = split_clauses(&t);
        assert!(cs.iter().all(|c| !c.ends_with(|c: char| c.is_ascii_digit())
            || c.ends_with("13800138000")));
        assert_eq!(cs.concat(), t);
        // 小数点后跟数字不是切点（「3.14」不拦腰断）
        assert_eq!(split_clauses("圆周率是3.14约等于。"), vec!["圆周率是3.14约等于。"]);
        // 空文本给单句（调用方兜底）
        assert_eq!(split_clauses(""), vec![""]);
    }

    #[test]
    fn expand_digit_chains_phone_ip_and_short() {
        // 电话（连字符分段）：总 11 位 ≥5 → 逐位
        assert_eq!(
            expand_digit_chains("TEL 138-0013-8000"),
            "TEL 1 3 8 0 0 1 3 8 0 0 0"
        );
        // 连写
        assert_eq!(
            expand_digit_chains("电话13800138000。"),
            "电话1 3 8 0 0 1 3 8 0 0 0。"
        );
        // IP（点分段，状态查询的话术）
        assert_eq!(
            expand_digit_chains("连上了，地址192.168.0.166。"),
            "连上了，地址1 9 2 1 6 8 0 1 6 6。"
        );
        // 空格分段同样成链
        assert_eq!(
            expand_digit_chains("138 0013 8000"),
            "1 3 8 0 0 1 3 8 0 0 0"
        );
        // 短链不动：数量/年份/小数/版本号交给前端按数读
        assert_eq!(expand_digit_chains("找到3个网络"), "找到3个网络");
        assert_eq!(expand_digit_chains("2026年"), "2026年");
        assert_eq!(expand_digit_chains("3.14"), "3.14");
        assert_eq!(expand_digit_chains("v1.2.3"), "v1.2.3");
        // 「第 3 章」：空格后随数字才算链内，两组不相粘
        assert_eq!(expand_digit_chains("第3章 第5节"), "第3章 第5节");
        // 链前分隔不吞：空格留在原位
        assert_eq!(expand_digit_chains("验证码 654321"), "验证码 6 5 4 3 2 1");
    }

    #[test]
    fn asr_text_ok_keeps_chinese_drops_english_shards() {
        assert!(asr_text_ok("你好。"));
        assert!(asr_text_ok("好"));
        assert!(!asr_text_ok("。"));
        assert!(!asr_text_ok("嗯。"));
        assert!(!asr_text_ok("啊"));
        assert!(!asr_text_ok("I."));
        assert!(!asr_text_ok("Oh."));
        assert!(!asr_text_ok("The."));
        assert!(!asr_text_ok(""));
    }

    #[test]
    fn tidy_asr_text_fixes_homophones_fillers_and_custom_hotwords() {
        let dir = std::env::temp_dir().join(format!("baize-hotwords-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let hw = dir.join("voice-hotwords.txt");
        fs::write(&hw, "# comment\n大纲=太史公大纲\n短剧产线\n").unwrap();

        // Real Pixel 5 SenseVoice slips from 2026-12-26 logs
        assert_eq!(
            tidy_asr_text_with_file("<|zh|><|NEUTRAL|>嗯，把基面换成禅艺大师中。", Some(&hw)),
            "把界面换成禅意大时钟。"
        );
        assert_eq!(
            tidy_asr_text_with_file("那个，做一个速读游戏。", Some(&hw)),
            "做一个数独游戏。"
        );
        // Real Pixel 5 SenseVoice slips from 2026-12-26 20:40 logs ("数独" -> 速度游戏 / 速读 / 数读 / 九宫格...速读)
        assert_eq!(
            tidy_asr_text_with_file("做一个速度游戏。", Some(&hw)),
            "做一个数独游戏。"
        );
        assert_eq!(tidy_asr_text_with_file("速读。", Some(&hw)), "数独。");
        assert_eq!(tidy_asr_text_with_file("数读。", Some(&hw)), "数独。");
        assert_eq!(
            tidy_asr_text_with_file("读就是九宫格小游戏的那个速读。", Some(&hw)),
            "读就是九宫格小游戏的那个数独。"
        );
        assert_eq!(
            tidy_asr_text_with_file("打开速读", Some(&hw)),
            "打开数独"
        );
        // Negative: speed-reading phrase in non-sudoku context must NOT be clobbered
        assert_eq!(
            tidy_asr_text_with_file("切换到速读训练模式", Some(&hw)),
            "切换到速读训练模式"
        );
        assert_eq!(
            tidy_asr_text_with_file("把姿势放大一点点。", Some(&hw)),
            "把字号放大一点点。"
        );
        // Custom mapping + 3/4-char fuzzy hotword snap (3/4 = 75%)
        assert_eq!(
            tidy_asr_text_with_file("看一下大纲和短剧产现", Some(&hw)),
            "看一下太史公大纲和短剧产线"
        );
        // Negative: ordinary unrelated sentence stays untouched
        assert_eq!(
            tidy_asr_text_with_file("今天天津天气怎么样？", Some(&hw)),
            "今天天津天气怎么样？"
        );

        let _ = fs::remove_dir_all(&dir);
    }

}
