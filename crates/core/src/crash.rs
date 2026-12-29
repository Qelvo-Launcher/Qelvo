//! Crash analysis for Minecraft logs and hs_err files, with token redaction.

use crate::logs::redact_line;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrashCause {
    OutOfMemory,
    UnsupportedJavaVersion,
    MissingLibrary,
    GraphicsDriver,
    ModConflict,
    MixinFailure,
    CorruptedAssets,
    Authentication,
    Unknown,
}

impl CrashCause {
    pub fn title(self) -> &'static str {
        match self {
            Self::OutOfMemory => "内存不足",
            Self::UnsupportedJavaVersion => "Java 版本不兼容",
            Self::MissingLibrary => "缺少依赖库或文件损坏",
            Self::GraphicsDriver => "显卡驱动或图形接口问题",
            Self::ModConflict => "模组冲突或模组崩溃",
            Self::MixinFailure => "Mixin 注入失败",
            Self::CorruptedAssets => "资源文件损坏",
            Self::Authentication => "登录验证失败",
            Self::Unknown => "未能识别崩溃原因",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::OutOfMemory => "游戏分配到的内存不足，或系统可用内存耗尽。",
            Self::UnsupportedJavaVersion => "当前 Java 版本与这个 Minecraft 版本要求的版本不一致。",
            Self::MissingLibrary => "启动缺少某个依赖库，通常由下载不完整或版本 JSON 被改动引起。",
            Self::GraphicsDriver => "图形驱动过旧、OpenGL/Vulkan 不兼容或显卡被禁用。",
            Self::ModConflict => "多个模组之间不兼容，或某个模组自身抛出了异常。",
            Self::MixinFailure => "Mixin（Fabric/Quilt 等加载器的注入机制）未能应用某个补丁。",
            Self::CorruptedAssets => "游戏资源索引或资源文件损坏，可能下载中断或被外部修改。",
            Self::Authentication => "游戏会话无效或登录已过期，无法验证正版账户。",
            Self::Unknown => "日志中没有匹配到已知的崩溃特征。",
        }
    }

    pub fn solution(self) -> &'static str {
        match self {
            Self::OutOfMemory => {
                "在游戏设置中提高最大内存，关闭其他占用内存的程序，或减少模组数量。"
            }
            Self::UnsupportedJavaVersion => "在 Java 管理中安装版本 JSON 要求的 Java，并重新选择。",
            Self::MissingLibrary => {
                "在实例管理中执行“测试游戏”或“更新资源索引”，重新下载缺失文件。"
            }
            Self::GraphicsDriver => {
                "更新显卡驱动；NVIDIA 用户请使用官方驱动，尝试切换 OpenGL/Vulkan。"
            }
            Self::ModConflict => "逐个禁用最近添加的模组定位冲突，并查看崩溃报告中的模组名。",
            Self::MixinFailure => "更新或移除导致 Mixin 失败的模组，确认模组与游戏版本匹配。",
            Self::CorruptedAssets => "删除损坏的资源文件后重新启动，启动器会自动校验并补齐。",
            Self::Authentication => "退出账户后重新登录微软账户；离线账户无法加入正版服务器。",
            Self::Unknown => "导出打码后的崩溃信息，查看日志末尾的 Caused by 行以便进一步排查。",
        }
    }

    pub fn user_message(self) -> String {
        format!(
            "{}：{} 解决办法：{}",
            self.title(),
            self.explanation(),
            self.solution()
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CrashReport {
    pub cause: CrashCause,
    pub matched_line: String,
    pub excerpt: Vec<String>,
    pub exit_code: Option<i32>,
}

/// Analyze a log text. Returns `None` when no known crash pattern matches and
/// `exit_code` is zero/absent.
pub fn analyze_crash(log: &str, exit_code: Option<i32>) -> Option<CrashReport> {
    let secrets: &[String] = &[];
    let redacted: Vec<String> = log.lines().map(|l| redact_line(l, secrets)).collect();
    let lower_all = redacted.join("\n").to_ascii_lowercase();
    let _ = &lower_all;
    let checks: &[(CrashCause, &[&str])] = &[
        (
            CrashCause::OutOfMemory,
            &[
                "outofmemoryerror",
                "java heap space",
                "metaspace",
                "unable to allocate memory",
                "insufficient memory",
            ],
        ),
        (
            CrashCause::UnsupportedJavaVersion,
            &[
                "unsupportedclassversionerror",
                "compiled by a more recent version of the java runtime",
                "class file version",
            ],
        ),
        (
            CrashCause::Authentication,
            &[
                "invalid session",
                "authentication failed",
                "failed to verify username",
                "not authenticated",
            ],
        ),
        (
            CrashCause::GraphicsDriver,
            &[
                "glfw error",
                "wgl",
                "opengl",
                "pixel format",
                "failed to create window",
                "vk_error",
                "vulkan",
            ],
        ),
        (
            CrashCause::MixinFailure,
            &[
                "mixinapplyerror",
                "mixin transformation",
                "crashreport:",
                "mixin",
            ],
        ),
        (
            CrashCause::MissingLibrary,
            &[
                "noclassdeffounderror",
                "classnotfoundexception",
                "nosuchmethoderror",
                "unsatisfiedlinkerror",
            ],
        ),
        (
            CrashCause::CorruptedAssets,
            &[
                "failed to download asset",
                "missing asset",
                "unable to load asset",
                "sha1 mismatch",
            ],
        ),
        (
            CrashCause::ModConflict,
            &[
                "mod loading error",
                "modloadingexception",
                "duplicate mod",
                "incompatible mod",
                "quilt loader failed",
                "fabric loader",
            ],
        ),
        (
            CrashCause::Unknown,
            &[
                "exception in thread",
                "fatal error",
                "crash report",
                "java.lang.exception",
                "java.lang.error",
            ],
        ),
    ];
    let mut cause = None;
    let mut matched = String::new();
    for (candidate, needles) in checks {
        for line in &redacted {
            let lower = line.to_ascii_lowercase();
            if needles.iter().any(|n| lower.contains(n)) {
                cause = Some(*candidate);
                matched = line.clone();
                break;
            }
        }
        if cause.is_some() {
            break;
        }
    }
    let crashed_exit = exit_code.is_some_and(|code| code != 0);
    let cause = cause.or(if crashed_exit {
        Some(CrashCause::Unknown)
    } else {
        None
    })?;
    let lines: Vec<&String> = redacted.iter().collect();
    let start = lines
        .iter()
        .position(|l| **l == matched)
        .map(|p| p.saturating_sub(5))
        .unwrap_or(lines.len().saturating_sub(40));
    let excerpt = lines
        .iter()
        .skip(start)
        .take(40)
        .map(|l| redact_line(l, secrets))
        .collect();
    Some(CrashReport {
        cause,
        matched_line: matched,
        excerpt,
        exit_code,
    })
}

/// Values that must never appear in an exported crash report.
pub const EXTRA_SECRET_PATTERNS: &[&str] = &["accessToken", "refresh_token", "device_code"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_causes_with_chinese_solutions() {
        let report = analyze_crash("java.lang.OutOfMemoryError: Java heap space", Some(1)).unwrap();
        assert_eq!(report.cause, CrashCause::OutOfMemory);
        assert!(report.cause.user_message().contains("提高最大内存"));
        let report = analyze_crash(
            "UnsupportedClassVersionError: compiled by a more recent version",
            Some(1),
        )
        .unwrap();
        assert_eq!(report.cause, CrashCause::UnsupportedJavaVersion);
        let report = analyze_crash("MixinApplyError: failed", Some(1)).unwrap();
        assert_eq!(report.cause, CrashCause::MixinFailure);
    }

    #[test]
    fn returns_none_for_clean_exit_without_errors() {
        assert!(analyze_crash("Starting Minecraft\nLoaded 0 mods\n", Some(0)).is_none());
        let report = analyze_crash("something failed", Some(1)).unwrap();
        assert_eq!(report.cause, CrashCause::Unknown);
    }

    #[test]
    fn exported_excerpt_redacts_tokens() {
        let log = "java.lang.OutOfMemoryError: Java heap space\n--accessToken secretTOKENvalue123";
        let report = analyze_crash(log, Some(1)).unwrap();
        let joined = report.excerpt.join("\n");
        assert!(!joined.contains("secretTOKENvalue123"));
        assert!(joined.contains("java.lang.OutOfMemoryError"));
    }
}
