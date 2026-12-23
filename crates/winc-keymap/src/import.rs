//! 从本机安装的 IDEA 系列编辑器导入快捷键：取得它们当前使用的键位方案，以及用户在方案之上改
//! 过的键。
//!
//! 只读取用户目录中的配置文件，不修改。认不出的操作和按键跳过，导入结果中记有跳过的项列表。

mod idea;
mod ids;

use std::path::{Path, PathBuf};

use super::*;

/// 可以导入快捷键的一处来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// 来源的编辑器。
    pub kind: Editor,
    /// 显示的名称，如「IntelliJ IDEA 2025.3」或「IntelliJ IDEA 2025.3 · My Keymap」。
    pub name: String,
    /// 配置所在的目录。
    pub dir: PathBuf,
    /// IDEA 系列编辑器指定的自定方案名；`None` 时读取当前激活方案。
    pub profile: Option<String>,
}

/// 导入快捷键的编辑器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    /// IDEA 系列编辑器，配置目录中的键位方案为 XML。
    Idea,
}

/// 导入的结果：使用的键位方案、在方案之上改过的键和跳过的项列表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// 键位方案。
    pub preset: Preset,
    /// 改过的键。
    pub custom: Custom,
    /// 认不出的操作或按键标识。
    pub skipped: Vec<String>,
}

/// IDEA 系列编辑器的配置目录名前缀和显示的名称，目录名中前缀之后是版本号（如 `2025.3`）。
const IDEA_PRODUCTS: &[(&str, &str)] = &[
    ("IntelliJIdea", "IntelliJ IDEA"),
    ("IdeaIC", "IntelliJ IDEA CE"),
    ("PyCharm", "PyCharm"),
    ("PyCharmCE", "PyCharm CE"),
    ("WebStorm", "WebStorm"),
    ("GoLand", "GoLand"),
    ("CLion", "CLion"),
    ("RustRover", "RustRover"),
    ("PhpStorm", "PhpStorm"),
    ("Rider", "Rider"),
    ("RubyMine", "RubyMine"),
    ("DataGrip", "DataGrip"),
];

/// 返回本机可以导入快捷键的来源：IDEA 系列编辑器各取最新的版本。
pub fn find_sources() -> Vec<Source> {
    let Some(root) = winc_config::files::user_config_root() else {
        return Vec::new();
    };
    idea_sources(&root.join("JetBrains"))
}

/// 返回 IDEA 系列编辑器的配置目录 `root` 下各产品最新版本的来源，按产品在
/// [`IDEA_PRODUCTS`] 中的顺序排列。
fn idea_sources(root: &Path) -> Vec<Source> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    // 各产品最新的版本号和目录。
    let mut newest: Vec<(usize, Vec<u32>, String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // 前缀可能是另一个产品的前缀（`PyCharm` 与 `PyCharmCE`），取版本号能读出的那个。
        let found = (IDEA_PRODUCTS.iter().enumerate()).find_map(|(i, &(prefix, _))| {
            let version = name.strip_prefix(prefix)?;
            let parts: Option<Vec<u32>> = version.split('.').map(|p| p.parse().ok()).collect();
            parts
                .filter(|p| !p.is_empty())
                .map(|p| (i, p, version.to_owned()))
        });
        let Some((product, parts, version)) = found else {
            continue;
        };
        match newest.iter_mut().find(|(p, ..)| *p == product) {
            Some(slot) if slot.1 >= parts => {}
            Some(slot) => *slot = (product, parts, version, entry.path()),
            None => newest.push((product, parts, version, entry.path())),
        }
    }
    newest.sort_by_key(|(product, ..)| *product);
    let mut out = Vec::new();
    for (product, _, version, dir) in newest {
        let base = format!("{} {version}", IDEA_PRODUCTS[product].1);
        let profiles = idea::list_profiles(&dir, Os::CURRENT);
        if profiles.is_empty() {
            out.push(Source {
                kind: Editor::Idea,
                name: base,
                dir,
                profile: None,
            });
            continue;
        }
        let has_active = profiles.iter().any(|(_, active)| *active);
        if profiles.len() == 1 && has_active {
            let (profile, _) = profiles.into_iter().next().unwrap();
            out.push(Source {
                kind: Editor::Idea,
                name: format!("{base} · {profile}"),
                dir,
                profile: Some(profile),
            });
            continue;
        }
        if !has_active {
            out.push(Source {
                kind: Editor::Idea,
                name: base.clone(),
                dir: dir.clone(),
                profile: None,
            });
        }
        for (profile, _) in profiles {
            out.push(Source {
                kind: Editor::Idea,
                name: format!("{base} · {profile}"),
                dir: dir.clone(),
                profile: Some(profile),
            });
        }
    }
    out
}

/// 读取来源 `source` 中的快捷键，按键写法取 `os` 上的。
///
/// # Errors
///
/// 文件无法读取或格式无效时返回界面语言的原因。
pub fn read(source: &Source, os: Os) -> Result<Imported, String> {
    match source.kind {
        Editor::Idea => idea::read(&source.dir, source.profile.as_deref(), os),
    }
}

/// 读取独立的键位方案文件 `path`（支持 `JetBrains` XML）。
///
/// # Errors
///
/// 文件无法读取或格式无效时返回界面语言的原因。
pub fn read_file(path: &Path, _os: Os) -> Result<Imported, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("xml") => idea::read_file(path),
        _ => {
            let shown = path.display().to_string();
            let text = std::fs::read_to_string(path).map_err(|e| {
                let error = e.to_string();
                winc_i18n::t!(
                    "keymap-import-read-failed",
                    path = shown.as_str(),
                    error = error
                )
            })?;
            match text.trim_start().as_bytes().first() {
                Some(b'<') => idea::parse_file_text(&text, &shown, path.parent()),
                _ => Err(winc_i18n::t!(
                    "keymap-import-invalid",
                    path = shown.as_str()
                )),
            }
        }
    }
}
