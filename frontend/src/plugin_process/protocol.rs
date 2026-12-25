//! YUI とプラグインの間のメッセージ（architecture.md §6.4）。
//!
//! 各メッセージは JSON-RPC 2.0 の 1 つのオブジェクトで、UTF-8 の JSON を 1 行に書き、改行で終える
//! （MCP の標準入出力の方式）。要求（`id` と `method`）、応答（同じ `id` と `result` か `error`）、
//! 通知（`id` なし）を、双方が送る。
//!
//! このファイルは標準ライブラリと `serde` / `serde_json` だけを使う（テスト用のプラグイン
//! `examples/yui_test_plugin.rs` も、このファイルをそのまま取り込む）。

use std::fmt;
use std::io::{self, BufRead, Read, Write};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

/// メッセージの規則の版。`initialize` の `protocolVersion`。`api` の版（`ApiVersion`）とは別。
pub const PROTOCOL_VERSION: u64 = 1;
/// 1 つのメッセージ（1 行）の大きさの上限（壊れた入力で、メモリを使い切らないため）
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// JSON-RPC のエラーコード（YUI 独自のコードは `-32000` から `-32099`）
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
}

/// 応答の `error`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn method_not_found(method: &str) -> Self {
        Self::new(
            code::METHOD_NOT_FOUND,
            format!("method not found: '{method}'"),
        )
    }

    pub fn invalid_params(reason: impl fmt::Display) -> Self {
        Self::new(code::INVALID_PARAMS, format!("invalid params: {reason}"))
    }

    pub fn internal(reason: impl fmt::Display) -> Self {
        Self::new(code::INTERNAL_ERROR, reason.to_string())
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (code {})", self.message, self.code)
    }
}

/// プラグインと YUI の間を流れるメッセージ
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// 要求。`id` は送り手が決める（数か文字列。応答にそのまま返す）
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// 通知（`id` がなく、応答を返さない）
    Notification { method: String, params: Value },
    /// 応答
    Response {
        id: Value,
        outcome: Result<Value, RpcError>,
    },
}

impl Message {
    pub fn request(id: u64, method: &str, params: Value) -> Self {
        Message::Request {
            id: json!(id),
            method: method.to_string(),
            params,
        }
    }

    pub fn notification(method: &str, params: Value) -> Self {
        Message::Notification {
            method: method.to_string(),
            params,
        }
    }

    /// テスト用のプラグイン（`examples/yui_test_plugin.rs`）と、このファイルのテストが使う
    #[allow(dead_code)]
    pub fn success(id: Value, result: Value) -> Self {
        Message::Response {
            id,
            outcome: Ok(result),
        }
    }

    pub fn failure(id: Value, error: RpcError) -> Self {
        Message::Response {
            id,
            outcome: Err(error),
        }
    }

    /// 1 行の JSON（改行は含まない）にする
    pub fn to_line(&self) -> String {
        let mut object = Map::new();
        object.insert("jsonrpc".into(), json!("2.0"));
        match self {
            Message::Request { id, method, params } => {
                object.insert("id".into(), id.clone());
                object.insert("method".into(), json!(method));
                if !params.is_null() {
                    object.insert("params".into(), params.clone());
                }
            }
            Message::Notification { method, params } => {
                object.insert("method".into(), json!(method));
                if !params.is_null() {
                    object.insert("params".into(), params.clone());
                }
            }
            Message::Response { id, outcome } => {
                object.insert("id".into(), id.clone());
                match outcome {
                    Ok(result) => object.insert("result".into(), result.clone()),
                    Err(error) => object.insert(
                        "error".into(),
                        serde_json::to_value(error).unwrap_or(Value::Null),
                    ),
                };
            }
        }
        // `Value` の文字列化は失敗しない。JSON は改行をエスケープするので、1 行になる。
        Value::Object(object).to_string()
    }
}

/// メッセージの読み書きの失敗
#[derive(Debug)]
pub enum ProtocolError {
    Io(io::Error),
    /// 1 行が上限を超えた
    TooLarge,
    /// JSON として読めない（JSON-RPC の `-32700`）
    Parse(String),
    /// JSON だが、JSON-RPC 2.0 のメッセージではない（`-32600`）
    InvalidRequest(String),
}

