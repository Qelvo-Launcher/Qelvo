//! Log capture and secret redaction.
//!
//! Tokens, authorization codes, refresh tokens and client secrets must never
//! reach log files, the UI log page, crash reports or Git. Every log line goes
//! through [`redact_line`] with both pattern rules and the session's exact
//! secrets. Game command-line arguments are masked before being recorded.

use std::collections::VecDeque;

pub const MASK: &str = "***";

const SENSITIVE_KEYS: &[&str] = &[
    "access_token",
    "accessToken",
    "refresh_token",
    "id_token",
    "token",
    "client_secret",
    "clientSecret",
    "authorization",
    "Authorization",
    "xsts_token",
    "user_code",
    "device_code",
    "session",
    "sessionId",
    "password",
    "passwd",
    "auth_code",
    "code",
];

/// Argument flags whose following value is sensitive.
const SENSITIVE_ARGS: &[&str] = &[
    "--accessToken",
    "--session",
    "--authToken",
    "--refreshToken",
    "--clientSecret",
    "--password",
    "--proxyPassword",
];

/// Replace every exact secret value in `text` with [`MASK`].
pub fn redact_exact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if secret.len() >= 4 {
            out = out.replace(secret, MASK);
        }
    }
    out
}

/// Redact key/value pairs such as `access_token=...`, `"refresh_token":"..."`,
/// `Authorization: Bearer ...` and Xbox `XBL3.0 x=...` tokens.
pub fn redact_patterns(text: &str) -> String {
    let mut out = text.to_string();
    for key in SENSITIVE_KEYS {
        out = redact_key(&out, key);
    }
    // Xbox identity tokens look like `XBL3.0 x=<uhs>;<xsts>`.
    out = redact_prefix_value(&out, "XBL3.0 ");
    // Authorization scheme payloads anywhere.
    out = redact_prefixed_token(&out, "Bearer ");
    out = redact_prefixed_token(&out, "Basic ");
    out
}

/// Full redaction used for every log line, crash report and UI log view.
pub fn redact_line(text: &str, secrets: &[String]) -> String {
    let mut out = redact_exact(text, secrets);
    // Iterate patterns twice because masking one value can expose another key
    // in CLI-style text such as `--accessToken <token> --version`.
    for _ in 0..2 {
        let next = redact_patterns(&out);
        if next == out {
            break;
        }
        out = next;
    }
    redact_exact(&out, secrets)
}

fn redact_key(input: &str, key: &str) -> String {
    let lower_input = input.to_ascii_lowercase();
    let lower_key = key.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while cursor < input.len() {
        let Some(found) = lower_input[cursor..].find(&lower_key) else {
            out.push_str(&input[cursor..]);
            break;
        };
        let start = cursor + found;
        let after_key = start + key.len();
        let before_ok = start == 0
            || !input[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if !before_ok {
            out.push_str(&input[cursor..after_key]);
            cursor = after_key;
            continue;
        }
        // Optional closing quote of a JSON/quoted key, then whitespace and separator.
        let mut pos = after_key;
        let rest = &input[pos..];
        let key_quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'');
        if key_quote.is_some() {
            pos += 1;
        }
        let rest = &input[pos..];
        let ws = rest.len() - rest.trim_start().len();
        let sep_pos = pos + ws;
        let Some(separator) = input[sep_pos..].chars().next() else {
            out.push_str(&input[cursor..after_key]);
            cursor = after_key;
            continue;
        };
        let mut value_start;
        if matches!(separator, '=' | ':') && (key_quote.is_none() || separator == ':') {
            value_start = sep_pos + 1;
            let after_sep = &input[value_start..];
            let vws = after_sep.len() - after_sep.trim_start().len();
            value_start += vws;
        } else if ws > 0 && key_quote.is_none() {
            // Whitespace itself separates the key and value (e.g. `--accessToken value`).
            value_start = sep_pos;
        } else {
            out.push_str(&input[cursor..after_key]);
            cursor = after_key;
            continue;
        }
        let special_line = lower_key == "authorization" || lower_key == "proxy-authorization";
        let lower_value_start = input[value_start..].to_ascii_lowercase();
        // For Authorization headers keep the scheme word and mask only the credential.
        for scheme in ["bearer ", "basic "] {
            if special_line && lower_value_start.starts_with(scheme) {
                value_start += scheme.len();
            }
        }
        let after = &input[value_start..];
        let value_quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
        let (value_span_start, value_end) = if let Some(q) = value_quote {
            let search_from = value_start + q.len_utf8();
            let end = input[search_from..]
                .find(q)
                .map(|p| search_from + p)
                .unwrap_or(input.len());
            (search_from, end)
        } else if special_line
            && !lower_value_start.starts_with("bearer ")
            && !lower_value_start.starts_with("basic ")
        {
            let end = input[value_start..]
                .find(['\n', '\r'])
                .map(|p| value_start + p)
                .unwrap_or(input.len());
            (value_start, end)
        } else {
            let end = input[value_start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | ',' | ')' | ']' | '}'))
                .map(|p| value_start + p)
                .unwrap_or(input.len());
            (value_start, end)
        };
        if value_end > value_span_start {
            out.push_str(&input[cursor..value_span_start]);
            out.push_str(MASK);
            cursor = value_end;
        } else {
            out.push_str(&input[cursor..after_key]);
            cursor = after_key;
        }
    }
    out
}

