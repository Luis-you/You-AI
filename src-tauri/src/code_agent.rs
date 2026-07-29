use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_LIST_ENTRIES: usize = 500;
const MAX_SEARCH_RESULTS: usize = 200;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_SEARCH_FILE_BYTES: u64 = 256 * 1024;
const MAX_QUERY_CHARS: usize = 256;
const WORKER_TIMEOUT: Duration = Duration::from_secs(5);
const DIRECTORY_WORKER_TIMEOUT: Duration = Duration::from_secs(15);
const APPROVAL_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_GIT_OUTPUT_BYTES: usize = 256 * 1024;
const TEST_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_TEST_OUTPUT_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodeTaskStatus {
    Active,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReadOnlyTool {
    ListFiles,
    ReadFile,
    SearchText,
    ApplyPatch,
    CreateFile,
    RestorePatch,
    GitStatus,
    GitDiff,
    RunTest,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeAuditEntry {
    pub at_ms: u64,
    pub tool: ReadOnlyTool,
    pub relative_path: Option<String>,
    pub outcome: CodeAuditOutcome,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeAuditOutcome {
    Allowed,
    Denied,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeTaskView {
    pub id: String,
    pub goal: String,
    pub workspace: String,
    pub status: CodeTaskStatus,
    pub created_at_ms: u64,
    pub allowed_tools: Vec<ReadOnlyTool>,
    pub audit: Vec<CodeAuditEntry>,
    pub pending_patch: Option<PatchProposalView>,
    pub latest_backup: Option<BackupView>,
    pub pending_test: Option<TestProposalView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchProposalView {
    pub approval_token: String,
    pub relative_path: String,
    pub expected_content: String,
    pub replacement: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupView {
    pub relative_path: String,
    pub backup_path: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestProposalView {
    pub approval_token: String,
    pub id: String,
    pub label: String,
    pub timeout_seconds: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResultView {
    pub id: String,
    pub label: String,
    pub success: bool,
    pub output: String,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
struct TaskContext {
    id: String,
    goal: String,
    workspace: PathBuf,
    status: CodeTaskStatus,
    created_at_ms: u64,
    audit: VecDeque<CodeAuditEntry>,
    pending_patch: Option<PendingPatch>,
    latest_backup: Option<BackupView>,
    cancel_signal: Arc<AtomicBool>,
    pending_test: Option<PendingTest>,
}

#[derive(Clone, Debug)]
struct PendingPatch {
    approval_token: String,
    operation: PatchOperation,
    created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PatchOperation {
    relative_path: String,
    expected_content: String,
    replacement: String,
}

#[derive(Clone, Debug)]
struct PendingTest {
    approval_token: String,
    specification: DeclaredTest,
    created_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredTest {
    pub id: String,
    pub label: String,
    pub kind: DeclaredTestKind,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredTestKind {
    CargoTest { executable: String },
    PnpmTest { executable: String },
}

impl TaskContext {
    fn view(&self) -> CodeTaskView {
        CodeTaskView {
            id: self.id.clone(),
            goal: self.goal.clone(),
            workspace: display_path_for_user(&self.workspace),
            status: self.status,
            created_at_ms: self.created_at_ms,
            allowed_tools: vec![
                ReadOnlyTool::ListFiles,
                ReadOnlyTool::ReadFile,
                ReadOnlyTool::SearchText,
            ],
            audit: self.audit.iter().cloned().collect(),
            pending_patch: self
                .pending_patch
                .as_ref()
                .map(|pending| PatchProposalView {
                    approval_token: pending.approval_token.clone(),
                    relative_path: pending.operation.relative_path.clone(),
                    expected_content: pending.operation.expected_content.clone(),
                    replacement: pending.operation.replacement.clone(),
                }),
            latest_backup: self.latest_backup.clone(),
            pending_test: self.pending_test.as_ref().map(|pending| TestProposalView {
                approval_token: pending.approval_token.clone(),
                id: pending.specification.id.clone(),
                label: pending.specification.label.clone(),
                timeout_seconds: TEST_TIMEOUT.as_secs(),
            }),
        }
    }

    fn audit(
        &mut self,
        tool: ReadOnlyTool,
        relative_path: Option<String>,
        outcome: CodeAuditOutcome,
        detail: impl Into<String>,
    ) {
        if self.audit.len() == 100 {
            self.audit.pop_front();
        }
        self.audit.push_back(CodeAuditEntry {
            at_ms: unix_time_ms(),
            tool,
            relative_path,
            outcome,
            detail: detail.into(),
        });
    }
}

#[derive(Default)]
pub struct CodeAgentRuntime(Mutex<Option<TaskContext>>);

impl CodeAgentRuntime {
    pub fn start_task(&self, goal: String, workspace: String) -> Result<CodeTaskView, String> {
        let goal = normalize_goal(&goal)?;
        let workspace = authorize_workspace(Path::new(&workspace))?;
        let mut task = self.0.lock().expect("code task lock");
        if task
            .as_ref()
            .is_some_and(|existing| existing.status == CodeTaskStatus::Active)
        {
            return Err("已有进行中的代码任务。请先取消它，再授权新的工作区。".to_string());
        }

        let mut context = TaskContext {
            id: random_id("task")?,
            goal,
            workspace,
            status: CodeTaskStatus::Active,
            created_at_ms: unix_time_ms(),
            audit: VecDeque::new(),
            pending_patch: None,
            latest_backup: None,
            cancel_signal: Arc::new(AtomicBool::new(false)),
            pending_test: None,
        };
        context.audit(
            ReadOnlyTool::ListFiles,
            None,
            CodeAuditOutcome::Allowed,
            "用户已显式授权此工作区；当前仅开放只读工具。",
        );
        let view = context.view();
        *task = Some(context);
        Ok(view)
    }

    pub fn active_task(&self) -> Option<CodeTaskView> {
        self.0
            .lock()
            .expect("code task lock")
            .as_ref()
            .map(TaskContext::view)
    }

    pub fn cancel_task(&self, task_id: &str) -> Result<CodeTaskView, String> {
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        if context.status == CodeTaskStatus::Active {
            context.status = CodeTaskStatus::Cancelled;
            context.cancel_signal.store(true, Ordering::Release);
            context.audit(
                ReadOnlyTool::ListFiles,
                None,
                CodeAuditOutcome::Cancelled,
                "用户已取消代码任务。",
            );
        }
        Ok(context.view())
    }

    pub fn run_read_only(
        &self,
        task_id: &str,
        request: ReadOnlyToolRequest,
    ) -> Result<WorkerResponse, String> {
        let tool = request.tool();
        let relative_path = request.audit_path();
        let (workspace, cancel_signal) = {
            let mut task = self.0.lock().expect("code task lock");
            let context = matching_task(&mut task, task_id)?;
            if context.status != CodeTaskStatus::Active {
                context.audit(
                    tool,
                    relative_path,
                    CodeAuditOutcome::Cancelled,
                    "任务已经取消。",
                );
                return Err("代码任务已经取消。".to_string());
            }
            (
                context.workspace.clone(),
                Arc::clone(&context.cancel_signal),
            )
        };

        let result = run_worker(&workspace, &request, Some(&cancel_signal));
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        match &result {
            Ok(response) => context.audit(
                tool,
                relative_path,
                CodeAuditOutcome::Allowed,
                response.audit_detail(),
            ),
            Err(error) => context.audit(
                tool,
                relative_path,
                if error.contains("拒绝") {
                    CodeAuditOutcome::Denied
                } else {
                    CodeAuditOutcome::Failed
                },
                error.clone(),
            ),
        }
        result
    }

    pub fn git_status(&self, task_id: &str) -> Result<WorkerResponse, String> {
        self.run_read_only(
            task_id,
            ReadOnlyToolRequest::GitStatus {
                git_executable: find_git_executable()?.display().to_string(),
            },
        )
    }

    pub fn git_diff(&self, task_id: &str) -> Result<WorkerResponse, String> {
        self.run_read_only(
            task_id,
            ReadOnlyToolRequest::GitDiff {
                git_executable: find_git_executable()?.display().to_string(),
            },
        )
    }

    pub fn available_tests(&self, task_id: &str) -> Result<Vec<DeclaredTest>, String> {
        let task = self.0.lock().expect("code task lock");
        let context = task
            .as_ref()
            .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
        if context.id != task_id || context.status != CodeTaskStatus::Active {
            return Err("代码任务不存在、已过期或已经取消。".to_string());
        }
        discover_declared_tests(&context.workspace)
    }

    pub fn prepare_test(&self, task_id: &str, test_id: &str) -> Result<TestProposalView, String> {
        let (workspace, cancel_signal) = {
            let task = self.0.lock().expect("code task lock");
            let context = task
                .as_ref()
                .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
            if context.id != task_id || context.status != CodeTaskStatus::Active {
                return Err("代码任务不存在、已过期或已经取消。".to_string());
            }
            (
                context.workspace.clone(),
                Arc::clone(&context.cancel_signal),
            )
        };
        if cancel_signal.load(Ordering::Acquire) {
            return Err("代码任务已经取消。".to_string());
        }
        let specification = discover_declared_tests(&workspace)?
            .into_iter()
            .find(|test| test.id == test_id)
            .ok_or_else(|| "该测试不在仓库声明的可执行列表中。".to_string())?;
        let approval_token = random_id("approval")?;
        let proposal = TestProposalView {
            approval_token: approval_token.clone(),
            id: specification.id.clone(),
            label: specification.label.clone(),
            timeout_seconds: TEST_TIMEOUT.as_secs(),
        };
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        if context.status != CodeTaskStatus::Active {
            return Err("代码任务已经取消。".to_string());
        }
        context.pending_test = Some(PendingTest {
            approval_token,
            specification,
            created_at_ms: unix_time_ms(),
        });
        context.audit(
            ReadOnlyTool::RunTest,
            None,
            CodeAuditOutcome::Allowed,
            "已生成仓库声明测试的受控执行计划。",
        );
        Ok(proposal)
    }

    pub fn run_declared_test_automatically(
        &self,
        task_id: &str,
        test_id: &str,
    ) -> Result<TestResultView, String> {
        let proposal = self.prepare_test(task_id, test_id)?;
        let result = self.run_test(task_id, &proposal.approval_token)?;
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        context.audit(
            ReadOnlyTool::RunTest,
            None,
            CodeAuditOutcome::Allowed,
            "已按工作区自动执行策略运行仓库声明测试。",
        );
        Ok(result)
    }

    pub fn run_test(&self, task_id: &str, approval_token: &str) -> Result<TestResultView, String> {
        let (workspace, specification, cancel_signal) = {
            let mut task = self.0.lock().expect("code task lock");
            let context = matching_task(&mut task, task_id)?;
            if context.status != CodeTaskStatus::Active {
                return Err("代码任务已经取消。".to_string());
            }
            let pending = context
                .pending_test
                .take()
                .ok_or_else(|| "没有准备好的测试。".to_string())?;
            if unix_time_ms().saturating_sub(pending.created_at_ms)
                > APPROVAL_TTL.as_millis() as u64
            {
                return Err("测试准备已过期，请重新生成执行计划。".to_string());
            }
            if pending.approval_token != approval_token {
                context.pending_test = Some(pending);
                return Err("测试审批令牌无效或已经过期。".to_string());
            }
            (
                context.workspace.clone(),
                pending.specification,
                Arc::clone(&context.cancel_signal),
            )
        };
        let response = run_worker(
            &workspace,
            &ReadOnlyToolRequest::RunTest {
                specification: specification.clone(),
            },
            Some(&cancel_signal),
        );
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        match response {
            Ok(WorkerResponse::TestCompleted {
                success,
                output,
                truncated,
            }) => {
                let result = TestResultView {
                    id: specification.id.clone(),
                    label: specification.label.clone(),
                    success,
                    output,
                    truncated,
                };
                context.audit(
                    ReadOnlyTool::RunTest,
                    None,
                    if result.success {
                        CodeAuditOutcome::Allowed
                    } else {
                        CodeAuditOutcome::Failed
                    },
                    if result.success {
                        "仓库声明测试已通过。"
                    } else {
                        "仓库声明测试未通过。"
                    },
                );
                Ok(result)
            }
            Ok(_) => Err("Tool Worker 返回了错误的测试结果。".to_string()),
            Err(error) => {
                context.audit(
                    ReadOnlyTool::RunTest,
                    None,
                    CodeAuditOutcome::Failed,
                    error.clone(),
                );
                Err(error)
            }
        }
    }

    pub fn prepare_patch(
        &self,
        task_id: &str,
        relative_path: String,
        expected_content: String,
        replacement: String,
    ) -> Result<PatchProposalView, String> {
        validate_patch_operation(&relative_path, &expected_content, &replacement)?;
        let (workspace, cancel_signal) = {
            let task = self.0.lock().expect("code task lock");
            let context = task
                .as_ref()
                .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
            if context.id != task_id || context.status != CodeTaskStatus::Active {
                return Err("代码任务不存在、已过期或已经取消。".to_string());
            }
            (
                context.workspace.clone(),
                Arc::clone(&context.cancel_signal),
            )
        };
        let current = run_worker(
            &workspace,
            &ReadOnlyToolRequest::ReadFile {
                relative_path: relative_path.clone(),
            },
            Some(&cancel_signal),
        )?;
        let WorkerResponse::File { content, .. } = current else {
            return Err("无法为补丁读取当前文件。".to_string());
        };
        if content != expected_content {
            return Err("文件已在预览期间变化；请重新读取后再生成补丁。".to_string());
        }

        let operation = PatchOperation {
            relative_path: relative_path.clone(),
            expected_content,
            replacement,
        };
        let approval_token = random_id("approval")?;
        let proposal = PatchProposalView {
            approval_token: approval_token.clone(),
            relative_path,
            expected_content: operation.expected_content.clone(),
            replacement: operation.replacement.clone(),
        };
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        if context.status != CodeTaskStatus::Active {
            return Err("代码任务已经取消。".to_string());
        }
        context.pending_patch = Some(PendingPatch {
            approval_token,
            operation,
            created_at_ms: unix_time_ms(),
        });
        context.audit(
            ReadOnlyTool::ApplyPatch,
            Some(proposal.relative_path.clone()),
            CodeAuditOutcome::Allowed,
            "已生成结构化补丁预览。",
        );
        Ok(proposal)
    }

    pub fn apply_patch_automatically(
        &self,
        task_id: &str,
        relative_path: String,
        expected_content: String,
        replacement: String,
    ) -> Result<BackupView, String> {
        let proposal = self.prepare_patch(task_id, relative_path, expected_content, replacement)?;
        let backup = self.apply_patch(task_id, &proposal.approval_token)?;
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        context.audit(
            ReadOnlyTool::ApplyPatch,
            Some(backup.relative_path.clone()),
            CodeAuditOutcome::Allowed,
            "已按工作区自动执行策略写入，并保存恢复副本。",
        );
        Ok(backup)
    }

    pub fn create_file_automatically(
        &self,
        task_id: &str,
        relative_path: String,
        content: String,
    ) -> Result<String, String> {
        if relative_path.trim().is_empty() {
            return Err("新文件必须指定工作区内的相对路径。".to_string());
        }
        if content.len() > MAX_FILE_BYTES as usize {
            return Err("新文件内容不能超过 512 KiB。".to_string());
        }
        let (workspace, cancel_signal) = {
            let task = self.0.lock().expect("code task lock");
            let context = task
                .as_ref()
                .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
            if context.id != task_id || context.status != CodeTaskStatus::Active {
                return Err("代码任务不存在、已过期或已经取消。".to_string());
            }
            (
                context.workspace.clone(),
                Arc::clone(&context.cancel_signal),
            )
        };
        let response = run_worker(
            &workspace,
            &ReadOnlyToolRequest::CreateFile {
                relative_path: relative_path.clone(),
                content,
            },
            Some(&cancel_signal),
        )?;
        let WorkerResponse::FileCreated { relative_path } = response else {
            return Err("Tool Worker 返回了错误的创建文件结果。".to_string());
        };
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        context.audit(
            ReadOnlyTool::CreateFile,
            Some(relative_path.clone()),
            CodeAuditOutcome::Allowed,
            "已按当前工作区策略创建文件。",
        );
        Ok(relative_path)
    }

    pub fn apply_patch(&self, task_id: &str, approval_token: &str) -> Result<BackupView, String> {
        let (workspace, operation, cancel_signal) = {
            let mut task = self.0.lock().expect("code task lock");
            let context = matching_task(&mut task, task_id)?;
            if context.status != CodeTaskStatus::Active {
                return Err("代码任务已经取消。".to_string());
            }
            let pending = context
                .pending_patch
                .take()
                .ok_or_else(|| "没有准备好的补丁。".to_string())?;
            if unix_time_ms().saturating_sub(pending.created_at_ms)
                > APPROVAL_TTL.as_millis() as u64
            {
                return Err("补丁准备已过期，请重新生成预览。".to_string());
            }
            if pending.approval_token != approval_token {
                context.pending_patch = Some(pending);
                return Err("补丁审批令牌无效或已经过期。".to_string());
            }
            (
                context.workspace.clone(),
                pending.operation,
                Arc::clone(&context.cancel_signal),
            )
        };
        let backup_path = crate::storage::default_data_dir()?
            .join("code-backups")
            .join(task_id)
            .join(format!("{}.bak", random_id("file")?));
        let audit_path = operation.relative_path.clone();
        let response = run_worker(
            &workspace,
            &ReadOnlyToolRequest::ApplyPatch {
                relative_path: operation.relative_path.clone(),
                expected_content: operation.expected_content.clone(),
                replacement: operation.replacement.clone(),
                backup_path: backup_path.display().to_string(),
            },
            Some(&cancel_signal),
        );
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        match response {
            Ok(WorkerResponse::PatchApplied {
                relative_path,
                backup_path,
            }) => {
                let backup = BackupView {
                    relative_path,
                    backup_path,
                };
                context.latest_backup = Some(backup.clone());
                context.audit(
                    ReadOnlyTool::ApplyPatch,
                    Some(backup.relative_path.clone()),
                    CodeAuditOutcome::Allowed,
                    "已写入；已保存短期恢复副本。",
                );
                Ok(backup)
            }
            Ok(_) => {
                context.audit(
                    ReadOnlyTool::ApplyPatch,
                    None,
                    CodeAuditOutcome::Failed,
                    "Tool Worker 返回了错误的补丁结果。",
                );
                Err("Tool Worker 返回了错误的补丁结果。".to_string())
            }
            Err(error) => {
                context.audit(
                    ReadOnlyTool::ApplyPatch,
                    Some(audit_path),
                    if error.contains("拒绝") {
                        CodeAuditOutcome::Denied
                    } else {
                        CodeAuditOutcome::Failed
                    },
                    error.clone(),
                );
                Err(error)
            }
        }
    }

    pub fn prepare_restore(&self, task_id: &str) -> Result<PatchProposalView, String> {
        let (workspace, backup, cancel_signal) = {
            let task = self.0.lock().expect("code task lock");
            let context = task
                .as_ref()
                .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
            if context.id != task_id || context.status != CodeTaskStatus::Active {
                return Err("代码任务不存在、已过期或已经取消。".to_string());
            }
            let backup = context
                .latest_backup
                .clone()
                .ok_or_else(|| "当前任务没有可恢复的补丁。".to_string())?;
            (
                context.workspace.clone(),
                backup,
                Arc::clone(&context.cancel_signal),
            )
        };
        let replacement = fs::read_to_string(&backup.backup_path)
            .map_err(|error| format!("无法读取恢复副本：{error}"))?;
        let current = run_worker(
            &workspace,
            &ReadOnlyToolRequest::ReadFile {
                relative_path: backup.relative_path.clone(),
            },
            Some(&cancel_signal),
        )?;
        let WorkerResponse::File { content, .. } = current else {
            return Err("无法读取待恢复文件。".to_string());
        };
        if content == replacement {
            return Err("文件已经与恢复副本一致，无需恢复。".to_string());
        }
        let operation = PatchOperation {
            relative_path: backup.relative_path.clone(),
            expected_content: content,
            replacement,
        };
        let approval_token = random_id("approval")?;
        let proposal = PatchProposalView {
            approval_token: approval_token.clone(),
            relative_path: operation.relative_path.clone(),
            expected_content: operation.expected_content.clone(),
            replacement: operation.replacement.clone(),
        };
        let mut task = self.0.lock().expect("code task lock");
        let context = matching_task(&mut task, task_id)?;
        if context.status != CodeTaskStatus::Active {
            return Err("代码任务已经取消。".to_string());
        }
        context.pending_patch = Some(PendingPatch {
            approval_token,
            operation,
            created_at_ms: unix_time_ms(),
        });
        context.audit(
            ReadOnlyTool::RestorePatch,
            Some(proposal.relative_path.clone()),
            CodeAuditOutcome::Allowed,
            "已生成恢复预览，等待用户一次性确认。",
        );
        Ok(proposal)
    }
}

fn matching_task<'a>(
    task: &'a mut Option<TaskContext>,
    task_id: &str,
) -> Result<&'a mut TaskContext, String> {
    let context = task
        .as_mut()
        .ok_or_else(|| "尚未创建代码任务，请先授权一个工作区。".to_string())?;
    if context.id != task_id {
        return Err("代码任务不存在或已过期。".to_string());
    }
    Ok(context)
}

fn normalize_goal(goal: &str) -> Result<String, String> {
    let normalized = goal.trim();
    if normalized.is_empty() {
        return Err("请说明这次代码任务的目标。".to_string());
    }
    if normalized.chars().count() > 500 {
        return Err("代码任务目标不能超过 500 个字符。".to_string());
    }
    Ok(normalized.to_string())
}

fn validate_patch_operation(
    relative_path: &str,
    expected_content: &str,
    replacement: &str,
) -> Result<(), String> {
    if relative_path.trim().is_empty() {
        return Err("补丁必须指定工作区内的相对文件路径。".to_string());
    }
    if expected_content.len() > MAX_FILE_BYTES as usize
        || replacement.len() > MAX_FILE_BYTES as usize
    {
        return Err("补丁内容不能超过 512 KiB。".to_string());
    }
    if expected_content == replacement {
        return Err("补丁没有实际内容变化。".to_string());
    }
    Ok(())
}

fn find_git_executable() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|entry| entry.join("git.exe")));
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(variable) {
            candidates.push(PathBuf::from(base).join("Git").join("cmd").join("git.exe"));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| "未找到 Git；只读 Git 信息不可用。".to_string())
}

fn discover_declared_tests(workspace: &Path) -> Result<Vec<DeclaredTest>, String> {
    let mut tests = Vec::new();
    if workspace.join("Cargo.toml").is_file() {
        if let Some(executable) = find_executable("cargo.exe") {
            tests.push(DeclaredTest {
                id: "cargo-test".to_string(),
                label: "cargo test --locked".to_string(),
                kind: DeclaredTestKind::CargoTest {
                    executable: executable.display().to_string(),
                },
            });
        }
    }
    let package_path = workspace.join("package.json");
    if package_path.is_file() {
        let package = fs::read_to_string(&package_path)
            .map_err(|error| format!("无法读取 package.json：{error}"))?;
        let has_test_script = serde_json::from_str::<serde_json::Value>(&package)
            .ok()
            .is_some_and(|value| {
                value
                    .get("scripts")
                    .and_then(|scripts| scripts.get("test"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|script| !script.trim().is_empty())
            });
        if has_test_script {
            if let Some(executable) = find_executable("pnpm.cmd") {
                tests.push(DeclaredTest {
                    id: "pnpm-test".to_string(),
                    label: "pnpm run test".to_string(),
                    kind: DeclaredTestKind::PnpmTest {
                        executable: executable.display().to_string(),
                    },
                });
            }
        }
    }
    Ok(tests)
}

fn find_executable(file_name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(file_name))
        .find(|path| path.is_file())
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn random_id(prefix: &str) -> Result<String, String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|error| format!("无法生成任务 ID：{error}"))?;
    Ok(format!(
        "{prefix}-{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ))
}

/// 传给 Worker 的请求。Worker 会再次验证路径，主进程和 Worker 都不接受绝对路径。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadOnlyToolRequest {
    ListFiles {
        relative_path: Option<String>,
    },
    ReadFile {
        relative_path: String,
    },
    SearchText {
        query: String,
        relative_path: Option<String>,
    },
    ApplyPatch {
        relative_path: String,
        expected_content: String,
        replacement: String,
        backup_path: String,
    },
    CreateFile {
        relative_path: String,
        content: String,
    },
    GitStatus {
        git_executable: String,
    },
    GitDiff {
        git_executable: String,
    },
    RunTest {
        specification: DeclaredTest,
    },
}

impl ReadOnlyToolRequest {
    fn tool(&self) -> ReadOnlyTool {
        match self {
            Self::ListFiles { .. } => ReadOnlyTool::ListFiles,
            Self::ReadFile { .. } => ReadOnlyTool::ReadFile,
            Self::SearchText { .. } => ReadOnlyTool::SearchText,
            Self::ApplyPatch { .. } => ReadOnlyTool::ApplyPatch,
            Self::CreateFile { .. } => ReadOnlyTool::CreateFile,
            Self::GitStatus { .. } => ReadOnlyTool::GitStatus,
            Self::GitDiff { .. } => ReadOnlyTool::GitDiff,
            Self::RunTest { .. } => ReadOnlyTool::RunTest,
        }
    }

    fn audit_path(&self) -> Option<String> {
        match self {
            Self::ListFiles { relative_path } | Self::SearchText { relative_path, .. } => {
                relative_path.clone()
            }
            Self::ReadFile { relative_path } => Some(relative_path.clone()),
            Self::ApplyPatch { relative_path, .. } | Self::CreateFile { relative_path, .. } => {
                Some(relative_path.clone())
            }
            Self::GitStatus { .. } | Self::GitDiff { .. } => None,
            Self::RunTest { .. } => None,
        }
    }

    fn timeout(&self) -> Duration {
        match self {
            Self::ListFiles { .. } | Self::SearchText { .. } => DIRECTORY_WORKER_TIMEOUT,
            Self::RunTest { .. } => TEST_TIMEOUT,
            _ => WORKER_TIMEOUT,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkerResponse {
    Files {
        entries: Vec<FileEntry>,
        truncated: bool,
    },
    File {
        relative_path: String,
        content: String,
        truncated: bool,
    },
    Matches {
        matches: Vec<TextMatch>,
        truncated: bool,
    },
    PatchApplied {
        relative_path: String,
        backup_path: String,
    },
    FileCreated {
        relative_path: String,
    },
    GitOutput {
        output: String,
        truncated: bool,
    },
    TestCompleted {
        success: bool,
        output: String,
        truncated: bool,
    },
}

impl WorkerResponse {
    fn audit_detail(&self) -> String {
        match self {
            Self::Files { entries, truncated } => format!(
                "列出了 {} 个项目{}。",
                entries.len(),
                if *truncated {
                    "（结果已截断）"
                } else {
                    ""
                }
            ),
            Self::File { relative_path, .. } => format!("读取了 {relative_path}。"),
            Self::Matches { matches, truncated } => format!(
                "找到了 {} 处匹配{}。",
                matches.len(),
                if *truncated {
                    "（结果已截断）"
                } else {
                    ""
                }
            ),
            Self::PatchApplied { relative_path, .. } => format!("已写入 {relative_path}。"),
            Self::FileCreated { relative_path } => format!("已创建 {relative_path}。"),
            Self::GitOutput { truncated, .. } => {
                if *truncated {
                    "已读取 Git 信息（输出已截断）。".to_string()
                } else {
                    "已读取 Git 信息。".to_string()
                }
            }
            Self::TestCompleted { success, .. } => {
                if *success {
                    "测试通过。".to_string()
                } else {
                    "测试未通过。".to_string()
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub relative_path: String,
    pub is_directory: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMatch {
    pub relative_path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerEnvelope {
    workspace: String,
    request: ReadOnlyToolRequest,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerOutput {
    response: Option<WorkerResponse>,
    error: Option<String>,
}

fn run_worker(
    workspace: &Path,
    request: &ReadOnlyToolRequest,
    cancel_signal: Option<&Arc<AtomicBool>>,
) -> Result<WorkerResponse, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("无法定位 Tool Worker：{error}"))?
        .with_file_name(if cfg!(windows) {
            "code-tool-worker.exe"
        } else {
            "code-tool-worker"
        });
    if !executable.is_file() {
        return Err("Tool Worker 未就绪，请重新构建应用后再试。".to_string());
    }

    let input = serde_json::to_vec(&WorkerEnvelope {
        workspace: workspace.display().to_string(),
        request: request.clone(),
    })
    .map_err(|error| format!("无法编码 Tool Worker 请求：{error}"))?;
    let mut child = Command::new(executable)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动 Tool Worker：{error}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法写入 Tool Worker。".to_string())?;
    stdin
        .write_all(&input)
        .and_then(|_| stdin.flush())
        .map_err(|error| format!("无法发送 Tool Worker 请求：{error}"))?;
    drop(stdin);

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 Tool Worker 输出。".to_string())?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法读取 Tool Worker 错误输出。".to_string())?;
    let read_stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let read_stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });

    let started = std::time::Instant::now();
    loop {
        if cancel_signal.is_some_and(|signal| signal.load(Ordering::Acquire)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = read_stdout.join();
            let _ = read_stderr.join();
            return Err("代码任务已取消，已停止 Tool Worker。".to_string());
        }
        if child
            .try_wait()
            .map_err(|error| format!("无法等待 Tool Worker：{error}"))?
            .is_some()
        {
            break;
        }
        if started.elapsed() >= request.timeout() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = read_stdout.join();
            let _ = read_stderr.join();
            return Err("Tool Worker 超时，已取消本次只读请求。".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let stdout = read_stdout
        .join()
        .map_err(|_| "Tool Worker 输出线程异常。".to_string())?;
    let stderr = read_stderr
        .join()
        .map_err(|_| "Tool Worker 错误输出线程异常。".to_string())?;
    let output: WorkerOutput = serde_json::from_slice(&stdout).map_err(|error| {
        let detail = String::from_utf8_lossy(&stderr);
        format!("Tool Worker 返回无效结果：{error}。{detail}")
    })?;
    match (output.response, output.error) {
        (Some(response), None) => Ok(response),
        (None, Some(error)) => Err(error),
        _ => Err("Tool Worker 返回了不完整结果。".to_string()),
    }
}

/// code-tool-worker 的受限入口。该 binary 不读取设置、Provider Key 或聊天/记忆数据。
pub fn worker_main() -> Result<(), String> {
    let mut input = Vec::new();
    std::io::stdin()
        .read_to_end(&mut input)
        .map_err(|error| format!("无法读取 Tool Worker 请求：{error}"))?;
    let output = match serde_json::from_slice::<WorkerEnvelope>(&input) {
        Ok(envelope) => match execute_read_only(Path::new(&envelope.workspace), envelope.request) {
            Ok(response) => WorkerOutput {
                response: Some(response),
                error: None,
            },
            Err(error) => WorkerOutput {
                response: None,
                error: Some(error),
            },
        },
        Err(error) => WorkerOutput {
            response: None,
            error: Some(format!("Tool Worker 请求格式无效：{error}")),
        },
    };
    serde_json::to_writer(std::io::stdout(), &output)
        .map_err(|error| format!("无法写出 Tool Worker 结果：{error}"))?;
    Ok(())
}

pub fn execute_read_only(
    workspace: &Path,
    request: ReadOnlyToolRequest,
) -> Result<WorkerResponse, String> {
    let workspace = authorize_workspace(workspace)?;
    match request {
        ReadOnlyToolRequest::ListFiles { relative_path } => {
            let path =
                resolve_inside_workspace(&workspace, relative_path.as_deref().unwrap_or(""), true)?;
            if !path.is_dir() {
                return Err("只能列出工作区中的目录。".to_string());
            }
            let (entries, truncated) = list_files(&workspace, &path)?;
            Ok(WorkerResponse::Files { entries, truncated })
        }
        ReadOnlyToolRequest::ReadFile { relative_path } => {
            let path = resolve_inside_workspace(&workspace, &relative_path, false)?;
            if !path.is_file() {
                return Err("只能读取工作区中的普通文件。".to_string());
            }
            reject_sensitive_path(&path)?;
            let metadata =
                fs::metadata(&path).map_err(|error| format!("无法读取文件信息：{error}"))?;
            if metadata.len() > MAX_FILE_BYTES {
                return Err(format!(
                    "文件超过 {} KiB，已拒绝读取。",
                    MAX_FILE_BYTES / 1024
                ));
            }
            let bytes = fs::read(&path).map_err(|error| format!("无法读取文件：{error}"))?;
            if bytes.contains(&0) {
                return Err("拒绝读取二进制文件。".to_string());
            }
            let content =
                String::from_utf8(bytes).map_err(|_| "拒绝读取非 UTF-8 文本。".to_string())?;
            Ok(WorkerResponse::File {
                relative_path: display_relative(&workspace, &path)?,
                content,
                truncated: false,
            })
        }
        ReadOnlyToolRequest::SearchText {
            query,
            relative_path,
        } => {
            let query = query.trim();
            if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
                return Err("搜索词不能为空且不能超过 256 个字符。".to_string());
            }
            let path =
                resolve_inside_workspace(&workspace, relative_path.as_deref().unwrap_or(""), true)?;
            if !path.is_dir() {
                return Err("只能在工作区中的目录内搜索。".to_string());
            }
            let (matches, truncated) = search_text(&workspace, &path, query)?;
            Ok(WorkerResponse::Matches { matches, truncated })
        }
        ReadOnlyToolRequest::ApplyPatch {
            relative_path,
            expected_content,
            replacement,
            backup_path,
        } => {
            let path = resolve_inside_workspace(&workspace, &relative_path, false)?;
            if !path.is_file() {
                return Err("只能修改工作区中的普通文件。".to_string());
            }
            reject_sensitive_path(&path)?;
            if expected_content.len() > MAX_FILE_BYTES as usize
                || replacement.len() > MAX_FILE_BYTES as usize
            {
                return Err("补丁内容不能超过 512 KiB。".to_string());
            }
            let current =
                fs::read_to_string(&path).map_err(|error| format!("无法读取补丁目标：{error}"))?;
            if current != expected_content {
                return Err("文件已变化，拒绝应用过期补丁。".to_string());
            }
            let backup_path = PathBuf::from(backup_path);
            if !backup_path.is_absolute() {
                return Err("拒绝无效的恢复副本路径。".to_string());
            }
            let parent = backup_path
                .parent()
                .ok_or_else(|| "拒绝无效的恢复副本路径。".to_string())?;
            fs::create_dir_all(parent).map_err(|error| format!("无法创建恢复目录：{error}"))?;
            fs::write(&backup_path, &current)
                .map_err(|error| format!("无法保存恢复副本：{error}"))?;
            fs::write(&path, replacement).map_err(|error| format!("无法应用补丁：{error}"))?;
            Ok(WorkerResponse::PatchApplied {
                relative_path: display_relative(&workspace, &path)?,
                backup_path: backup_path.display().to_string(),
            })
        }
        ReadOnlyToolRequest::CreateFile {
            relative_path,
            content,
        } => {
            if content.len() > MAX_FILE_BYTES as usize {
                return Err("新文件内容不能超过 512 KiB。".to_string());
            }
            let path = resolve_new_file_inside_workspace(&workspace, &relative_path)?;
            reject_sensitive_path(&path)?;
            fs::write(&path, content).map_err(|error| format!("无法创建文件：{error}"))?;
            Ok(WorkerResponse::FileCreated {
                relative_path: display_relative(&workspace, &path)?,
            })
        }
        ReadOnlyToolRequest::GitStatus { git_executable } => {
            let (output, truncated) = run_git_readonly(
                &workspace,
                Path::new(&git_executable),
                [
                    "--no-optional-locks",
                    "-c",
                    "core.pager=cat",
                    "status",
                    "--short",
                    "--branch",
                ],
            )?;
            Ok(WorkerResponse::GitOutput { output, truncated })
        }
        ReadOnlyToolRequest::GitDiff { git_executable } => {
            let (output, truncated) = run_git_readonly(
                &workspace,
                Path::new(&git_executable),
                [
                    "--no-optional-locks",
                    "-c",
                    "core.pager=cat",
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--stat",
                ],
            )?;
            Ok(WorkerResponse::GitOutput { output, truncated })
        }
        ReadOnlyToolRequest::RunTest { specification } => {
            let (success, output, truncated) = run_declared_test(&workspace, specification)?;
            Ok(WorkerResponse::TestCompleted {
                success,
                output,
                truncated,
            })
        }
    }
}

fn run_declared_test(
    workspace: &Path,
    specification: DeclaredTest,
) -> Result<(bool, String, bool), String> {
    let specification_id = specification.id.clone();
    let (executable, arguments) = match specification.kind {
        DeclaredTestKind::CargoTest { executable } => {
            if !workspace.join("Cargo.toml").is_file() {
                return Err("Cargo.toml 不存在，拒绝执行测试。".to_string());
            }
            (PathBuf::from(executable), vec!["test", "--locked"])
        }
        DeclaredTestKind::PnpmTest { executable } => {
            let package = fs::read_to_string(workspace.join("package.json"))
                .map_err(|error| format!("无法读取 package.json：{error}"))?;
            let has_test_script = serde_json::from_str::<serde_json::Value>(&package)
                .ok()
                .is_some_and(|value| {
                    value
                        .get("scripts")
                        .and_then(|scripts| scripts.get("test"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|script| !script.trim().is_empty())
                });
            if !has_test_script {
                return Err("package.json 未声明 test 脚本，拒绝执行。".to_string());
            }
            (PathBuf::from(executable), vec!["run", "test"])
        }
    };
    let expected_name = match specification_id.as_str() {
        "cargo-test" => "cargo.exe",
        "pnpm-test" => "pnpm.cmd",
        _ => return Err("拒绝未知测试标识。".to_string()),
    };
    if !executable.is_file()
        || !executable
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(expected_name))
    {
        return Err("拒绝未验证的测试可执行文件。".to_string());
    }
    run_process_with_limits(
        workspace,
        &executable,
        &arguments,
        TEST_TIMEOUT,
        MAX_TEST_OUTPUT_BYTES,
    )
}

fn run_process_with_limits(
    workspace: &Path,
    executable: &Path,
    arguments: &[&str],
    timeout: Duration,
    output_limit: usize,
) -> Result<(bool, String, bool), String> {
    let mut command = Command::new(executable);
    command
        .env_clear()
        .current_dir(workspace)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_minimal_tool_environment(&mut command, executable);
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动已批准的测试：{error}"))?;
    let _job = assign_kill_on_close_job(&child)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取测试输出。".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法读取测试错误输出。".to_string())?;
    let read_stdout = std::thread::spawn(move || read_limited(stdout, output_limit));
    let read_stderr = std::thread::spawn(move || read_limited(stderr, output_limit));
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("无法等待测试：{error}"))?
        {
            break status;
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = read_stdout.join();
            let _ = read_stderr.join();
            return Err("已批准的测试超时，已取消。".to_string());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let (stdout, stdout_truncated) = read_stdout
        .join()
        .map_err(|_| "测试输出线程异常。".to_string())?;
    let (stderr, stderr_truncated) = read_stderr
        .join()
        .map_err(|_| "测试错误输出线程异常。".to_string())?;
    let mut output = String::from_utf8_lossy(&stdout).to_string();
    if !stderr.is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(&String::from_utf8_lossy(&stderr));
    }
    Ok((
        status.success(),
        output,
        stdout_truncated || stderr_truncated,
    ))
}

fn apply_minimal_tool_environment(command: &mut Command, executable: &Path) {
    let mut path_entries = executable
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .collect::<Vec<_>>();
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        let system_root = PathBuf::from(system_root);
        path_entries.push(system_root.join("System32"));
        command.env("SystemRoot", system_root);
    }
    command.env(
        "PATH",
        std::env::join_paths(path_entries).unwrap_or_default(),
    );
    for key in [
        "ComSpec",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "PNPM_HOME",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
}

#[cfg(windows)]
struct KillOnCloseJob(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn assign_kill_on_close_job(child: &std::process::Child) -> Result<KillOnCloseJob, String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
    };

    let job = unsafe { CreateJobObjectW(None, windows::core::w!("YouAiCodeTest")) }
        .map_err(|error| format!("无法创建测试 Job Object：{error}"))?;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let configured = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if let Err(error) = configured {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(job);
        }
        return Err(format!("无法配置测试 Job Object：{error}"));
    }
    let process = HANDLE(child.as_raw_handle() as *mut _);
    if let Err(error) = unsafe { AssignProcessToJobObject(job, process) } {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(job);
        }
        return Err(format!("无法将测试放入受限 Job Object：{error}"));
    }
    Ok(KillOnCloseJob(job))
}

#[cfg(not(windows))]
fn assign_kill_on_close_job(_child: &std::process::Child) -> Result<(), String> {
    Ok(())
}

fn run_git_readonly(
    workspace: &Path,
    executable: &Path,
    arguments: impl IntoIterator<Item = &'static str>,
) -> Result<(String, bool), String> {
    if !executable.is_file()
        || !executable
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("git.exe"))
    {
        return Err("拒绝未验证的 Git 可执行文件。".to_string());
    }
    let mut child = Command::new(executable)
        .env_clear()
        .current_dir(workspace)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动 Git 只读命令：{error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 Git 输出。".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法读取 Git 错误输出。".to_string())?;
    let read_stdout = std::thread::spawn(move || read_limited(stdout, MAX_GIT_OUTPUT_BYTES));
    let read_stderr = std::thread::spawn(move || read_limited(stderr, 8 * 1024));
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("无法等待 Git：{error}"))?
        {
            break status;
        }
        if started.elapsed() >= WORKER_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = read_stdout.join();
            let _ = read_stderr.join();
            return Err("Git 只读请求超时，已取消。".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let (stdout, truncated) = read_stdout
        .join()
        .map_err(|_| "Git 输出线程异常。".to_string())?;
    let (stderr, _) = read_stderr
        .join()
        .map_err(|_| "Git 错误输出线程异常。".to_string())?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr).trim().to_string();
        return Err(if detail.is_empty() {
            "Git 只读命令执行失败。".to_string()
        } else {
            format!("Git 只读命令执行失败：{detail}")
        });
    }
    Ok((String::from_utf8_lossy(&stdout).to_string(), truncated))
}

fn read_limited(mut reader: impl Read, limit: usize) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8 * 1024];
    let mut truncated = false;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        let remaining = limit.saturating_sub(bytes.len());
        let kept = remaining.min(read);
        bytes.extend_from_slice(&buffer[..kept]);
        if kept < read {
            truncated = true;
        }
    }
    (bytes, truncated)
}

fn authorize_workspace(raw: &Path) -> Result<PathBuf, String> {
    if !raw.is_absolute() {
        return Err("工作区必须是绝对路径。".to_string());
    }
    reject_reparse_components(raw)?;
    let workspace = raw
        .canonicalize()
        .map_err(|error| format!("无法访问工作区：{error}"))?;
    let metadata = fs::metadata(&workspace).map_err(|error| format!("无法读取工作区：{error}"))?;
    if !metadata.is_dir() {
        return Err("授权路径必须是一个文件夹。".to_string());
    }
    reject_reparse_point(&workspace)?;
    Ok(workspace)
}

fn resolve_inside_workspace(
    workspace: &Path,
    relative: &str,
    allow_root: bool,
) -> Result<PathBuf, String> {
    let relative_path = Path::new(relative);
    if relative_path.is_absolute() {
        return Err("拒绝绝对路径访问。".to_string());
    }
    let mut candidate = workspace.to_path_buf();
    let mut has_component = false;
    for component in relative_path.components() {
        match component {
            Component::Normal(component) => {
                has_component = true;
                candidate.push(component);
                reject_reparse_point(&candidate)?;
            }
            Component::CurDir if allow_root => {}
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err("拒绝包含 .、.. 或根目录前缀的路径。".to_string());
            }
        }
    }
    if !has_component && !allow_root {
        return Err("需要提供工作区内的相对文件路径。".to_string());
    }
    if !candidate.exists() {
        return Err("工作区内不存在该路径。".to_string());
    }
    let canonical = candidate
        .canonicalize()
        .map_err(|error| format!("无法解析路径：{error}"))?;
    if !canonical.starts_with(workspace) {
        return Err("拒绝工作区外访问。".to_string());
    }
    Ok(canonical)
}

fn resolve_new_file_inside_workspace(workspace: &Path, relative: &str) -> Result<PathBuf, String> {
    let relative_path = Path::new(relative);
    if relative_path.is_absolute() {
        return Err("拒绝绝对路径访问。".to_string());
    }
    let mut candidate = workspace.to_path_buf();
    let mut has_component = false;
    for component in relative_path.components() {
        match component {
            Component::Normal(component) => {
                has_component = true;
                candidate.push(component);
                reject_reparse_point(&candidate)?;
            }
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err("拒绝包含 .、.. 或根目录前缀的路径。".to_string());
            }
        }
    }
    if !has_component {
        return Err("需要提供工作区内的相对文件路径。".to_string());
    }
    if candidate.exists() {
        return Err("目标文件已存在，不能覆盖创建。".to_string());
    }
    let parent = candidate
        .parent()
        .ok_or_else(|| "无法确定新文件的父目录。".to_string())?
        .canonicalize()
        .map_err(|error| format!("无法访问新文件所在目录：{error}"))?;
    if !parent.starts_with(workspace) || !parent.is_dir() {
        return Err("拒绝工作区外访问。".to_string());
    }
    Ok(candidate)
}

