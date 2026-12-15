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
                "Session ended. Press Enter to restart",
                "工作階段結束，按 Enter 重新啟動",
            )
        };
        format!("{text} — {detail}")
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
