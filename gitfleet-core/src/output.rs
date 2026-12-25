use crate::icons::Icons;
use crate::output_state::OutputMode;
use crate::theme::{Palette, Theme};
use crate::{errors::GitfleetError, errors::RateLimitError};

pub struct Renderer {
    mode: OutputMode,
    yes: bool,
    is_preview: bool,
    replacements: Vec<(String, String)>,
    palette: Palette,
}

impl Renderer {
    pub fn new(mode: OutputMode) -> Self {
        Self {
            mode,
            yes: false,
            is_preview: false,
            replacements: Vec::new(),
            palette: Palette::new(),
        }
    }

    pub fn with_yes(mut self, yes: bool) -> Self {
        self.yes = yes;
        self
    }

    /// For a command that would change something without `--dry-run`. Its results say that they are
    /// of a dry run. `replacements` are texts that no output may contain, and what to show instead.
    pub fn with_preview(mut self, replacements: Vec<(String, String)>) -> Self {
        self.is_preview = true;
        self.replacements = replacements;
        self
    }

    fn safe<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        self.replacements
            .iter()
            .fold(text.into(), |text, (hidden, shown)| {
                if text.contains(hidden) {
                    text.replace(hidden, shown).into()
                } else {
                    text
                }
            })
    }

    fn clean(&self, value: &mut serde_json::Value) {
        match value {
            serde_json::Value::String(text) => *text = self.safe(text).into_owned(),
            serde_json::Value::Array(values) => {
                values.iter_mut().for_each(|value| self.clean(value));
            }
            serde_json::Value::Object(fields) => {
                fields.values_mut().for_each(|value| self.clean(value));
            }
            _ => {}
        }
    }

    pub fn with_theme(mut self, theme: Theme) -> Self {
        let _resolved = crate::theme::init_colors(theme);

        self.palette = Palette::new();
        self
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub fn mode(&self) -> OutputMode {
        self.mode
    }

    pub fn yes(&self) -> bool {
        self.yes
    }

    pub fn is_json(&self) -> bool {
        matches!(self.mode, OutputMode::Json)
    }

    pub fn is_human(&self) -> bool {
        matches!(self.mode, OutputMode::Human)
    }

    pub fn is_silent(&self) -> bool {
        matches!(self.mode, OutputMode::Silent)
    }

    pub fn write_result(&self, result: &serde_json::Value) {
        if !self.is_json() {
            return;
        }

        let mut result = std::borrow::Cow::Borrowed(result);

        if self.is_preview {
            self.clean(result.to_mut());

            if result.is_object() {
                result.to_mut()["dry_run"] = true.into();
            }
        }

        match serde_json::to_string_pretty(&result) {
            Ok(json) => println!("{json}"),
            Err(e) => eprintln!("Error serializing output: {e}"),
        }
    }

    pub fn write_value(&self, value: &str) {
        if self.is_silent() {
            return;
        }

        println!("{}", self.safe(value));
    }

    pub fn write_blank_line(&self) {
        if !self.is_human() {
            return;
        }

        println!();
    }

    /// Goes to standard error, so that the result on standard output stays as it is.
    pub fn write_warning(&self, message: &str) {
        if self.is_silent() {
            return;
        }

        let message = &*self.safe(message);

        if self.is_json() {
            eprintln!("{}", serde_json::json!({ "warning": message }));
            return;
        }

        let p = &self.palette;
        eprintln!(
            "{} {}",
            p.warning_bold("Warning:"),
            p.warning(&plain(message))
        );
    }

    pub fn write_error(&self, message: &str, hint: Option<&str>) {
        self.write_error_with_details(message, hint, None);
    }

    pub fn write_error_for(&self, error: &GitfleetError) {
        match error {
            GitfleetError::RateLimit(rate_limit) => {
                let hint = rate_limit_hint(rate_limit);
                let details = rate_limit_details(rate_limit);

                self.write_error_with_details(&error.to_string(), Some(&hint), Some(&details));
            }

            _ => self.write_error(&error.to_string(), None),
        }
    }

    fn write_error_with_details(
        &self,
        message: &str,
        hint: Option<&str>,
        details: Option<&serde_json::Value>,
    ) {
        if self.is_silent() {
            return;
        }

        let message = &*self.safe(message);

        if self.is_json() {
            let mut obj = serde_json::json!({
                "success": false,
                "error": message,
            });

            if let Some(h) = hint {
                obj["hint"] = serde_json::Value::String(h.to_string());
            }

            if let Some(details) = details {
                obj["rate_limit"] = details.clone();
            }

            if let Ok(json) = serde_json::to_string_pretty(&obj) {
                eprintln!("{json}");
            }

            return;
        }

        let p = &self.palette;
        eprintln!("{} {}", p.error_bold("Error:"), p.error(&plain(message)));

        if let Some(h) = hint {
            eprintln!("{} {}", p.muted("Hint:"), p.dim(&plain(h)));
        }
    }

    pub fn render_table(&self, rows: &[serde_json::Value], empty_message: Option<&str>) {
        self.render_table_titled(rows, empty_message, None, None);
    }

    pub fn render_table_titled(
        &self,
        rows: &[serde_json::Value],
        empty_message: Option<&str>,
        title: Option<&str>,
        columns: Option<&[&str]>,
    ) {
        if !self.is_human() {
            return;
        }

        if rows.is_empty() {
            if let Some(msg) = empty_message {
                println!("{}", self.palette.muted(msg));
            }

            return;
        }

        let p = &self.palette;

        if let Some(t) = title {
            println!(
                "{} {}",
                p.primary_bold(t),
                p.dim(&format!("({})", rows.len()))
            );
        }

        let keys: Vec<&str> = if let Some(cols) = columns {
            cols.to_vec()
        } else {
            let mut collected: Vec<&str> = Vec::new();

            for row in rows {
                if let Some(obj) = row.as_object() {
                    for key in obj.keys() {
                        if !collected.contains(&key.as_str()) {
                            collected.push(key.as_str());
                        }
                    }
                }
            }

            collected
        };

        if keys.is_empty() {
            return;
        }

        let mut widths: Vec<usize> = keys.iter().map(|k| k.len()).collect();

        let rendered_rows: Vec<Vec<String>> = rows
            .iter()
            .filter_map(|row| row.as_object())
            .map(|obj| {
                keys.iter()
                    .enumerate()
                    .map(|(i, k)| {
                        let val = plain(&obj.get(*k).map(json_to_string).unwrap_or_default());

                        if val.len() > widths[i] {
                            widths[i] = val.len();
                        }

                        val
                    })
                    .collect()
            })
            .collect();

        let header_line: String = keys
            .iter()
            .enumerate()
            .map(|(i, k)| pad_right(&p.primary_bold(k), widths[i]))
            .collect::<Vec<_>>()
            .join("  ");
        println!("{header_line}");

        for row in &rendered_rows {
            let line: String = row
                .iter()
                .enumerate()
                .map(|(i, v)| pad_right(v, widths[i]))
                .collect::<Vec<_>>()
                .join("  ");
            println!("{line}");
        }
    }

    pub fn render_section(&self, title: &str) {
        if !self.is_human() {
            return;
        }

        let p = &self.palette;
        println!("{}", p.primary_bold(title));

        let line = "\u{2500}".repeat(title.len().max(24));
        println!("{}", p.muted(&line));
    }

    pub fn render_key_values(&self, entries: &[(&str, String)]) {
        if !self.is_human() {
            return;
        }

        self.render_key_values_with_indent(entries, 0);
    }

    pub fn render_indented_summary(&self, title: &str, entries: &[(&str, String)], indent: usize) {
        self.render_section(title);

        self.render_key_values_with_indent(entries, indent);
    }

    fn render_key_values_with_indent(&self, entries: &[(&str, String)], indent: usize) {
        if !self.is_human() {
            return;
        }

        let p = &self.palette;
        let prefix = " ".repeat(indent);
        let label_width = entries
            .iter()
            .map(|(label, _)| format!("{label}:").len())
            .max()
            .unwrap_or(0)
            .max(16);

        for (label, value) in entries {
            let rendered_label = p.muted(&format!("{label}:"));

            println!(
                "{}{} {}",
                prefix,
                pad_right(&rendered_label, label_width),
                printable(&self.safe(value))
            );
        }

        println!();
    }

    pub fn render_summary(&self, title: &str, entries: &[(&str, String)]) {
        self.render_section(title);

        self.render_key_values(entries);
    }

    pub fn render_list(&self, items: &[String], empty_message: Option<&str>) {
        if !self.is_human() {
            return;
        }

        if items.is_empty() {
            if let Some(msg) = empty_message {
                println!("{}", self.palette.muted(msg));
            }

            return;
        }

        let p = &self.palette;

        for (i, item) in items.iter().enumerate() {
            println!("{} {}", p.muted(&format!("{}.", i + 1)), printable(item));
        }
    }

    pub fn render_box(&self, content: &str, style: &str) {
        if !self.is_human() {
            return;
        }

        let content = &*self.safe(content);

        let p = &self.palette;
        let (icon, _label) = match style {
            "success" => (Icons::check(), p.success("Success")),
            "error" => (Icons::cross(), p.error("Error")),
            "warning" => (Icons::warning(), p.warning("Warning")),
            _ => (Icons::info(), p.info("Info")),
        };

        let content = &printable(content);
        let lines: Vec<&str> = content.split('\n').collect();

        if lines.len() <= 1 {
            println!("{} {}", p.bold(icon), content);
        } else {
            println!("{} {}", p.bold(icon), p.bold(lines[0]));

            for line in &lines[1..] {
                println!("  {line}");
            }
        }
    }

    pub fn render_success_box(&self, title: &str, message: &str) {
        if self.is_json() {
            self.write_result(&serde_json::json!({
                "status": "success",
                "title": title,
                "message": message,
            }));
        } else {
            self.render_box(&format!("{title}\n{message}"), "success");
        }
    }

    pub fn render_error_box(&self, title: &str, message: &str) {
        self.render_box(&format!("{title}\n{message}"), "error");
    }

    pub fn render_info_box(&self, title: &str, message: &str) {
        self.render_box(&format!("{title}\n{message}"), "info");
    }

    pub fn render_warning_box(&self, title: &str, message: &str) {
        self.render_box(&format!("{title}\n{message}"), "warning");
    }

    pub fn render_panel(&self, title: &str, body: &str) {
        if !self.is_human() {
            return;
        }

        let p = &self.palette;
        let body = &printable(body);

        let width = title
            .len()
            .max(body.lines().map(|l| l.len()).max().unwrap_or(0))
            .max(20);

        let top = format!(
            "\u{256d}\u{2500}{}\u{2500}\u{256e}",
            "\u{2500}".repeat(width)
        );

        let bottom = format!(
            "\u{2570}\u{2500}{}\u{2500}\u{256f}",
            "\u{2500}".repeat(width)
        );

        let title_line = format!(
            "\u{2502} {}{}",
            p.primary_bold(title),
            " ".repeat(width.saturating_sub(title.len() + 1))
        );

        println!("{}", p.muted(&top));
        println!("{}", p.muted(&title_line));

        for line in body.lines() {
            let padded = format!(
                "\u{2502} {}{}",
                line,
                " ".repeat(width.saturating_sub(line.len() + 1))
            );

            println!("{}", p.muted(&padded));
        }

        println!("{}", p.muted(&bottom));
    }

    pub fn render_status(&self, state: &str) -> String {
        let p = &self.palette;
        let state_lower = state.to_lowercase();

        match state_lower.as_str() {
            "open" | "active" | "running" | "success" | "passed" | "ok" => {
                p.success(&format!("{} {}", Icons::check(), state))
            }
            "closed" | "failed" | "error" | "cancelled" => {
                p.error(&format!("{} {}", Icons::cross(), state))
            }
            "merged" => p.accent(&format!("{} {}", Icons::pull_merged(), state)),
            "pending" | "waiting" | "queued" => {
                p.warning(&format!("{} {}", Icons::warning(), state))
            }

            _ => p.muted(state),
        }
    }

    pub fn spinner(&self, message: &str) -> indicatif::ProgressBar {
        let pb = crate::progress::create_spinner(message);

        if self.is_json() || self.is_silent() {
            pb.set_draw_target(indicatif::ProgressDrawTarget::hidden());
        }

        pb
    }

    pub fn progress_bar(&self, total: u64, message: &str) -> indicatif::ProgressBar {
        let pb = crate::progress::create_progress_bar(total, message);

        if self.is_json() || self.is_silent() {
            pb.set_draw_target(indicatif::ProgressDrawTarget::hidden());
        }

        pb
    }

    pub fn log(&self, message: &str) {
        if !self.is_human() {
            return;
        }

        println!("{message}");
    }
}