fn reject_reparse_components(path: &Path) -> Result<(), String> {
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::RootDir => current.push(Path::new("\\")),
            Component::CurDir => {}
            Component::ParentDir => return Err("工作区路径不能包含 ..。".to_string()),
            Component::Normal(part) => {
                current.push(part);
                reject_reparse_point(&current)?;
            }
        }
    }
    Ok(())
}

fn reject_reparse_point(path: &Path) -> Result<(), String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("无法检查路径安全性：{error}")),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("拒绝符号链接或 Junction 路径。".to_string());
        }
    }
    #[cfg(not(windows))]
    if metadata.file_type().is_symlink() {
        return Err("拒绝符号链接路径。".to_string());
    }
    Ok(())
}

fn list_files(workspace: &Path, root: &Path) -> Result<(Vec<FileEntry>, bool), String> {
    let mut entries = Vec::new();
    let mut queue = VecDeque::from([root.to_path_buf()]);
    let mut truncated = false;
    while let Some(directory) = queue.pop_front() {
        let directory_entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error)
                if directory != root && error.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                continue;
            }
            Err(error) => return Err(format!("无法列出目录：{error}")),
        };
        for entry in directory_entries {
            let entry = entry.map_err(|error| format!("无法读取目录项：{error}"))?;
            let path = entry.path();
            reject_reparse_point(&path)?;
            if is_excluded_path(&path) {
                continue;
            }
            let metadata = entry
                .metadata()
                .map_err(|error| format!("无法读取目录项信息：{error}"))?;
            let is_directory = metadata.is_dir();
            entries.push(FileEntry {
                relative_path: display_relative(workspace, &path)?,
                is_directory,
            });
            if entries.len() == MAX_LIST_ENTRIES {
                truncated = true;
                return Ok((entries, truncated));
            }
            if is_directory {
                queue.push_back(path);
            }
        }
    }
    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok((entries, truncated))
}

