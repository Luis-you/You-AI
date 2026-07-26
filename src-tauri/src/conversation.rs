use crate::{
    provider::chat::{ChatMessage, ChatRole},
    storage::MessageRecord,
};

pub(crate) const CONTEXT_TOKEN_BUDGET: usize = 3_072;

pub(crate) fn build_context(
    history: &[MessageRecord],
    user_message: &str,
) -> Result<Vec<ChatMessage>, String> {
    let user_message = user_message.trim();
    let user_tokens = estimate_tokens(user_message);
    if user_tokens > CONTEXT_TOKEN_BUDGET {
        return Err(format!(
            "单条消息超过本轮上下文预算（约 {CONTEXT_TOKEN_BUDGET} tokens），请拆分后再发送。"
        ));
    }

    let mut remaining = CONTEXT_TOKEN_BUDGET - user_tokens;
    let mut selected = Vec::new();

    for message in history.iter().rev() {
        let Some(role) = stored_role(&message.role) else {
            continue;
        };
        if message.status != "completed" {
            continue;
        }

        let tokens = estimate_tokens(&message.content);
        if tokens > remaining {
            break;
        }

        remaining -= tokens;
        selected.push(ChatMessage::new(role, message.content.clone()));
    }

    selected.reverse();
    while selected
        .first()
        .is_some_and(|message| matches!(message.role, ChatRole::Assistant))
    {
        selected.remove(0);
    }
    selected.push(ChatMessage::new(ChatRole::User, user_message));

    Ok(selected)
}

pub(crate) fn conversation_title(user_message: &str) -> String {
    const TITLE_LIMIT: usize = 32;

    let trimmed = user_message.trim();
    let mut title = trimmed.chars().take(TITLE_LIMIT).collect::<String>();
    if trimmed.chars().nth(TITLE_LIMIT).is_some() {
        title.push('…');
    }
    title
}

fn stored_role(role: &str) -> Option<ChatRole> {
    match role {
        "user" => Some(ChatRole::User),
        "assistant" => Some(ChatRole::Assistant),
        _ => None,
    }
}

fn estimate_tokens(content: &str) -> usize {
    let mut non_ascii: usize = 0;
    let mut ascii: usize = 0;

    for character in content.chars() {
        if character.is_ascii() {
            ascii += 1;
        } else {
            non_ascii += 1;
        }
    }

    non_ascii + ascii.div_ceil(4) + 4
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: &str) -> MessageRecord {
        MessageRecord {
            id: format!("{role}-{content}"),
            conversation_id: "conversation".to_string(),
            role: role.to_string(),
            content: content.to_string(),
            status: "completed".to_string(),
            created_at: "2026-07-26T00:00:00.000Z".to_string(),
            model: None,
        }
    }

    #[test]
    fn context_keeps_recent_complete_messages_in_order() {
        let history = vec![
            message("user", "old question"),
            message("assistant", "old answer"),
            message("user", "recent question"),
            message("assistant", "recent answer"),
        ];

        let context = build_context(&history, "new question").expect("build context");

        assert_eq!(context.len(), 5);
        assert!(matches!(context[0].role, ChatRole::User));
        assert_eq!(context[3].content, "recent answer");
        assert_eq!(context[4].content, "new question");
    }

    #[test]
    fn context_drops_old_messages_and_never_starts_with_assistant() {
        let oversized = "你".repeat(CONTEXT_TOKEN_BUDGET);
        let history = vec![
            message("user", "old question"),
            message("assistant", &oversized),
            message("user", "recent question"),
            message("assistant", "recent answer"),
        ];

        let context = build_context(&history, "new question").expect("build context");

        assert_eq!(context.len(), 3);
        assert_eq!(context[0].content, "recent question");
        assert_eq!(context[2].content, "new question");
    }

    #[test]
    fn context_rejects_an_input_that_exceeds_the_budget() {
        let input = "你".repeat(CONTEXT_TOKEN_BUDGET);

        assert!(build_context(&[], &input).is_err());
    }

    #[test]
    fn title_is_trimmed_to_a_readable_length() {
        assert_eq!(conversation_title("  你好  "), "你好");
        assert_eq!(
            conversation_title(&"你".repeat(33)),
            format!("{}…", "你".repeat(32))
        );
    }
}