fn redact_prefix_value(input: &str, prefix: &str) -> String {
    if input.contains(prefix) {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(pos) = rest.find(prefix) {
            out.push_str(&rest[..pos]);
            out.push_str(prefix);
            out.push_str(MASK);
            let after = &rest[pos + prefix.len()..];
            let end = after
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '&' | ','))
                .unwrap_or(after.len());
            rest = &after[end..];
        }
        out.push_str(rest);
        out
    } else {
        input.to_string()
    }
}

fn redact_prefixed_token(input: &str, prefix: &str) -> String {
    if input.contains(prefix) {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(pos) = rest.find(prefix) {
            out.push_str(&rest[..pos]);
            out.push_str(prefix);
            out.push_str(MASK);
            let after = &rest[pos + prefix.len()..];
            let end = after
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '&' | ','))
                .unwrap_or(after.len());
            rest = &after[end..];
        }
        out.push_str(rest);
        out
    } else {
        input.to_string()
    }
}

/// Mask sensitive command-line argument values before logging or displaying.
/// Non-sensitive values keep their exact ordering for diagnostics.
pub fn redact_args(args: &[String], secrets: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut mask_next = false;
    for arg in args {
        if mask_next {
            out.push(MASK.to_string());
            mask_next = false;
            continue;
        }
        if SENSITIVE_ARGS.iter().any(|flag| flag == arg) {
            out.push(arg.clone());
            mask_next = true;
            continue;
        }
        let mut redacted = arg.clone();
        // `--flag=value` form.
        for flag in SENSITIVE_ARGS {
            if let Some(rest) = arg.strip_prefix(flag)
                && rest.starts_with('=')
            {
                redacted = format!("{flag}={MASK}");
            }
        }
        out.push(redact_line(&redacted, secrets));
    }
    out
}

/// Bounded in-memory log buffer whose lines are always redacted.
#[derive(Clone, Debug)]
pub struct LogBuffer {
    max_lines: usize,
    lines: VecDeque<String>,
    secrets: Vec<String>,
}

impl LogBuffer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            max_lines: max_lines.max(1),
            lines: VecDeque::new(),
            secrets: Vec::new(),
        }
    }

    pub fn add_secret(&mut self, secret: impl Into<String>) {
        let secret = secret.into();
        if secret.len() >= 4 && !self.secrets.contains(&secret) {
            self.secrets.push(secret);
        }
    }

    pub fn push(&mut self, line: impl AsRef<str>) {
        let clean = redact_line(line.as_ref(), &self.secrets);
        if self.lines.len() == self.max_lines {
            self.lines.pop_front();
        }
        self.lines.push_back(clean);
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(String::as_str)
    }

    pub fn export_text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.super-secret-value";

    #[test]
    fn masks_json_and_query_token_fields() {
        let json = format!(
            r#"{{"access_token":"{TOKEN}","refresh_token":"refresh-12345","user":"steve"}}"#
        );
        let masked = redact_line(&json, &[]);
        assert!(!masked.contains(TOKEN), "{masked}");
        assert!(!masked.contains("refresh-12345"), "{masked}");
        assert!(masked.contains("steve"));
        let query =
            format!("https://login.example/oauth2/token?client_id=abc&code={TOKEN}&scope=x");
        let masked = redact_line(&query, &[]);
        assert!(!masked.contains(TOKEN), "{masked}");
        assert!(masked.contains("client_id=abc"));
    }

    #[test]
    fn masks_authorization_and_xbox_headers() {
        let header = format!("Authorization: Bearer {TOKEN}\nXBL3.0 x=12345;secret-xsts");
        let masked = redact_line(&header, &[]);
        assert!(!masked.contains(TOKEN), "{masked}");
        assert!(!masked.contains("secret-xsts"), "{masked}");
        assert!(masked.contains("Bearer ***"), "{masked}");
        assert!(masked.contains("XBL3.0 ***"), "{masked}");
    }

    #[test]
    fn masks_exact_secrets_even_without_key_names() {
        let secrets = vec![TOKEN.to_string()];
        let line = format!("unexpected dump: {TOKEN} and nothing else");
        let masked = redact_line(&line, &secrets);
        assert!(!masked.contains(TOKEN));
        assert!(masked.contains("***"));
    }

    #[test]
    fn masks_launch_arguments() {
        let args: Vec<String> = vec![
            "--username".into(),
            "Steve".into(),
            "--accessToken".into(),
            TOKEN.into(),
            "--version".into(),
            "26.4.1".into(),
            "--session=another-secret".into(),
        ];
        let masked = redact_args(&args, &[]);
        let joined = masked.join(" ");
        assert!(!joined.contains(TOKEN), "{joined}");
        assert!(!joined.contains("another-secret"), "{joined}");
        assert!(joined.contains("--username Steve"));
        assert!(joined.contains("--version 26.4.1"));
    }

    #[test]
    fn log_buffer_is_bounded_and_redacted() {
        let mut buffer = LogBuffer::new(3);
        buffer.add_secret("xsts-secret-token");
        for i in 0..5 {
            buffer.push(format!("line {i} token=xsts-secret-token"));
        }
        assert_eq!(buffer.lines().count(), 3);
        assert!(!buffer.export_text().contains("xsts-secret-token"));
        assert!(buffer.export_text().contains("line 4"));
    }

    #[test]
    fn normal_text_is_not_mangled() {
        let text = "游戏启动完成，耗时 1.2 秒；版本 26.4.1";
        assert_eq!(redact_line(text, &[]), text);
        let text = "tokenizer loaded 3 files";
        assert_eq!(redact_line(text, &[]), text);
    }
}