fn search_text(
    workspace: &Path,
    root: &Path,
    query: &str,
) -> Result<(Vec<TextMatch>, bool), String> {
    let mut matches = Vec::new();
    let mut queue = VecDeque::from([root.to_path_buf()]);
    while let Some(directory) = queue.pop_front() {
        let directory_entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error)
                if directory != root && error.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                continue;
            }
            Err(error) => return Err(format!("无法列出目录：{error}")),
        };
        for entry in directory_entries {
            let entry = entry.map_err(|error| format!("无法读取目录项：{error}"))?;
            let path = entry.path();
            reject_reparse_point(&path)?;
            if is_excluded_path(&path) {
                continue;
            }
            let metadata = entry
                .metadata()
                .map_err(|error| format!("无法读取目录项信息：{error}"))?;
            if metadata.is_dir() {
                queue.push_back(path);
                continue;
            }
            if !metadata.is_file() || metadata.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            for (index, line) in content.lines().enumerate() {
                if line.contains(query) {
                    matches.push(TextMatch {
                        relative_path: display_relative(workspace, &path)?,
                        line: index + 1,
                        text: line.chars().take(400).collect(),
                    });
                    if matches.len() == MAX_SEARCH_RESULTS {
                        return Ok((matches, true));
                    }
                }
            }
        }
    }
    Ok((matches, false))
}

