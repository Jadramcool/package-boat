//! 系统剪贴板读取：优先识别文件管理器复制的文件路径，再回退到普通文本。
//!
//! 文件列表只登记路径，不读取文件内容；虚拟文件或非本地文件不会伪装成可共享路径。

use crate::error::AppError;
use arboard::{Clipboard, Error as ClipboardError};
use serde::Serialize;
use std::path::PathBuf;

/// 前端一次粘贴需要区分的内容类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClipboardContent {
    Files { paths: Vec<String> },
    Text { text: String },
    Empty,
}

/// 读取系统剪贴板。文件列表优先于文本，避免文件管理器附带的文件名文本抢先命中。
pub fn read_clipboard_content() -> Result<ClipboardContent, AppError> {
    let mut clipboard = Clipboard::new().map_err(map_clipboard_error)?;
    let file_paths = match clipboard.get().file_list() {
        Ok(paths) if !paths.is_empty() => paths,
        Ok(_) | Err(ClipboardError::ContentNotAvailable) => Vec::new(),
        Err(error) => return Err(map_clipboard_error(error)),
    };

    let text = if file_paths.is_empty() {
        match clipboard.get().text() {
            Ok(text) => Some(text),
            Err(ClipboardError::ContentNotAvailable) => None,
            Err(error) => return Err(map_clipboard_error(error)),
        }
    } else {
        None
    };

    Ok(classify_clipboard(file_paths, text))
}

fn classify_clipboard(file_paths: Vec<PathBuf>, text: Option<String>) -> ClipboardContent {
    if !file_paths.is_empty() {
        let paths = file_paths
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|path| !path.trim().is_empty())
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            return ClipboardContent::Files { paths };
        }
    }

    match text {
        Some(text) if !text.trim().is_empty() => ClipboardContent::Text { text },
        _ => ClipboardContent::Empty,
    }
}

fn map_clipboard_error(error: ClipboardError) -> AppError {
    let message = match error {
        ClipboardError::ClipboardOccupied => "系统剪贴板正被其他程序占用，请稍后重试".to_string(),
        ClipboardError::ClipboardNotSupported => "当前系统环境不支持读取剪贴板".to_string(),
        ClipboardError::ContentNotAvailable => "剪贴板里没有可粘贴的文件或文本".to_string(),
        ClipboardError::ConversionFailure => "剪贴板内容格式无法识别".to_string(),
        other => format!("读取系统剪贴板失败：{other}"),
    };
    AppError::new(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_paths_take_priority_over_text() {
        let content = classify_clipboard(
            vec![PathBuf::from("/tmp/report.pdf")],
            Some("report.pdf".to_string()),
        );
        assert_eq!(
            content,
            ClipboardContent::Files {
                paths: vec!["/tmp/report.pdf".to_string()]
            }
        );
    }

    #[test]
    fn text_is_preserved_exactly() {
        let content = classify_clipboard(Vec::new(), Some("  keep spaces  \n".to_string()));
        assert_eq!(
            content,
            ClipboardContent::Text {
                text: "  keep spaces  \n".to_string()
            }
        );
    }

    #[test]
    fn blank_or_missing_content_is_empty() {
        assert_eq!(
            classify_clipboard(Vec::new(), Some(" \n\t".to_string())),
            ClipboardContent::Empty
        );
        assert_eq!(
            classify_clipboard(Vec::new(), None),
            ClipboardContent::Empty
        );
    }
}