fn rate_limit_hint(error: &RateLimitError) -> String {
    match format_reset_at(error) {
        Some(reset_at) => format!(
            "Retry after {reset_at}; remaining quota: {}/{}.",
            error.remaining, error.limit
        ),
        None => format!(
            "Retry later; rate-limit reset time is unavailable. Remaining quota: {}/{}.",
            error.remaining, error.limit
        ),
    }
}

fn rate_limit_details(error: &RateLimitError) -> serde_json::Value {
    let reset_at = format_reset_at(error).map(serde_json::Value::String);

    serde_json::json!({
        "reset_at": reset_at,
        "remaining": error.remaining,
        "limit": error.limit,
    })
}

fn format_reset_at(error: &RateLimitError) -> Option<String> {
    if error.reset_at == time::OffsetDateTime::UNIX_EPOCH {
        return None;
    }

    error
        .reset_at
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}

fn json_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

const REPLACEMENT: char = '\u{fffd}';

/// Text that may come from a provider, made safe to print.
///
/// A title, a name, or an error message from a server can hold control characters, and a
/// terminal obeys them: they can move the cursor over what was printed, rename the window,
/// or write to the clipboard. Colors stay, because the renderer adds them itself.
pub fn printable(text: &str) -> String {
    let mut printable = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(character) = rest.chars().next() {
        if let Some(length) = color_sequence_length(rest) {
            printable.push_str(&rest[..length]);
            rest = &rest[length..];

            continue;
        }

        push_printable(&mut printable, character, rest);
        rest = &rest[character.len_utf8()..];
    }

    printable
}

