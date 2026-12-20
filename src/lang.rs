#[derive(Clone, Copy, Debug)]
pub struct Lang(pub bool);
impl Lang {
    pub fn new(choice: &str, system: &str) -> Self {
        let tag = if choice == "auto" { system } else { choice }
            .to_ascii_lowercase()
            .replace('_', "-");
        let tag = tag.split(['.', '@']).next().unwrap_or("");
        Self(matches!(tag, "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant") || tag.starts_with("zh-hant-"))
    }
    pub fn tr<'a>(self, en: &'a str, zh: &'a str) -> &'a str {
        if self.0 && !zh.trim().is_empty() && en.matches("{}").count() == zh.matches("{}").count() {
            zh
        } else {
            en
        }
    }
    pub fn error(self, config: bool, detail: &str) -> String {
        let text = if config {
            self.tr(
                "Check configuration. Safe defaults active",
                "請檢查設定，已使用安全預設值",
            )
        } else {
            self.tr(
                "Session error. Press Enter to restart or Ctrl+D to close.",
                "工作階段錯誤，按 Enter 重新啟動，按 Ctrl+D 關閉。",
            )
        };
        format!("{text} — {detail}")
    }
    pub fn session_end(self, status: &Result<u32, String>) -> String {
        match status {
            Ok(code) if self.0 => {
                format!("工作階段已結束（結束碼 {code}），按 Enter 重新啟動，按 Ctrl+D 關閉。")
            }
            Ok(code) => {
                format!(
                    "Session ended (exit code {code}). Press Enter to restart or Ctrl+D to close."
                )
            }
            Err(detail) => self.error(false, detail),
        }
    }
}
#[test]
fn exit_code_and_failure_messages() {
    assert_eq!(
        Lang(false).session_end(&Ok(1)),
        "Session ended (exit code 1). Press Enter to restart or Ctrl+D to close."
    );
    assert_eq!(
        Lang(true).session_end(&Ok(1)),
        "工作階段已結束（結束碼 1），按 Enter 重新啟動，按 Ctrl+D 關閉。"
    );
    for lang in [Lang(false), Lang(true)] {
        let message = lang.session_end(&Err("PTY unavailable".into()));
        assert!(message.contains("PTY unavailable"));
        assert!(message.contains("Enter") && message.contains("Ctrl+D"));
        assert!(!message.contains("exit code") && !message.contains("結束碼"));
    }
}
#[test]
fn fallback() {
    for s in ["zh_TW.UTF-8", "zh-Hant-HK", "zh-TW"] {
        let l = Lang::new("auto", s);
        assert!(l.0);
        assert_eq!(l.tr("Exit {}", "退出"), "Exit {}");
        assert_eq!(l.tr("OK", " "), "OK");
        assert!(l.error(false, "17").contains("17"));
    }
    assert!(!Lang::new("en", "zh-TW").0);
    assert!(!Lang::new("auto", "zh-CN").0);
}
