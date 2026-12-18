//! Suggested commit messages, the way GitHub Desktop and VS Code do it: a plain
//! "Update foo.rs" built from the file list. No model, nothing to download.

use crate::git::{ChangeKind, FileChange};

/// Just the first line, e.g. "Update ui.rs and app.rs".
pub fn title(changes: &[FileChange]) -> String {
    message(changes).lines().next().unwrap_or("").to_string()
}

/// First line plus a short list of what changed.
pub fn message(changes: &[FileChange]) -> String {
    if changes.is_empty() {
        return String::new();
    }
    let n = changes.len();
    let names: Vec<String> = changes
        .iter()
        .map(|c| std::path::Path::new(&c.path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or(c.path.clone()))
        .collect();
    let all = |k: ChangeKind| changes.iter().all(|c| c.kind == k);
    let verb = if all(ChangeKind::New) {
        "Add"
    } else if all(ChangeKind::Deleted) {
        "Remove"
    } else if all(ChangeKind::Renamed) {
        "Rename"
    } else {
        "Update"
    };
    let topic = common_topic(changes);
    let title = match n {
        1 => format!("{verb} {}", names[0]),
        2 => format!("{verb} {} and {}", names[0], names[1]),
        _ => match topic {
            Some(t) => format!("{verb} {t} ({n} files)"),
            None => format!("{verb} {}, {} and {} more", names[0], names[1], n - 2),
        },
    };
    let mut body = String::new();
    for c in changes.iter().take(6) {
        body.push_str(&format!("- {} {}", c.kind.word().to_lowercase(), c.path));
        if c.added + c.removed > 0 {
            body.push_str(&format!(" (+{} −{})", c.added, c.removed));
        }
        body.push('\n');
    }
    if n > 6 {
        body.push_str(&format!("- and {} more files\n", n - 6));
    }
    format!("{title}\n\n{}", body.trim_end())
}

fn common_topic(changes: &[FileChange]) -> Option<String> {
    let first = std::path::Path::new(&changes.first()?.path).parent()?.to_string_lossy().into_owned();
    if first.is_empty() {
        let exts: std::collections::BTreeSet<_> = changes
            .iter()
            .filter_map(|c| std::path::Path::new(&c.path).extension().map(|e| e.to_string_lossy().into_owned()))
            .collect();
        return (exts.len() == 1).then(|| format!("{} files", exts.into_iter().next().unwrap()));
    }
    changes
        .iter()
        .all(|c| c.path.starts_with(&first))
        .then(|| first.rsplit('/').next().unwrap_or(&first).to_string())
}