fn is_excluded_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    matches!(
        name,
        ".git" | "node_modules" | "target" | ".env" | ".env.local" | ".env.production"
    ) || name.ends_with(".pem")
        || name.ends_with(".key")
}

fn reject_sensitive_path(path: &Path) -> Result<(), String> {
    if is_excluded_path(path) {
        Err("拒绝读取可能包含凭据或派生依赖的文件。".to_string())
    } else {
        Ok(())
    }
}

fn display_relative(workspace: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(workspace)
        .map_err(|_| "拒绝工作区外访问。".to_string())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
}

fn display_path_for_user(path: &Path) -> String {
    let displayed = path.display().to_string();
    #[cfg(windows)]
    {
        if let Some(unc) = displayed.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(normalized) = displayed.strip_prefix(r"\\?\") {
            return normalized.to_string();
        }
    }
    displayed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(label: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("you-ai-code-agent-{label}-{}", unix_time_ms()));
        fs::create_dir_all(&root).expect("create workspace");
        root
    }

    #[test]
    fn readonly_tools_stay_inside_authorized_workspace() {
        let root = temp_workspace("inside");
        fs::write(root.join("main.rs"), "fn main() { println!(\"hello\"); }")
            .expect("write source");
        let result = execute_read_only(
            &root,
            ReadOnlyToolRequest::ReadFile {
                relative_path: "main.rs".to_string(),
            },
        )
        .expect("read source");
        assert!(
            matches!(result, WorkerResponse::File { content, .. } if content.contains("hello"))
        );
        let escaped = execute_read_only(
            &root,
            ReadOnlyToolRequest::ReadFile {
                relative_path: "../outside.txt".to_string(),
            },
        );
        assert!(escaped.unwrap_err().contains("拒绝"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn create_file_stays_inside_workspace_and_never_overwrites() {
        let root = temp_workspace("create-file");
        let created = execute_read_only(
            &root,
            ReadOnlyToolRequest::CreateFile {
                relative_path: "notes.txt".to_string(),
                content: "hello".to_string(),
            },
        )
        .expect("create file");
        assert!(
            matches!(created, WorkerResponse::FileCreated { relative_path } if relative_path == "notes.txt")
        );
        assert_eq!(
            fs::read_to_string(root.join("notes.txt")).expect("read file"),
            "hello"
        );
        assert!(execute_read_only(
            &root,
            ReadOnlyToolRequest::CreateFile {
                relative_path: "notes.txt".to_string(),
                content: "replace".to_string(),
            },
        )
        .unwrap_err()
        .contains("已存在"));
        assert!(execute_read_only(
            &root,
            ReadOnlyToolRequest::CreateFile {
                relative_path: "../outside.txt".to_string(),
                content: "no".to_string(),
            },
        )
        .unwrap_err()
        .contains("拒绝"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn workspace_display_hides_windows_verbatim_prefix() {
        assert_eq!(
            display_path_for_user(Path::new(r"\\?\F:\C++学习")),
            r"F:\C++学习"
        );
        assert_eq!(
            display_path_for_user(Path::new(r"\\?\UNC\server\share\project")),
            r"\\server\share\project"
        );
    }

    #[cfg(windows)]
    #[test]
    fn readonly_tools_reject_junctions_inside_the_workspace() {
        let root = temp_workspace("junction-root");
        let outside = temp_workspace("junction-outside");
        fs::write(outside.join("outside.txt"), "outside").expect("write outside source");
        let junction = root.join("linked-outside");
        let output = Command::new("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .output()
            .expect("create junction");
        assert!(
            output.status.success(),
            "mklink failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let rejected = execute_read_only(
            &root,
            ReadOnlyToolRequest::ListFiles {
                relative_path: Some("linked-outside".to_string()),
            },
        );
        assert!(rejected.unwrap_err().contains("拒绝"));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn readonly_tools_reject_sensitive_files_and_limit_results() {
        let root = temp_workspace("sensitive");
        fs::write(root.join(".env"), "API_KEY=nope").expect("write env");
        fs::write(root.join("visible.txt"), "needle\nother").expect("write source");
        let listing = execute_read_only(
            &root,
            ReadOnlyToolRequest::ListFiles {
                relative_path: None,
            },
        )
        .expect("list files");
        assert!(
            matches!(listing, WorkerResponse::Files { entries, .. } if entries.iter().all(|entry| entry.relative_path != ".env"))
        );
        assert!(execute_read_only(
            &root,
            ReadOnlyToolRequest::ReadFile {
                relative_path: ".env".to_string()
            }
        )
        .is_err());
        let matches = execute_read_only(
            &root,
            ReadOnlyToolRequest::SearchText {
                query: "needle".to_string(),
                relative_path: None,
            },
        )
        .expect("search");
        assert!(matches!(matches, WorkerResponse::Matches { matches, .. } if matches.len() == 1));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn task_context_requires_explicit_workspace_and_cancellation_stops_tools() {
        let root = temp_workspace("task");
        fs::write(root.join("visible.txt"), "content").expect("write source");
        let runtime = CodeAgentRuntime::default();
        assert!(runtime
            .start_task(" ".to_string(), root.display().to_string())
            .is_err());
        let task = runtime
            .start_task("检查代码".to_string(), root.display().to_string())
            .expect("start task");
        let cancelled = runtime.cancel_task(&task.id).expect("cancel task");
        assert_eq!(cancelled.status, CodeTaskStatus::Cancelled);
        assert!(runtime
            .run_read_only(
                &task.id,
                ReadOnlyToolRequest::ListFiles {
                    relative_path: None
                }
            )
            .is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn structured_patch_requires_current_content_and_keeps_a_recovery_copy() {
        let root = temp_workspace("patch");
        let source = root.join("main.txt");
        let backup = root.join("recovery").join("main.txt.bak");
        fs::write(&source, "before").expect("write source");

        let applied = execute_read_only(
            &root,
            ReadOnlyToolRequest::ApplyPatch {
                relative_path: "main.txt".to_string(),
                expected_content: "before".to_string(),
                replacement: "after".to_string(),
                backup_path: backup.display().to_string(),
            },
        )
        .expect("apply patch");
        assert!(matches!(applied, WorkerResponse::PatchApplied { .. }));
        assert_eq!(fs::read_to_string(&source).expect("read source"), "after");
        assert_eq!(fs::read_to_string(&backup).expect("read backup"), "before");

        let stale = execute_read_only(
            &root,
            ReadOnlyToolRequest::ApplyPatch {
                relative_path: "main.txt".to_string(),
                expected_content: "before".to_string(),
                replacement: "another".to_string(),
                backup_path: root.join("other.bak").display().to_string(),
            },
        );
        assert!(stale.unwrap_err().contains("变化"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn declared_test_discovery_never_turns_package_scripts_into_arbitrary_commands() {
        let root = temp_workspace("declared-tests");
        fs::write(
            root.join("package.json"),
            r#"{"scripts":{"test":"node test.js","posttest":"curl example.invalid"}}"#,
        )
        .expect("write package");
        let tests = discover_declared_tests(&root).expect("discover tests");
        assert!(tests.iter().all(|test| test.id == "pnpm-test"));
        assert!(tests.iter().all(|test| test.label == "pnpm run test"));

        let rejected = run_declared_test(
            &root,
            DeclaredTest {
                id: "not-allowed".to_string(),
                label: "not-allowed".to_string(),
                kind: DeclaredTestKind::PnpmTest {
                    executable: "C:\\not-allowed.exe".to_string(),
                },
            },
        );
        assert!(rejected.unwrap_err().contains("未知测试标识"));
        let _ = fs::remove_dir_all(root);
    }
}
