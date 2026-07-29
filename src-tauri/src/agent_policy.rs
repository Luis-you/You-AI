//! Agent 行动的统一权限边界。
//!
//! 任何未来的终端、文件或联网工具都必须先在这里取得决策；“全部允许”
//! 只跳过常规确认，永远不能越过不可恢复操作的硬性禁止规则。

use crate::settings::AgentPermissionMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AgentOperation {
    ReadFile,
    WriteFile,
    RunCommand,
    NetworkRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AgentPermissionDecision {
    Allow,
    RequireApproval,
    Block,
}

pub(crate) fn decide(
    mode: AgentPermissionMode,
    operation: AgentOperation,
    detail: &str,
) -> AgentPermissionDecision {
    if matches!(operation, AgentOperation::RunCommand) && is_hard_blocked_command(detail) {
        return AgentPermissionDecision::Block;
    }

    match (mode, operation) {
        (_, AgentOperation::ReadFile | AgentOperation::NetworkRequest) => {
            AgentPermissionDecision::Allow
        }
        (AgentPermissionMode::Yolo, _) => AgentPermissionDecision::Allow,
        (AgentPermissionMode::Ask, _) => AgentPermissionDecision::RequireApproval,
    }
}

fn is_hard_blocked_command(command: &str) -> bool {
    let normalized = command.trim().to_ascii_lowercase();
    [
        "format ",
        "diskpart",
        "clear-disk",
        "remove-partition",
        "shutdown",
        "restart-computer",
        "stop-computer",
        "bcdedit",
        "\\\\.\\physicaldrive",
        "/dev/",
    ]
    .iter()
    .any(|pattern| normalized.contains(pattern))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yolo_skips_only_regular_approval() {
        assert_eq!(
            decide(
                AgentPermissionMode::Yolo,
                AgentOperation::WriteFile,
                "C:\\work\\note.txt"
            ),
            AgentPermissionDecision::Allow
        );
        assert_eq!(
            decide(
                AgentPermissionMode::Ask,
                AgentOperation::WriteFile,
                "C:\\work\\note.txt"
            ),
            AgentPermissionDecision::RequireApproval
        );
    }

    #[test]
    fn irreversible_commands_remain_blocked_in_yolo() {
        assert_eq!(
            decide(
                AgentPermissionMode::Yolo,
                AgentOperation::RunCommand,
                "format C: /q"
            ),
            AgentPermissionDecision::Block
        );
        assert_eq!(
            decide(
                AgentPermissionMode::Yolo,
                AgentOperation::RunCommand,
                "cargo test"
            ),
            AgentPermissionDecision::Allow
        );
    }

    #[test]
    fn web_search_is_allowed_without_a_write_confirmation() {
        assert_eq!(
            decide(
                AgentPermissionMode::Ask,
                AgentOperation::NetworkRequest,
                "北京天气"
            ),
            AgentPermissionDecision::Allow
        );
    }
}
