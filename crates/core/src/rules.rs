//! Evaluation of Mojaing manifest `rules` (OS, architecture and features).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Allow,
    Disallow,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub action: Action,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<BTreeMap<String, bool>>,
}

/// Environment used when evaluating rules.
#[derive(Clone, Debug)]
pub struct RuleContext {
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub features: BTreeMap<String, bool>,
}

impl RuleContext {
    pub fn current() -> Self {
        Self {
            os_name: current_os_name().to_string(),
            os_version: current_os_version(),
            arch: current_arch().to_string(),
            features: BTreeMap::new(),
        }
    }

    pub fn with_feature(mut self, name: impl Into<String>, enabled: bool) -> Self {
        self.features.insert(name.into(), enabled);
        self
    }
}

pub fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn current_arch() -> &'static str {
    // Mojang uses "x86" for 32-bit x86, "x86_64"/"amd64" for x64 and "arm64".
    #[cfg(target_arch = "x86_64")]
    {
        "x86_64"
    }
    #[cfg(target_arch = "x86")]
    {
        "x86"
    }
    #[cfg(target_arch = "aarch64")]
    {
        "arm64"
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")))]
    {
        "unknown"
    }
}

fn current_os_version() -> String {
    #[cfg(target_os = "linux")]
    {
        // `uname -r` equivalent; manifests mostly match Windows versions.
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

/// Evaluate a rule list. With no rules the element is allowed. With rules,
/// the last matching rule decides; no match means denied.
pub fn evaluate_rules(rules: &[Rule], ctx: &RuleContext) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    let mut matched = false;
    for rule in rules {
        if rule_matches(rule, ctx) {
            matched = true;
            allowed = matches!(rule.action, Action::Allow);
        }
    }
    matched && allowed
}

fn rule_matches(rule: &Rule, ctx: &RuleContext) -> bool {
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name
            && !os_name_matches(name, &ctx.os_name)
        {
            return false;
        }
        if let Some(arch) = &os.arch {
            let normalized = arch.to_ascii_lowercase();
            let actual = ctx.arch.to_ascii_lowercase();
            let matches = match normalized.as_str() {
                "x86" => actual == "x86" || actual == "i386" || actual == "i686",
                "x86_64" | "amd64" => actual == "x86_64" || actual == "amd64",
                "arm64" | "aarch64" => actual == "arm64" || actual == "aarch64",
                other => other == actual,
            };
            if !matches {
                return false;
            }
        }
        if let Some(version) = &os.version
            && !version_matches(version, &ctx.os_version)
        {
            return false;
        }
    }
    if let Some(features) = &rule.features {
        for (name, expected) in features {
            let actual = ctx.features.get(name).copied().unwrap_or(false);
            if actual != *expected {
                return false;
            }
        }
    }
    true
}

fn os_name_matches(expected: &str, actual: &str) -> bool {
    match expected {
        "windows" => actual == "windows",
        "osx" | "macos" => actual == "osx" || actual == "macos",
        // Manifests use "linux"; some legacy loaders use unix for Linux/macOS.
        "linux" => actual == "linux",
        other => other == actual,
    }
}

fn version_matches(pattern: &str, actual: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    // Manifests commonly use anchored regexes like `^10\.`. Support a small
    // anchored literal/prefix form without pulling in a regex engine.
    if let Some(rest) = pattern.strip_prefix('^') {
        let literal = rest
            .trim_end_matches('$')
            .replace("\\.", ".")
            .replace("\\d", "d");
        if let Some(prefix) = literal.strip_suffix(".*") {
            return actual.starts_with(prefix);
        }
        if literal.chars().all(|c| c.is_ascii_digit() || c == '.') {
            // Anchored numeric regex `^10\.` means prefix "10.".
            return actual.starts_with(&literal);
        }
        return actual.starts_with(&literal);
    }
    actual.contains(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    fn ctx(os: &str, arch: &str, version: &str) -> RuleContext {
        RuleContext {
            os_name: os.to_string(),
            os_version: version.into(),
            arch: arch.into(),
            features: BTreeMap::new(),
        }
    }

    #[test]
    fn empty_rules_allow() {
        assert!(evaluate_rules(&[], &ctx("linux", "x86_64", "")));
    }

    #[test]
    fn allow_os_and_disallow_other() {
        let r = rules(
            r#"[
                {"action":"allow"},
                {"action":"disallow","os":{"name":"osx"}}
            ]"#,
        );
        assert!(evaluate_rules(&r, &ctx("linux", "x86_64", "")));
        assert!(evaluate_rules(&r, &ctx("windows", "x86_64", "10.0")));
        assert!(!evaluate_rules(&r, &ctx("osx", "arm64", "14.0")));
    }

    #[test]
    fn only_allow_rule_denies_unmatched() {
        let r = rules(r#"[{"action":"allow","os":{"name":"windows"}}]"#);
        assert!(evaluate_rules(&r, &ctx("windows", "x86_64", "")));
        assert!(!evaluate_rules(&r, &ctx("linux", "x86_64", "")));
    }

    #[test]
    fn arch_rules_match() {
        let r = rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#);
        assert!(evaluate_rules(&r, &ctx("windows", "x86", "")));
        assert!(!evaluate_rules(&r, &ctx("windows", "x86_64", "")));
        let arm = rules(r#"[{"action":"allow","os":{"arch":"arm64"}}]"#);
        assert!(evaluate_rules(&arm, &ctx("osx", "arm64", "")));
    }

    #[test]
    fn windows_version_regex_prefix() {
        let r = rules(r#"[{"action":"allow","os":{"name":"windows","version":"^10\\."}}]"#);
        assert!(evaluate_rules(&r, &ctx("windows", "x86_64", "10.0.19045")));
        assert!(!evaluate_rules(&r, &ctx("windows", "x86_64", "6.1")));
    }

    #[test]
    fn feature_rules_toggle_arguments() {
        let r = rules(r#"[{"action":"allow","features":{"has_custom_resolution":true}}]"#);
        let base = ctx("linux", "x86_64", "");
        assert!(!evaluate_rules(&r, &base));
        assert!(evaluate_rules(
            &r,
            &base.clone().with_feature("has_custom_resolution", true)
        ));
        let demo = rules(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        assert!(!evaluate_rules(
            &demo,
            &base.clone().with_feature("is_demo_user", false)
        ));
        assert!(evaluate_rules(
            &demo,
            &base.with_feature("is_demo_user", true)
        ));
    }

    #[test]
    fn nested_os_and_feature_both_must_match() {
        let r = rules(
            r#"[{"action":"allow","os":{"name":"linux"},"features":{"has_quick_plays_support":true}}]"#,
        );
        let linux = ctx("linux", "x86_64", "");
        assert!(!evaluate_rules(&r, &linux));
        assert!(evaluate_rules(
            &r,
            &linux.clone().with_feature("has_quick_plays_support", true)
        ));
        let win = ctx("windows", "x86_64", "");
        assert!(!evaluate_rules(
            &r,
            &win.with_feature("has_quick_plays_support", true)
        ));
    }
}