impl ProtocolError {
    /// 相手に返すエラー（`id` が分からないので、応答の `id` は null）
    pub fn to_rpc_error(&self) -> RpcError {
        match self {
            ProtocolError::Parse(e) => {
                RpcError::new(code::PARSE_ERROR, format!("parse error: {e}"))
            }
            ProtocolError::InvalidRequest(e) => {
                RpcError::new(code::INVALID_REQUEST, format!("invalid request: {e}"))
            }
            other => RpcError::internal(other),
        }
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::Io(e) => write!(f, "I/O error ({e})"),
            ProtocolError::TooLarge => {
                write!(f, "a message is larger than {MAX_MESSAGE_BYTES} bytes")
            }
            ProtocolError::Parse(e) => write!(f, "not JSON ({e})"),
            ProtocolError::InvalidRequest(e) => write!(f, "not a JSON-RPC 2.0 message ({e})"),
        }
    }
}

impl From<io::Error> for ProtocolError {
    fn from(e: io::Error) -> Self {
        ProtocolError::Io(e)
    }
}

/// 1 行を、メッセージにする
pub fn decode(line: &str) -> Result<Message, ProtocolError> {
    let value: Value =
        serde_json::from_str(line).map_err(|e| ProtocolError::Parse(e.to_string()))?;
    let invalid = |reason: &str| Err(ProtocolError::InvalidRequest(reason.to_string()));
    let Value::Object(mut object) = value else {
        // 配列（バッチ）には対応しない
        return invalid("a message must be a JSON object (batches are not supported)");
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return invalid("'jsonrpc' must be \"2.0\"");
    }
    let params = object.remove("params").unwrap_or(Value::Null);
    if !(params.is_null() || params.is_object() || params.is_array()) {
        return invalid("'params' must be an object or an array");
    }
    let id = object.remove("id");
    if let Some(id) = &id
        && !(id.is_string() || id.is_number() || id.is_null())
    {
        return invalid("'id' must be a string or a number");
    }
    if let Some(method) = object.remove("method") {
        let Value::String(method) = method else {
            return invalid("'method' must be a string");
        };
        return match id {
            // 通知は、`id` の項目がないものだけ。null は、どの要求への応答か分からなくなるので受けない。
            Some(Value::Null) => invalid("the 'id' of a request must not be null"),
            Some(id) => Ok(Message::Request { id, method, params }),
            None => Ok(Message::Notification { method, params }),
        };
    }
    let Some(id) = id else {
        return invalid("a message needs a 'method', or an 'id' with a result or an error");
    };
    match (object.remove("result"), object.remove("error")) {
        (Some(result), None) => Ok(Message::Response {
            id,
            outcome: Ok(result),
        }),
        (None, Some(error)) => {
            let error: RpcError = serde_json::from_value(error).map_err(|_| {
                ProtocolError::InvalidRequest(
                    "'error' needs a numeric 'code' and a 'message'".into(),
                )
            })?;
            Ok(Message::Response {
                id,
                outcome: Err(error),
            })
        }
        _ => invalid("a response has exactly one of 'result' and 'error'"),
    }
}

/// 1 つのメッセージを、書くバイト列（1 行。改行で終える）にする
pub fn encode(message: &Message) -> Result<Vec<u8>, ProtocolError> {
    let mut line = message.to_line();
    if line.len() >= MAX_MESSAGE_BYTES {
        return Err(ProtocolError::TooLarge);
    }
    line.push('\n');
    Ok(line.into_bytes())
}

/// 1 つのメッセージを書き、流す。テスト用のプラグインと、このファイルのテストが使う（YUI は `encode` したものを、
/// 書くスレッドに渡す）。
#[allow(dead_code)]
pub fn write_message<W: Write>(out: &mut W, message: &Message) -> Result<(), ProtocolError> {
    out.write_all(&encode(message)?)?;
    out.flush()?;
    Ok(())
}

/// 1 つのメッセージを読む。空の行は読み飛ばす。入力が終わっていれば `Ok(None)`（相手が閉じた）。
pub fn read_message<R: BufRead>(input: &mut R) -> Result<Option<Message>, ProtocolError> {
    loop {
        let mut bytes = Vec::new();
        // 上限より 1 バイト多く読んで、超えたかを知る
        let read = input
            .by_ref()
            .take(MAX_MESSAGE_BYTES as u64 + 1)
            .read_until(b'\n', &mut bytes)?;
        if read == 0 {
            return Ok(None);
        }
        if bytes.len() > MAX_MESSAGE_BYTES {
            return Err(ProtocolError::TooLarge);
        }
        let line = std::str::from_utf8(&bytes)
            .map_err(|e| ProtocolError::Parse(format!("not UTF-8 ({e})")))?
            .trim();
        if line.is_empty() {
            continue;
        }
        return decode(line).map(Some);
    }
}

/// プラグイン API の版（`major.minor`）。`plugin.yaml` の `api_version` と `initialize` の `apiVersion` は、
/// プラグインが必要とする最低の版を表す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ApiVersion {
    pub major: u64,
    pub minor: u64,
}