/// As `printable`, for text that the renderer has not colored yet: a color sequence from a
/// server goes too, since it could hide what follows it.
pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(character) = rest.chars().next() {
        push_printable(&mut plain, character, rest);
        rest = &rest[character.len_utf8()..];
    }

    plain
}

fn push_printable(printable: &mut String, character: char, rest: &str) {
    let is_layout = matches!(character, '\n' | '\t');

    // Text typed into a web form ends its lines with both characters.
    let is_line_end = rest.starts_with("\r\n");

    if is_line_end {
        return;
    }

    if character.is_control() && !is_layout {
        printable.push(REPLACEMENT);
    } else {
        printable.push(character);
    }
}

fn color_sequence_length(text: &str) -> Option<usize> {
    let parameters = text.strip_prefix("\x1b[")?;

    let length = parameters
        .bytes()
        .take_while(|byte| byte.is_ascii_digit() || *byte == b';')
        .count();

    let ends_as_color = parameters.as_bytes().get(length) == Some(&b'm');

    ends_as_color.then_some("\x1b[".len() + length + 1)
}

fn strip_ansi(s: &str) -> String {
    regex::Regex::new(r"\x1b\[[0-9;]*m")
        .expect("ANSI escape regex is valid")
        .replace_all(s, "")
        .into_owned()
}

