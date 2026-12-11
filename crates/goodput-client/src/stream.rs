//! Server-sent events for streamed chat completions.

use crate::error::ApiError;
use crate::types::{ChatChunk, ReceiptHeaders};
use crate::{Error, Result};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use std::collections::VecDeque;
use std::pin::Pin;

/// An incremental SSE parser: feed bytes, get the `data:` payload of each
/// complete event. Comments and other fields are ignored.
#[derive(Debug, Default)]
pub struct SseParser {
    buf: String,
    data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes; returns the data of every event completed by them.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.push_str(&String::from_utf8_lossy(bytes));
        let mut out = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=pos).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push(self.data.join("\n"));
                    self.data.clear();
                }
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.data
                    .push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
            }
        }
        out
    }

    /// Flush an event left without its trailing blank line.
    pub fn finish(&mut self) -> Option<String> {
        if !self.buf.is_empty() {
            let mut rest = std::mem::take(&mut self.buf);
            rest.push('\n');
            // A final line completes but doesn't end the event; that's below.
            let out = self.push(rest.as_bytes());
            debug_assert!(out.is_empty());
        }
        (!self.data.is_empty()).then(|| {
            let d = self.data.join("\n");
            self.data.clear();
            d
        })
    }
}

type ByteStream = Pin<Box<dyn Stream<Item = reqwest::Result<Bytes>> + Send>>;

/// A streamed chat completion. Read chunks with [`ChatStream::next_chunk`].
pub struct ChatStream {
    /// The `x-goodput-*` headers, sent before the first chunk.
    pub headers: ReceiptHeaders,
    inner: ByteStream,
    parser: SseParser,
    pending: VecDeque<String>,
    done: bool,
    url: String,
}

impl ChatStream {
    pub(crate) fn new(headers: ReceiptHeaders, resp: reqwest::Response) -> Self {
        let url = resp.url().to_string();
        Self {
            headers,
            inner: Box::pin(resp.bytes_stream()),
            parser: SseParser::new(),
            pending: VecDeque::new(),
            done: false,
            url,
        }
    }

    /// The next chunk, or `None` after `[DONE]` or the end of the stream.
    /// An `{"error": …}` event becomes [`Error::Api`].
    pub async fn next_chunk(&mut self) -> Option<Result<ChatChunk>> {
        loop {
            if let Some(data) = self.pending.pop_front() {
                if data.trim() == "[DONE]" {
                    self.done = true;
                    self.pending.clear();
                    return None;
                }
                return Some(parse_event(&data));
            }
            if self.done {
                return None;
            }
            match self.inner.next().await {
                Some(Ok(bytes)) => self.pending.extend(self.parser.push(&bytes)),
                Some(Err(e)) => {
                    self.done = true;
                    return Some(Err(Error::Transport {
                        url: self.url.clone(),
                        reason: e.to_string(),
                    }));
                }
                None => {
                    self.done = true;
                    self.pending.extend(self.parser.finish());
                }
            }
        }
    }
}

fn parse_event(data: &str) -> Result<ChatChunk> {
    let v: serde_json::Value =
        serde_json::from_str(data).map_err(|e| Error::Decode(format!("stream event: {e}")))?;
    if v.get("error").is_some() {
        let status = v
            .pointer("/error/status")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(502) as u16;
        return Err(Error::Api(Box::new(ApiError::from_parts(
            status,
            None,
            data.as_bytes(),
        ))));
    }
    serde_json::from_value(v).map_err(|e| Error::Decode(format!("stream chunk: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_pushes() {
        let mut p = SseParser::new();
        assert!(p.push(b"data: {\"a\":").is_empty());
        let ev = p.push(b"1}\n\n: comment\n\ndata: [DONE]\r\n\r\n");
        assert_eq!(ev, vec!["{\"a\":1}".to_string(), "[DONE]".to_string()]);
    }

    #[test]
    fn multi_line_data_and_finish() {
        let mut p = SseParser::new();
        assert!(p.push(b"event: x\ndata: a\ndata: b\n").is_empty());
        assert_eq!(p.finish().as_deref(), Some("a\nb"));
        assert_eq!(p.finish(), None);
        let mut p = SseParser::new();
        p.push(b"data: tail-without-newline");
        assert_eq!(p.finish().as_deref(), Some("tail-without-newline"));
    }

    #[test]
    fn error_event_is_api_error() {
        let e = parse_event(r#"{"error":{"message":"budget hit","code":"budget_exceeded"}}"#)
            .unwrap_err();
        assert!(matches!(e, Error::Api(ref a) if a.code.as_deref() == Some("budget_exceeded")));
    }
}
