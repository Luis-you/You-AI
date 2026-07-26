const MAX_PENDING_BYTES: usize = 1024 * 1024;

pub(super) struct SseDecoder {
    pending: Vec<u8>,
    data_lines: Vec<String>,
}

impl SseDecoder {
    pub(super) fn new() -> Self {
        Self {
            pending: Vec::new(),
            data_lines: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, String> {
        self.pending.extend_from_slice(chunk);
        if self.pending.len() > MAX_PENDING_BYTES {
            return Err("SSE 单行超过 1 MiB 限制。".to_string());
        }

        let mut events = Vec::new();
        while let Some(newline) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line = self.pending.drain(..=newline).collect::<Vec<_>>();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.process_line(&line, &mut events)?;
        }
        Ok(events)
    }

    pub(super) fn finish(&mut self) -> Result<Vec<String>, String> {
        let mut events = Vec::new();
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            self.process_line(&line, &mut events)?;
        }
        self.dispatch(&mut events);
        Ok(events)
    }

    fn process_line(&mut self, line: &[u8], events: &mut Vec<String>) -> Result<(), String> {
        let line = std::str::from_utf8(line).map_err(|_| "SSE 包含无效 UTF-8。".to_string())?;
        if line.is_empty() {
            self.dispatch(events);
            return Ok(());
        }
        if line.starts_with(':') {
            return Ok(());
        }

        let Some(value) = line.strip_prefix("data:") else {
            return Ok(());
        };
        self.data_lines
            .push(value.strip_prefix(' ').unwrap_or(value).to_string());
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<String>) {
        if !self.data_lines.is_empty() {
            events.push(self.data_lines.join("\n"));
            self.data_lines.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_chunk_boundaries_and_multiple_events() {
        let mut decoder = SseDecoder::new();

        assert!(decoder
            .push(b"data: {\"choices\":[{\"delta\":{")
            .expect("first chunk")
            .is_empty());
        let events = decoder
            .push(b"\"content\":\"hello\"}}]}\n\ndata: [DONE]\n\n")
            .expect("second chunk");

        assert_eq!(
            events,
            vec![
                r#"{"choices":[{"delta":{"content":"hello"}}]}"#.to_string(),
                "[DONE]".to_string(),
            ]
        );
    }

    #[test]
    fn joins_multiline_data_and_ignores_comments() {
        let mut decoder = SseDecoder::new();

        let events = decoder
            .push(b": heartbeat\r\ndata: first\r\ndata: second\r\n\r\n")
            .expect("decode event");

        assert_eq!(events, vec!["first\nsecond"]);
    }

    #[test]
    fn flushes_final_event_without_blank_line() {
        let mut decoder = SseDecoder::new();
        assert!(decoder.push(b"data: [DONE]").expect("push").is_empty());

        assert_eq!(decoder.finish().expect("finish"), vec!["[DONE]"]);
    }
}