impl ApiVersion {
    pub const fn new(major: u64, minor: u64) -> Self {
        Self { major, minor }
    }

    /// `"1"`（`1.0` の意味）か `"1.2"` を読む
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || format!("'{text}' is not an API version (use major.minor, for example 1.0)");
        let number = |part: &str| {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            part.parse::<u64>().map_err(|_| bad())
        };
        match text.trim().split_once('.') {
            None => Ok(Self::new(number(text.trim())?, 0)),
            Some((major, minor)) => Ok(Self::new(number(major)?, number(minor)?)),
        }
    }

    /// このアプリの版 `supported` が、必要な版 `self` を満たすか（同じ major で、minor が足りている）
    pub fn is_met_by(self, supported: ApiVersion) -> bool {
        self.major == supported.major && self.minor <= supported.minor
    }
}

impl fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl Serialize for ApiVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ApiVersion {
    /// 文字列（`"1.0"`、`"1"`）か、整数（`1`）で書ける
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) => Self::parse(&text).map_err(serde::de::Error::custom),
            Value::Number(n) if n.is_u64() => Ok(Self::new(n.as_u64().unwrap_or(0), 0)),
            _ => Err(serde::de::Error::custom(
                "an API version is a string like \"1.0\" or an integer",
            )),
        }
    }
}

/// `initialize` の `app`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

/// `initialize` の `api`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiInfo {
    pub version: ApiVersion,
    /// この YUI が答える API のメソッド
    pub methods: Vec<String>,
}

/// `initialize` の `plugin`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
}

/// YUI → プラグイン: `initialize` の `params`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    pub protocol_version: u64,
    pub app: AppInfo,
    pub api: ApiInfo,
    pub plugin: PluginInfo,
}

/// メニュー項目の宣言（`plugin.yaml` の `menu_items` と同じ項目）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    pub location: String,
    pub order: i64,
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub args: Value,
}

/// プラグインが宣言する能力
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    #[serde(default)]
    pub commands: Vec<String>,
    #[serde(default)]
    pub menu_items: Vec<MenuItem>,
}

/// プラグイン → YUI: `initialize` の `result`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    pub name: String,
    pub version: String,
    /// プラグインが必要とする、API の最低の版
    pub api_version: ApiVersion,
    #[serde(default)]
    pub capabilities: Capabilities,
}

/// YUI → プラグイン: `command/execute` の `params`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecuteParams {
    pub command: String,
    #[serde(default)]
    pub target: Value,
    #[serde(default)]
    pub args: Value,
}

