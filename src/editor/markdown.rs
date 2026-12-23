use crate::constants::editor::{
    WELCOME_ACTION_NEW_FILE, WELCOME_ACTION_OPEN_FILE, WELCOME_ACTION_OPEN_FOLDER,
};
use crate::services::window::decode_file_uri_path;
use egui::{Context, OutputCommand};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeAction {
    NewFile,
    OpenFile,
    OpenFolder,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct OpenedMarkdownLinks {
    pub welcome_actions: Vec<WelcomeAction>,
    pub external_urls: Vec<String>,
    pub local_paths: Vec<String>,
}

#[derive(Debug, Default)]
pub struct MarkdownPreviewEngine {
    cache: CommonMarkCache,
}

impl MarkdownPreviewEngine {
    pub fn show(
        &mut self,
        id: egui::Id,
        ui: &mut egui::Ui,
        markdown: &str,
        base_file_path: Option<&str>,
    ) {
        let mut viewer = CommonMarkViewer::new();
        if let Some(uri_prefix) = base_file_uri_prefix(base_file_path) {
            viewer = viewer.default_implicit_uri_scheme(uri_prefix);
        }
        viewer.show_with_id(id, ui, &mut self.cache, markdown);
    }
}

pub fn base_file_uri_prefix(file_path: Option<&str>) -> Option<String> {
    let raw = file_path?.replace('\\', "/");
    let slash_idx = raw.rfind('/')?;
    let parent = &raw[..slash_idx];
    if parent.is_empty() {
        return Some("file:///".to_owned());
    }
    let trimmed = parent.trim_end_matches('/');
    if trimmed.is_empty() {
        return Some("file:///".to_owned());
    }
    if let Some(unc) = trimmed.strip_prefix("//") {
        return Some(format!("file://{unc}/"));
    }
    if trimmed.starts_with('/') {
        return Some(format!("file://{trimmed}/"));
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Some(format!("file:///{trimmed}/"));
    }
    Some(format!("file://{trimmed}/"))
}

fn has_non_file_uri_scheme(value: &str) -> bool {
    let Some((scheme, _)) = value.split_once(':') else {
        return false;
    };
    if scheme.len() == 1 && scheme.as_bytes()[0].is_ascii_alphabetic() {
        return false;
    }
    !scheme.is_empty()
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
}

fn parse_local_file_url(url: &str, base_file_path: Option<&str>) -> Option<String> {
    let without_fragment = url.split('#').next().unwrap_or(url);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    if without_query.is_empty() || without_query == "file://" || without_query == "file:///" {
        return None;
    }
    let file_uri = if without_query.starts_with("file://") {
        without_query.to_owned()
    } else if has_non_file_uri_scheme(without_query) {
        return None;
    } else if without_query.starts_with('/') {
        format!("file://{without_query}")
    } else {
        let bytes = without_query.as_bytes();
        let is_windows_drive =
            bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        if is_windows_drive {
            format!("file:///{}", without_query.replace('\\', "/"))
        } else {
            let prefix = base_file_uri_prefix(base_file_path)?;
            format!("{prefix}{}", without_query.replace('\\', "/"))
        }
    };
    let path = decode_file_uri_path(&file_uri)?;
    let path_str = path.to_str()?;
    if path_str.is_empty() {
        return None;
    }
    Some(path_str.to_owned())
}

pub fn drain_opened_links(ctx: &Context, base_file_path: Option<&str>) -> OpenedMarkdownLinks {
    let mut links = OpenedMarkdownLinks::default();

    ctx.output_mut(|output| {
        let mut remaining = Vec::with_capacity(output.commands.len());
        for command in output.commands.drain(..) {
            match command {
                OutputCommand::OpenUrl(open_url) => match open_url.url.as_str() {
                    WELCOME_ACTION_NEW_FILE => links.welcome_actions.push(WelcomeAction::NewFile),
                    WELCOME_ACTION_OPEN_FILE => links.welcome_actions.push(WelcomeAction::OpenFile),
                    WELCOME_ACTION_OPEN_FOLDER => {
                        links.welcome_actions.push(WelcomeAction::OpenFolder);
                    }
                    url if url.starts_with("https://") || url.starts_with("http://") => {
                        links.external_urls.push(url.to_owned());
                    }
                    url if let Some(local_path) = parse_local_file_url(url, base_file_path) => {
                        links.local_paths.push(local_path);
                    }
                    _ => {}
                },
                other => remaining.push(other),
            }
        }
        output.commands = remaining;
    });

    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_file_uri_prefixes_for_posix_and_windows_paths() {
        assert_eq!(
            base_file_uri_prefix(Some("/home/user/project/README.md")),
            Some("file:///home/user/project/".to_owned())
        );
        assert_eq!(
            base_file_uri_prefix(Some("/README.md")),
            Some("file:///".to_owned())
        );
        assert_eq!(
            base_file_uri_prefix(Some(r"C:\Users\dev\codify\README.md")),
            Some("file:///C:/Users/dev/codify/".to_owned())
        );
        assert_eq!(base_file_uri_prefix(Some("README.md")), None);
        assert_eq!(base_file_uri_prefix(None), None);
    }

    #[test]
    fn parses_local_file_urls_for_markdown_links() {
        let base_posix = Some("/home/user/project/README.md");
        assert_eq!(
            parse_local_file_url("LICENSE", base_posix),
            Some("/home/user/project/LICENSE".to_owned())
        );
        assert_eq!(
            parse_local_file_url("./docs/guide.md#intro", base_posix),
            Some("/home/user/project/./docs/guide.md".to_owned())
        );
        assert_eq!(
            parse_local_file_url("../Cargo.toml?raw=1", base_posix),
            Some("/home/user/project/../Cargo.toml".to_owned())
        );
        assert_eq!(
            parse_local_file_url("my%20docs/notes%201.md", base_posix),
            Some("/home/user/project/my docs/notes 1.md".to_owned())
        );
        assert_eq!(parse_local_file_url("LICENSE", None), None);
        assert_eq!(
            parse_local_file_url("file:///home/user/project/LICENSE", base_posix),
            Some("/home/user/project/LICENSE".to_owned())
        );
        assert_eq!(
            parse_local_file_url("file:///home/user/project/./docs/guide.md#intro", base_posix),
            Some("/home/user/project/./docs/guide.md".to_owned())
        );
        assert_eq!(
            parse_local_file_url("file:///home/user/project/../Cargo.toml?raw=1", base_posix),
            Some("/home/user/project/../Cargo.toml".to_owned())
        );
        assert_eq!(
            parse_local_file_url("file:///home/user/my%20docs/notes%201.md", base_posix),
            Some("/home/user/my docs/notes 1.md".to_owned())
        );
        let expected_windows = if cfg!(target_os = "windows") {
            Some("C:/Users/dev/LICENSE".to_owned())
        } else {
            Some("/C:/Users/dev/LICENSE".to_owned())
        };
        assert_eq!(
            parse_local_file_url("file:///C:/Users/dev/LICENSE", None),
            expected_windows
        );
        assert_eq!(
            parse_local_file_url("LICENSE", Some(r"C:\Users\dev\README.md")),
            expected_windows
        );
        assert_eq!(parse_local_file_url("mailto:test@example.com", base_posix), None);
        assert_eq!(parse_local_file_url("tel:+123456789", base_posix), None);
        assert_eq!(parse_local_file_url("#section", base_posix), None);
        assert_eq!(parse_local_file_url("file://", base_posix), None);
        assert_eq!(parse_local_file_url("file:///", base_posix), None);
    }

    #[test]
    fn drain_opened_links_resolves_relative_markdown_targets() {
        let ctx = Context::default();
        ctx.output_mut(|output| {
            output
                .commands
                .push(OutputCommand::OpenUrl(egui::OpenUrl::new_tab("LICENSE")));
            output.commands.push(OutputCommand::OpenUrl(
                egui::OpenUrl::new_tab("https://example.com"),
            ));
            output.commands.push(OutputCommand::OpenUrl(
                egui::OpenUrl::new_tab("mailto:dev@example.com"),
            ));
        });

        let links = drain_opened_links(&ctx, Some("/home/user/codify/README.md"));
        assert_eq!(links.local_paths, vec!["/home/user/codify/LICENSE"]);
        assert_eq!(links.external_urls, vec!["https://example.com"]);
        assert!(links.welcome_actions.is_empty());
    }
}