fn pad_right(s: &str, width: usize) -> String {
    let visible_len = strip_ansi(s).len();

    let padding = width.saturating_sub(visible_len);
    format!("{}{}", s, " ".repeat(padding))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::RateLimitError;
    use crate::output_state::OutputMode;

    #[test]
    fn printable_text_keeps_colors_and_layout_and_drops_other_controls() {
        assert_eq!(
            printable("plain, with\ttab\nand line"),
            "plain, with\ttab\nand line"
        );
        assert_eq!(
            printable("\x1b[1;32mgreen\x1b[0m"),
            "\x1b[1;32mgreen\x1b[0m"
        );

        let clipboard = printable("title\x1b]52;c;ZXZpbA==\x07");
        let cursor = printable("shown\x1b[2K\x1b[1Ahidden\rover");
        let late_control = printable("caf\u{e9}\u{9b}31m");

        assert_eq!(clipboard, "title\u{fffd}]52;c;ZXZpbA==\u{fffd}");
        assert_eq!(cursor, "shown\u{fffd}[2K\u{fffd}[1Ahidden\u{fffd}over");
        assert_eq!(late_control, "caf\u{e9}\u{fffd}31m");

        assert_eq!(printable("one\r\ntwo\rthree"), "one\ntwo\u{fffd}three");
        assert_eq!(
            plain("\x1b[8mhidden\x1b[0m"),
            "\u{fffd}[8mhidden\u{fffd}[0m"
        );
    }

    #[test]
    fn test_renderer_new_json() {
        let r = Renderer::new(OutputMode::Json);

        assert!(r.is_json());

        assert!(!r.is_human());
        assert!(!r.is_silent());

        assert_eq!(r.mode(), OutputMode::Json);
    }

    #[test]
    fn test_renderer_new_human() {
        let r = Renderer::new(OutputMode::Human);

        assert!(!r.is_json());

        assert!(r.is_human());
        assert!(!r.is_silent());

        assert_eq!(r.mode(), OutputMode::Human);
    }

    #[test]
    fn test_renderer_new_silent() {
        let r = Renderer::new(OutputMode::Silent);

        assert!(!r.is_json());

        assert!(!r.is_human());
        assert!(r.is_silent());

        assert_eq!(r.mode(), OutputMode::Silent);
    }

    #[test]
    fn test_renderer_with_theme() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        assert!(r.is_human());
    }

    #[test]
    fn test_write_result_json_outputs_value() {
        let r = Renderer::new(OutputMode::Json);

        let val = serde_json::json!({"key": "value"});
        r.write_result(&val);
    }

    #[test]
    fn test_write_result_human_is_noop() {
        let r = Renderer::new(OutputMode::Human);

        let val = serde_json::json!({"key": "value"});
        r.write_result(&val);
    }

    #[test]
    fn test_write_result_silent_is_noop() {
        let r = Renderer::new(OutputMode::Silent);

        let val = serde_json::json!({"key": "value"});
        r.write_result(&val);
    }

    #[test]
    fn test_write_value_human() {
        let r = Renderer::new(OutputMode::Human);
        r.write_value("hello");
    }

    #[test]
    fn test_write_value_silent_is_noop() {
        let r = Renderer::new(OutputMode::Silent);
        r.write_value("hello");
    }

    #[test]
    fn test_write_error_json() {
        let r = Renderer::new(OutputMode::Json);
        r.write_error("something failed", Some("try again"));
    }

    #[test]
    fn test_write_error_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.write_error("something failed", Some("try again"));
    }

    #[test]
    fn test_write_error_silent_is_noop() {
        let r = Renderer::new(OutputMode::Silent);
        r.write_error("something failed", None);
    }

    #[test]
    fn test_write_error_without_hint() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.write_error("something failed", None);
    }

    #[test]
    fn test_rate_limit_details_include_reset_metadata() {
        let error = RateLimitError::new(
            "Rate limit reached.",
            time::OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
            2,
            100,
        );
        let details = rate_limit_details(&error);
        let hint = rate_limit_hint(&error);

        assert!(details["reset_at"].is_string());
        assert_eq!(details["remaining"], 2);
        assert_eq!(details["limit"], 100);
        assert!(hint.contains("remaining quota: 2/100"));
    }

    #[test]
    fn test_rate_limit_details_handle_missing_reset_metadata() {
        let error = RateLimitError::new(
            "Rate limit reached.",
            time::OffsetDateTime::UNIX_EPOCH,
            0,
            60,
        );
        let details = rate_limit_details(&error);
        let hint = rate_limit_hint(&error);

        assert!(details["reset_at"].is_null());
        assert!(hint.contains("reset time is unavailable"));
    }

    #[test]
    fn test_write_rate_limit_error() {
        let renderer = Renderer::new(OutputMode::Json);
        let error = GitfleetError::from(RateLimitError::new(
            "Rate limit reached.",
            time::OffsetDateTime::UNIX_EPOCH,
            0,
            60,
        ));

        renderer.write_error_for(&error);
    }

    #[test]
    fn test_render_table_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let rows = vec![
            serde_json::json!({"name": "repo1", "private": false}),
            serde_json::json!({"name": "repo2", "private": true}),
        ];
        r.render_table(&rows, Some("No repos."));
    }

    #[test]
    fn test_render_table_no_quotes() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let rows = vec![serde_json::json!({"name": "myrepo", "count": 42})];
        r.render_table(&rows, None);
    }

    #[test]
    fn test_render_table_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);

        let rows = vec![serde_json::json!({"name": "repo1"})];
        r.render_table(&rows, Some("No repos."));
    }

    #[test]
    fn test_render_table_empty_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_table(&[], Some("No items."));
    }

    #[test]
    fn test_render_table_empty_no_message() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_table(&[], None);
    }

    #[test]
    fn test_render_summary_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_summary(
            "Repository",
            &[
                ("Name", "org/repo".to_string()),
                ("Private", "false".to_string()),
            ],
        );
    }

    #[test]
    fn test_render_indented_summary_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_indented_summary(
            "Repository",
            &[
                ("Name", "org/repo".to_string()),
                ("Private", "false".to_string()),
            ],
            2,
        );
    }

    #[test]
    fn test_render_summary_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_summary("Repository", &[("Name", "org/repo".to_string())]);
    }

    #[test]
    fn test_render_indented_summary_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_indented_summary("Repository", &[("Name", "org/repo".to_string())], 2);
    }

    #[test]
    fn test_render_success_box_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_success_box("Created", "org/new-repo");
    }

    #[test]
    fn test_render_success_box_json() {
        let r = Renderer::new(OutputMode::Json);
        r.render_success_box("Created", "org/new-repo");
    }

    #[test]
    fn test_render_error_box_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_error_box("Failed", "could not delete");
    }

    #[test]
    fn test_render_info_box_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_info_box("Info", "details here");
    }

    #[test]
    fn test_render_warning_box_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_warning_box("Warning", "be careful");
    }

    #[test]
    fn test_render_panel() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_panel("Repository", "org/repo\nprivate: false");
    }

    #[test]
    fn test_render_status_open() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let s = r.render_status("open");

        assert!(!s.is_empty());
    }

    #[test]
    fn test_render_status_closed() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let s = r.render_status("closed");

        assert!(!s.is_empty());
    }

    #[test]
    fn test_render_status_merged() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let s = r.render_status("merged");

        assert!(!s.is_empty());
    }

    #[test]
    fn test_render_status_pending() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let s = r.render_status("pending");

        assert!(!s.is_empty());
    }

    #[test]
    fn test_render_status_unknown() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let s = r.render_status("unknown");

        assert!(!s.is_empty());
    }

    #[test]
    fn test_render_list_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_list(
            &["item1".to_string(), "item2".to_string()],
            Some("No items."),
        );
    }

    #[test]
    fn test_render_list_empty_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_list(&[], Some("No items."));
    }

    #[test]
    fn test_render_list_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_list(&["a".to_string()], None);
    }

    #[test]
    fn test_render_section_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_section("Details");
    }

    #[test]
    fn test_render_section_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_section("Details");
    }

    #[test]
    fn test_render_key_values_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_key_values(&[("Key", "value".to_string())]);
    }

    #[test]
    fn test_render_key_values_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_key_values(&[("Key", "value".to_string())]);
    }

    #[test]
    fn test_log_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.log("some message");
    }

    #[test]
    fn test_log_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.log("some message");
    }

    #[test]
    fn test_render_box_human_success() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_box("content", "success");
    }

    #[test]
    fn test_render_box_human_error() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_box("content", "error");
    }

    #[test]
    fn test_render_box_human_warning() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_box("content", "warning");
    }

    #[test]
    fn test_render_box_human_info() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_box("content", "info");
    }

    #[test]
    fn test_render_box_human_unknown_style() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);
        r.render_box("content", "unknown");
    }

    #[test]
    fn test_render_box_json_is_noop() {
        let r = Renderer::new(OutputMode::Json);
        r.render_box("content", "success");
    }

    #[test]
    fn test_json_to_string_string() {
        assert_eq!(json_to_string(&serde_json::json!("hello")), "hello");
    }

    #[test]
    fn test_json_to_string_bool() {
        assert_eq!(json_to_string(&serde_json::json!(true)), "true");
    }

    #[test]
    fn test_json_to_string_number() {
        assert_eq!(json_to_string(&serde_json::json!(42)), "42");
    }

    #[test]
    fn test_json_to_string_null() {
        assert_eq!(json_to_string(&serde_json::Value::Null), "");
    }

    #[test]
    fn test_spinner_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let pb = r.spinner("Loading...");
        pb.finish_and_clear();
    }

    #[test]
    fn test_spinner_json_hidden() {
        let r = Renderer::new(OutputMode::Json);

        let pb = r.spinner("Loading...");
        pb.finish_and_clear();
    }

    #[test]
    fn test_progress_bar_human() {
        let r = Renderer::new(OutputMode::Human).with_theme(Theme::Dark);

        let pb = r.progress_bar(10, "Processing...");
        pb.finish_and_clear();
    }
}
