use super::json::escape_json;
use apica_common::utils::InternalError;
use std::io::{BufRead, Write};

/// Reads a single JSON-RPC 2.0 message framed with HTTP-style `Content-Length` headers.
pub fn read_rpc_message(reader: &mut dyn BufRead) -> Result<Option<String>, InternalError> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();

    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|_| InternalError::WriteFailed)?;
        if n == 0 {
            return Ok(None); // EOF reached
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse::<usize>().ok();
        } else if let Some(rest) = trimmed.strip_prefix("content-length:") {
            content_length = rest.trim().parse::<usize>().ok();
        }
    }

    let Some(len) = content_length else {
        return Ok(None);
    };
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|_| InternalError::WriteFailed)?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| InternalError::WriteFailed)
}

/// Sends a raw JSON-RPC payload with its `Content-Length` header.
pub fn send_rpc_raw(writer: &mut dyn Write, body: &str) -> Result<(), InternalError> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)
        .map_err(|_| InternalError::WriteFailed)?;
    writer.flush().map_err(|_| InternalError::WriteFailed)
}

/// Sends a successful JSON-RPC 2.0 response matching the given request `id_raw`.
pub fn send_rpc_response(
    writer: &mut dyn Write,
    id_raw: &str,
    result_json: &str,
) -> Result<(), InternalError> {
    let body = format!(r#"{{"jsonrpc":"2.0","id":{id_raw},"result":{result_json}}}"#);
    send_rpc_raw(writer, &body)
}

/// Sends a JSON-RPC 2.0 error response matching the given request `id_raw`.
pub fn send_rpc_error(
    writer: &mut dyn Write,
    id_raw: &str,
    code: i32,
    message: &str,
) -> Result<(), InternalError> {
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":{id_raw},"error":{{"code":{code},"message":"{}"}}}}"#,
        escape_json(message)
    );
    send_rpc_raw(writer, &body)
}