/// プラグイン → YUI: `log/message` の `params`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogParams {
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(message: Message) {
        let mut wire = Vec::new();
        write_message(&mut wire, &message).expect("write");
        assert_eq!(wire.iter().filter(|&&b| b == b'\n').count(), 1);
        let mut input = wire.as_slice();
        assert_eq!(read_message(&mut input).expect("read"), Some(message));
        assert_eq!(read_message(&mut input).expect("end"), None);
    }

    #[test]
    fn every_kind_of_message_survives_a_round_trip() {
        round_trip(Message::request(
            7,
            "command/execute",
            json!({"command": "plugin.sample.go", "target": null, "args": {"a": [1, 2]}}),
        ));
        round_trip(Message::notification(
            "log/message",
            json!({"message": "a line\nwith a newline"}),
        ));
        round_trip(Message::notification("initialized", Value::Null));
        round_trip(Message::success(json!(7), json!(["x", 1.5, null])));
        round_trip(Message::success(json!("abc"), Value::Null));
        round_trip(Message::failure(
            json!(8),
            RpcError {
                code: -32602,
                message: "bad".into(),
                data: Some(json!({"why": "because"})),
            },
        ));
    }

    #[test]
    fn a_message_is_one_line_with_jsonrpc_2_0() {
        let line = Message::request(1, "m", json!({"s": "a\nb"})).to_line();
        assert!(!line.contains('\n'));
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], 1);
        assert_eq!(value["method"], "m");
    }

    #[test]
    fn only_a_message_without_an_id_is_a_notification() {
        let note = decode(r#"{"jsonrpc":"2.0","method":"initialized"}"#).unwrap();
        assert!(matches!(note, Message::Notification { .. }));
        let null_id = decode(r#"{"jsonrpc":"2.0","id":null,"method":"x"}"#).unwrap_err();
        assert_eq!(null_id.to_rpc_error().code, code::INVALID_REQUEST);
        // 応答の `id` は null でよい（相手が、こちらの行を読めなかったとき）
        let answer =
            decode(r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"m"}}"#).unwrap();
        assert!(matches!(
            answer,
            Message::Response {
                id: Value::Null,
                ..
            }
        ));
        let request = decode(r#"{"jsonrpc":"2.0","id":"a","method":"x","params":[1]}"#).unwrap();
        assert!(matches!(request, Message::Request { .. }));
    }

    #[test]
    fn messages_that_are_not_json_rpc_are_refused_with_the_right_code() {
        let parse = decode("{not json").unwrap_err();
        assert_eq!(parse.to_rpc_error().code, code::PARSE_ERROR);
        for text in [
            r#"{"id":1,"method":"x"}"#,
            r#"{"jsonrpc":"1.0","id":1,"method":"x"}"#,
            r#"[{"jsonrpc":"2.0","id":1,"method":"x"}]"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":1,"error":{"code":1,"message":"m"}}"#,
            r#"{"jsonrpc":"2.0","id":1,"error":{"message":"no code"}}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":5}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"x","params":3}"#,
            r#"{"jsonrpc":"2.0","id":true,"method":"x"}"#,
        ] {
            let error = decode(text).unwrap_err();
            assert_eq!(
                error.to_rpc_error().code,
                code::INVALID_REQUEST,
                "{text}: {error}"
            );
        }
    }

    #[test]
    fn blank_lines_are_skipped_and_a_last_line_without_a_newline_is_read() {
        let wire =
            b"\n  \n{\"jsonrpc\":\"2.0\",\"method\":\"a\"}\n{\"jsonrpc\":\"2.0\",\"method\":\"b\"}";
        let mut input = &wire[..];
        let first = read_message(&mut input).unwrap().unwrap();
        let second = read_message(&mut input).unwrap().unwrap();
        assert!(matches!(first, Message::Notification { ref method, .. } if method == "a"));
        assert!(matches!(second, Message::Notification { ref method, .. } if method == "b"));
        assert!(read_message(&mut input).unwrap().is_none());
    }

    #[test]
    fn a_line_that_is_too_long_is_refused() {
        let mut wire = vec![b'a'; MAX_MESSAGE_BYTES + 1];
        wire.push(b'\n');
        let mut input = wire.as_slice();
        assert!(matches!(
            read_message(&mut input),
            Err(ProtocolError::TooLarge)
        ));
    }

    #[test]
    fn api_versions_parse_compare_and_print() {
        assert_eq!(ApiVersion::parse("1").unwrap(), ApiVersion::new(1, 0));
        assert_eq!(ApiVersion::parse("1.2").unwrap(), ApiVersion::new(1, 2));
        assert!(ApiVersion::parse("1.").is_err());
        assert!(ApiVersion::parse("a").is_err());
        assert!(ApiVersion::parse("1.2.3").is_err());
        assert_eq!(ApiVersion::new(1, 2).to_string(), "1.2");
        let supported = ApiVersion::new(1, 2);
        assert!(ApiVersion::new(1, 0).is_met_by(supported));
        assert!(ApiVersion::new(1, 2).is_met_by(supported));
        assert!(!ApiVersion::new(1, 3).is_met_by(supported));
        assert!(!ApiVersion::new(2, 0).is_met_by(supported));
        assert!(!ApiVersion::new(0, 0).is_met_by(supported));
    }

    #[test]
    fn an_api_version_is_read_from_a_string_or_an_integer() {
        let from = |value: Value| serde_json::from_value::<ApiVersion>(value);
        assert_eq!(from(json!("1.0")).unwrap(), ApiVersion::new(1, 0));
        assert_eq!(from(json!(1)).unwrap(), ApiVersion::new(1, 0));
        assert!(from(json!(1.5)).is_err());
        assert!(from(json!(null)).is_err());
        assert_eq!(
            serde_json::to_value(ApiVersion::new(1, 0)).unwrap(),
            json!("1.0")
        );
    }

    #[test]
    fn initialize_results_use_camel_case_keys_and_default_the_capabilities() {
        let result: InitializeResult = serde_json::from_value(json!({
            "name": "sample",
            "version": "0.1.0",
            "apiVersion": "1.0",
            "capabilities": {
                "commands": ["plugin.sample.go"],
                "menuItems": [{
                    "location": "menu/view", "order": 500, "label": "Go",
                    "command": "plugin.sample.go"
                }]
            }
        }))
        .unwrap();
        assert_eq!(result.api_version, ApiVersion::new(1, 0));
        assert_eq!(result.capabilities.menu_items[0].args, Value::Null);
        let bare: InitializeResult =
            serde_json::from_value(json!({"name": "s", "version": "1", "apiVersion": 1})).unwrap();
        assert_eq!(bare.capabilities, Capabilities::default());
    }
}
