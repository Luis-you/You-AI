//! Skills 技能系统（本地）：技能包 = `skills/<name>/SKILL.md`（frontmatter + 正文）。
//! 启用的技能正文按预算注入 Agent 系统提示（preamble），作为可复用的行为/流程模板。

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkillPackage {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) version: String,
    pub(crate) enabled: bool,
    pub(crate) body: String,
}

pub(crate) fn skills_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills")
}

/// 技能身份一律使用目录名（安全单源）；frontmatter 的 name 仅作展示，不一致时忽略。
fn is_safe_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('*')
        && !name.contains('?')
        && !name.contains('"')
        && !name.contains('<')
        && !name.contains('>')
        && !name.contains('|')
}

/// 解析 SKILL.md：`---` 分隔的 YAML 前端（name/description/version）+ 正文。
fn parse_skill_md(content: &str) -> Option<(String, String, String, String)> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }
    let rest = &trimmed[3..];
    let end = rest.find("\n---")?;
    let frontmatter = &rest[..end];
    let body = rest[end + 4..].trim().to_string();
    let mut name = None;
    let mut description = None;
    let mut version = "1.0.0".to_string();
    for line in frontmatter.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("name:") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("description:") {
            description = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("version:") {
            version = value.trim().to_string();
        }
    }
    Some((name?, description.unwrap_or_default(), version, body))
}

/// 扫描技能目录（子目录含 SKILL.md 即技能）。
pub(crate) fn scan_skills(data_dir: &Path, enabled: &[String]) -> Vec<SkillPackage> {
    let dir = skills_dir(data_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut skills = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()).map(String::from) else {
            continue;
        };
        let skill_file = path.join("SKILL.md");
        let Ok(content) = std::fs::read_to_string(&skill_file) else {
            continue;
        };
        let Some((_parsed_name, description, version, body)) = parse_skill_md(&content) else {
            continue;
        };
        if body.is_empty() {
            continue;
        }
        // 身份使用目录名；frontmatter name 仅展示用（不一致不影响操作）。
        skills.push(SkillPackage {
            name: name.clone(),
            description,
            version,
            enabled: enabled.iter().any(|item| item == &name),
            body,
        });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

/// 导入技能：把文件夹（含 SKILL.md）复制到 skills/ 目录。
pub(crate) fn import_skill(data_dir: &Path, source: &Path) -> Result<String, String> {
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "无法识别技能文件夹名称。".to_string())?
        .to_string();
    if !is_safe_component(&name) {
        return Err("技能文件夹名称包含不安全字符。".to_string());
    }
    // 技能名 = 工具名：与内置工具同名会静默顶替内置实现（含审批门），必须拒绝。
    if crate::agent_tools::builtin_tool_names().contains(&name) {
        return Err(format!("技能名「{name}」与内置工具重名，请改名后再导入。"));
    }
    if !source.join("SKILL.md").is_file() {
        return Err("所选文件夹中没有 SKILL.md，不是有效的技能包。".to_string());
    }
    let target = skills_dir(data_dir).join(&name);
    if target.exists() {
        return Err(format!("技能「{name}」已存在。"));
    }
    copy_dir(source, &target).map_err(|error| format!("无法导入技能：{error}"))?;
    Ok(name)
}

pub(crate) fn delete_skill(data_dir: &Path, name: &str) -> Result<(), String> {
    if !is_safe_component(name) {
        return Err("技能名称不合法。".to_string());
    }
    let skills_root = skills_dir(data_dir);
    let target = skills_root.join(name);
    // 规范化后必须仍位于 skills 根目录内（防路径穿越/符号链接逃逸）。
    let canonical_root = skills_root
        .canonicalize()
        .map_err(|_| format!("无法解析技能目录：{}", skills_root.display()))?;
    let canonical_target = target
        .canonicalize()
        .map_err(|_| format!("技能「{name}」不存在。"))?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err("技能路径不在技能目录内，拒绝删除。".to_string());
    }
    std::fs::remove_dir_all(&canonical_target).map_err(|error| format!("无法删除技能：{error}"))
}

fn copy_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        // 跳过符号链接/junction，避免递归复制与逃逸。
        let metadata = std::fs::symlink_metadata(&from)?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// 技能即工具模式下的技能清单（名字 + 一行描述，轻量注入，提示模型可用技能）。
pub(crate) fn build_skill_catalog(data_dir: &Path, enabled: &[String]) -> String {
    let mut lines = Vec::new();
    for skill in scan_skills(data_dir, enabled) {
        if !skill.enabled {
            continue;
        }
        let description = skill.description.chars().take(60).collect::<String>();
        lines.push(format!("- {skill}（{description}）", skill = skill.name));
    }
    if lines.is_empty() {
        return String::new();
    }
    format!("已启用的技能（需要时调用对应工具执行）：\n{}", lines.join("\n"))
}

/// 返回启用的技能包列表（供技能工具注册）。
pub(crate) fn list_enabled_skills(data_dir: &Path, enabled: &[String]) -> Vec<SkillPackage> {
    scan_skills(data_dir, enabled)
        .into_iter()
        .filter(|skill| skill.enabled)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skill_frontmatter_and_body() {
        let content = "---\nname: 代码评审\ndescription: 按项目规范评审改动\nversion: 2.1.0\n---\n\n评审时先看 diff 再读上下文。";
        let (name, description, version, body) = parse_skill_md(content).expect("parse");
        assert_eq!(name, "代码评审");
        assert_eq!(description, "按项目规范评审改动");
        assert_eq!(version, "2.1.0");
        assert!(body.contains("先看 diff"));
    }

    #[test]
    fn rejects_content_without_frontmatter() {
        assert!(parse_skill_md("# 没有 frontmatter 的文档").is_none());
    }

    #[test]
    fn import_and_scan_roundtrip() {
        let dir = std::env::temp_dir().join(format!("you-ai-skill-test-{}", std::process::id()));
        let source = dir.join("my-skill");
        std::fs::create_dir_all(source.join("references")).expect("create source");
        std::fs::write(
            source.join("SKILL.md"),
            "---\nname: my-skill\ndescription: 测试技能\n---\n正文内容",
        )
        .expect("write skill");
        std::fs::write(source.join("references").join("notes.md"), "参考资料").expect("write ref");

        import_skill(&dir, &source).expect("import");
        let skills = scan_skills(&dir, &[]);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "my-skill");
        assert!(skills[0].body.contains("正文内容"));
        assert!(!skills[0].enabled);

        delete_skill(&dir, "my-skill").expect("delete");
        assert!(scan_skills(&dir, &[]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
