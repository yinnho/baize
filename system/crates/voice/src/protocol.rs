//! Offline deterministic voice command router for `aginx-voice`.
//!
//! Pure logic, zero I/O: routes offline survival commands (network check, status,
//! passphrase-gated reboot/poweroff, speak-last-reply) locally and forwards free-form
//! utterances to `Act::Chat` (Phone Shell / `aginx-agent`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetState {
    Up,
    ConfFail,
    NoConf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Poweroff,
    Reboot,
}

impl PowerAction {
    pub fn verb(&self) -> &'static str {
        match self {
            PowerAction::Poweroff => "关机",
            PowerAction::Reboot => "重启",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ev {
    Heard(String),
    Tick(u32),
    NetState(NetState),
    JoinDone(Result<String, String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    NetConnect,
    #[allow(dead_code)]
    Join { ssid: String, psk: String },
    Status,
    PowerExec { action: PowerAction },
    Chat(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Say(String),
    Speak(String),
    Act(Act),
}

pub const POWER_WAIT_MS: u32 = 30_000;
pub const POWER_TRIES: u8 = 3;

struct PowerWait {
    action: PowerAction,
    tries: u8,
    waited_ms: u32,
}

pub struct Vm {
    lines: Vec<(bool, String)>,
    front: bool,
    phone_ui: bool,
    power_key: Option<String>,
    power_wait: Option<PowerWait>,
}

impl Vm {
    pub fn new() -> Vm {
        Vm {
            lines: Vec::new(),
            front: false,
            phone_ui: false,
            power_key: None,
            power_wait: None,
        }
    }

    pub fn with_front() -> Vm {
        Vm {
            front: true,
            ..Vm::new()
        }
    }

    pub fn set_phone_ui(&mut self, active: bool) {
        self.phone_ui = active;
        if active {
            self.front = true;
        }
    }

    pub fn with_power_key(mut self, key: Option<String>) -> Vm {
        self.power_key = key.filter(|k| !k.is_empty());
        self
    }

    #[cfg(test)]
    pub fn state_name(&self) -> &'static str {
        if self.power_wait.is_some() {
            "powerwait"
        } else {
            "idle"
        }
    }

    pub fn inject_say(&mut self, s: &str) -> Out {
        self.lines.push((false, s.to_string()));
        self.trim_lines();
        Out::Say(s.to_string())
    }

    fn say(&mut self, outs: &mut Vec<Out>, s: &str) {
        self.lines.push((false, s.to_string()));
        self.trim_lines();
        outs.push(Out::Say(s.to_string()));
    }

    fn say_loud(&mut self, outs: &mut Vec<Out>, s: &str) {
        self.lines.push((false, s.to_string()));
        self.trim_lines();
        outs.push(Out::Speak(s.to_string()));
    }

    fn heard_line(&mut self, s: &str) {
        self.lines.push((true, s.to_string()));
        self.trim_lines();
    }

    fn trim_lines(&mut self) {
        while self.lines.len() > 8 {
            self.lines.remove(0);
        }
    }

    pub fn step(&mut self, ev: Ev) -> Vec<Out> {
        let mut outs = Vec::new();
        match ev {
            Ev::Heard(raw) => {
                let text = norm(&raw);
                if text.is_empty() {
                    self.say(&mut outs, "没听清，请再说一次。");
                    return outs;
                }
                if is_cancel(&text) {
                    self.power_wait = None;
                    self.heard_line(&raw);
                    self.say(&mut outs, "已取消。");
                    return outs;
                }
                if is_speak_request(&text) {
                    self.heard_line(&raw);
                    match self.lines.iter().rev().find(|(u, _)| !u) {
                        Some((_, s)) => outs.push(Out::Speak(s.clone())),
                        None => self.say_loud(&mut outs, "我还没说过话。"),
                    }
                    return outs;
                }
                if self.power_wait.is_some() {
                    self.step_power(&text, &mut outs);
                    return outs;
                }
                self.heard_line(&raw);
                self.step_idle(&text, &mut outs);
            }
            Ev::Tick(ms) => {
                if let Some(pw) = &mut self.power_wait {
                    pw.waited_ms = pw.waited_ms.saturating_add(ms);
                    if pw.waited_ms >= POWER_WAIT_MS {
                        self.power_wait = None;
                        self.say(&mut outs, "太久没说口令，已取消。");
                    }
                }
            }
            Ev::NetState(ns) => match ns {
                NetState::Up => {
                    if self.phone_ui {
                        self.say_loud(&mut outs, "网络已连接。");
                    } else {
                        self.say(&mut outs, "网已连。");
                    }
                }
                NetState::ConfFail | NetState::NoConf => {
                    let msg = "无线未连接，请在桌面扫码连网。";
                    if self.phone_ui {
                        self.say_loud(&mut outs, msg);
                    } else {
                        self.say(&mut outs, msg);
                    }
                }
            },
            Ev::JoinDone(r) => match r {
                Ok(ip) => {
                    let msg = format!("连上了，地址{ip}。");
                    if self.phone_ui {
                        self.say_loud(&mut outs, &msg);
                    } else {
                        self.say(&mut outs, &msg);
                    }
                }
                Err(e) => {
                    let msg = format!("没连上，{e}。再说连网重试。");
                    if self.phone_ui {
                        self.say_loud(&mut outs, &msg);
                    } else {
                        self.say(&mut outs, &msg);
                    }
                }
            },
        }
        outs
    }

    fn step_power(&mut self, text: &str, outs: &mut Vec<Out>) {
        let pw = self.power_wait.take().expect("step_power: no PowerWait");
        if self.power_key.as_deref() == Some(text) {
            self.say_loud(outs, &format!("口令正确，正在{}。", pw.action.verb()));
            outs.push(Out::Act(Act::PowerExec { action: pw.action }));
        } else if pw.tries + 1 >= POWER_TRIES {
            self.say_loud(outs, "口令三次不对，已取消。");
        } else {
            self.power_wait = Some(PowerWait {
                tries: pw.tries + 1,
                ..pw
            });
            self.say_loud(outs, "口令不对，再说一次。");
        }
    }

    fn step_idle(&mut self, text: &str, outs: &mut Vec<Out>) {
        if is_wifi(text) {
            self.say(outs, "看一下网络。");
            outs.push(Out::Act(Act::NetConnect));
        } else if !self.phone_ui && is_status(text) {
            self.say(outs, "看一下。");
            outs.push(Out::Act(Act::Status));
        } else if is_shutdown(text) || is_reboot(text) {
            let action = if is_shutdown(text) {
                PowerAction::Poweroff
            } else {
                PowerAction::Reboot
            };
            match self.power_key {
                Some(_) => {
                    self.power_wait = Some(PowerWait {
                        action,
                        tries: 0,
                        waited_ms: 0,
                    });
                    self.say_loud(outs, "请说口令。");
                }
                None => {
                    self.say(
                        outs,
                        &format!("{}需要口令，口令还没设置。", action.verb()),
                    );
                }
            }
        } else if !self.phone_ui && is_hello(text) {
            self.say(outs, "我在。");
        } else if !self.phone_ui && is_help(text) {
            self.say(outs, "我可以帮你查网络、关机、重启，或直接对话。");
        } else if self.front {
            outs.push(Out::Act(Act::Chat(text.to_string())));
        } else {
            self.say(outs, "没听懂，请再说一次。");
        }
    }
}

pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let ch = match ch as u32 {
            0xFF01..=0xFF5E => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            0x3000 => ' ',
            _ => ch,
        };
        if ch.is_whitespace() {
            continue;
        }
        if matches!(
            ch,
            '。' | '，'
                | '、'
                | '！'
                | '？'
                | '：'
                | '；'
                | '…'
                | '—'
                | '·'
                | '“'
                | '”'
                | '‘'
                | '’'
                | '（'
                | '）'
                | '《'
                | '》'
                | ','
                | '.'
                | '!'
                | '?'
                | ':'
                | ';'
                | '-'
                | '_'
                | '\''
                | '"'
                | '('
                | ')'
                | '<'
                | '>'
                | '+'
                | '='
                | '*'
                | '&'
                | '#'
                | '@'
                | '$'
                | '%'
                | '|'
                | '\\'
                | '/'
                | '['
                | ']'
                | '{'
                | '}'
                | '^'
                | '~'
                | '`'
        ) {
            continue;
        }
        out.push(ch);
    }
    out
}

fn contains_any(lower: &str, words: &[&str]) -> bool {
    words.iter().any(|w| lower.contains(w))
}

fn is_wifi(t: &str) -> bool {
    let l = t.to_lowercase();
    contains_any(
        &l,
        &[
            "无线",
            "网络",
            "连网",
            "上网",
            "wifi",
            "wi-fi",
            "wi fi",
            "连一下",
        ],
    ) || (l.contains("wi") && l.contains("fi"))
}

fn is_status(t: &str) -> bool {
    contains_any(t, &["状态", "时间", "几点", "电池", "电量", "ip", "地址"])
}

fn is_hello(t: &str) -> bool {
    contains_any(t, &["你在吗", "在吗", "你好", "喂"])
}

fn is_help(t: &str) -> bool {
    contains_any(t, &["帮助", "能做什么", "你会什么", "怎么用"])
}

fn is_cancel(t: &str) -> bool {
    contains_any(t, &["取消", "算了", "不弄了", "退出", "停止", "不干了"])
}

fn is_speak_request(t: &str) -> bool {
    contains_any(
        t,
        &[
            "你说给我听",
            "说给我听",
            "再说一遍",
            "再念一遍",
            "念一遍",
            "重复",
        ],
    )
}

fn is_shutdown(t: &str) -> bool {
    contains_any(t, &["关机", "关掉手机", "关闭手机", "把手机关了"])
}

fn is_reboot(t: &str) -> bool {
    contains_any(t, &["重启", "重新启动", "重启手机"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_gate_fail_closed_and_three_tries_lockout() {
        // Without key: fail-closed
        let mut vm = Vm::new();
        let o = vm.step(Ev::Heard("关机".into()));
        assert!(!o.iter().any(|x| matches!(x, Out::Act(Act::PowerExec { .. }))));
        assert_eq!(vm.state_name(), "idle");

        // With key: 2 wrong + 1 right executes; 3 wrong cancels
        let mut vm = Vm::new().with_power_key(Some(norm("芝麻开门")));
        let _ = vm.step(Ev::Heard("重启".into()));
        assert_eq!(vm.state_name(), "powerwait");
        let _ = vm.step(Ev::Heard("错一".into()));
        let _ = vm.step(Ev::Heard("错二".into()));
        let o = vm.step(Ev::Heard("芝麻开门".into()));
        assert!(o.contains(&Out::Act(Act::PowerExec {
            action: PowerAction::Reboot
        })));
        assert_eq!(vm.state_name(), "idle");

        let _ = vm.step(Ev::Heard("关机".into()));
        let _ = vm.step(Ev::Heard("a".into()));
        let _ = vm.step(Ev::Heard("b".into()));
        let o = vm.step(Ev::Heard("c".into()));
        assert!(!o.iter().any(|x| matches!(x, Out::Act(Act::PowerExec { .. }))));
        assert_eq!(vm.state_name(), "idle");
    }

    #[test]
    fn phone_ui_routes_greetings_to_chat_and_never_opens_legacy_eye() {
        let mut vm = Vm::with_front();
        vm.set_phone_ui(true);
        assert_eq!(
            vm.step(Ev::Heard("你好".into())),
            vec![Out::Act(Act::Chat("你好".into()))]
        );
        // Free-form camera/scan phrases now go cleanly to Agent Chat, not legacy eye
        assert_eq!(
            vm.step(Ev::Heard("帮我写个贪吃蛇".into())),
            vec![Out::Act(Act::Chat("帮我写个贪吃蛇".into()))]
        );
        // NetState::NoConf reports cleanly without legacy Act::Eye
        let o = vm.step(Ev::NetState(NetState::NoConf));
        assert!(o.iter().any(|x| matches!(x, Out::Speak(_))));
        assert!(!o.iter().any(|x| matches!(x, Out::Act(_))));
    }
}
