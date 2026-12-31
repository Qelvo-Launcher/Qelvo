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
    pub fn title(self) -> String {
        match self {
            Self::OutOfMemory => t!("core.crash.out_of_memory"),
            Self::UnsupportedJavaVersion => t!("core.crash.incompatible_java_version"),
            Self::MissingLibrary => t!("core.crash.missing_library_or_corrupted_file"),
            Self::GraphicsDriver => t!("core.crash.graphics_driver_or_api_problem"),
            Self::ModConflict => t!("core.crash.mod_conflict_or_mod_crash"),
            Self::MixinFailure => t!("core.crash.mixin_injection_failed"),
            Self::CorruptedAssets => t!("core.crash.corrupted_assets"),
            Self::Authentication => t!("core.crash.authentication_failed"),
            Self::Unknown => t!("core.crash.unknown_crash_cause"),
        }
    }

    pub fn explanation(self) -> String {
        match self {
            Self::OutOfMemory => t!("core.crash.the_game_was_not_given_enough"),
            Self::UnsupportedJavaVersion => t!("core.crash.the_current_java_version_does_not"),
            Self::MissingLibrary => t!("core.crash.a_required_library_is_missing_at"),
            Self::GraphicsDriver => t!("core.crash.the_graphics_driver_is_outdated_opengl"),
            Self::ModConflict => t!("core.crash.multiple_mods_are_incompatible_or_one"),
            Self::MixinFailure => t!("core.crash.mixin_the_injection_mechanism_used_by"),
            Self::CorruptedAssets => t!("core.crash.the_game_asset_index_or_asset"),
            Self::Authentication => t!("core.crash.the_game_session_is_invalid_or"),
            Self::Unknown => t!("core.crash.no_known_crash_signature_matched_in"),
        }
    }

    pub fn solution(self) -> String {
        match self {
            Self::OutOfMemory => {
                t!("core.crash.increase_the_maximum_memory_in_game")
            }
            Self::UnsupportedJavaVersion => t!("core.crash.install_the_java_version_required_by"),
            Self::MissingLibrary => {
                t!("core.crash.run_test_game_or_update_asset")
            }
            Self::GraphicsDriver => {
                t!("core.crash.update_the_graphics_driver_nvidia_users")
            }
            Self::ModConflict => t!("core.crash.disable_recently_added_mods_one_by"),
            Self::MixinFailure => t!("core.crash.update_or_remove_the_mod_causing"),
            Self::CorruptedAssets => t!("core.crash.delete_corrupted_asset_files_and_restart"),
            Self::Authentication => t!("core.crash.sign_out_of_the_account_and"),
            Self::Unknown => t!("core.crash.export_the_redacted_crash_information_and"),
        }
    }

    pub fn user_message(self) -> String {
        t!(
            "core.accounts.solution",
            arg0 = (self.title()),
            arg1 = (self.explanation()),
            arg2 = (self.solution())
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
        assert!(report.cause.user_message().contains("maximum memory"));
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
