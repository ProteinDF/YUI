//! テスト専用: プラグインのふりをする子プロセス（`plugin_process::child` のテストが起動する）。
//!
//! 引数でふるまいを選ぶ（標準入出力の JSON-RPC 2.0。`initialize` の要求を待って答える）:
//! - なし / `stderr`: `initialize` に答え、`command/execute` に答える（`stderr` は標準エラーにも書く）
//! - `silent`: `initialize` に答えない
//! - `badinit`: `initialize` にエラーで答える
//! - `newapi`: 新しい API の版（1.9）を必要とすると答える。`wrongname`: 別の名前で答える
//! - `dieinit`: `initialize` を受けたら終わる
//! - `garbage`: JSON ではない行を送る
//! - `nullid`: `id` が null の要求を送り、答えのエラーコードを標準エラーに書く
//! - `flood`: `initialize` に答えたあと、標準入力を読まずに、要求 `test/big` を送り続ける
//! - `stubborn`: `initialize` に答えたあと、標準入力が閉じても終わらない（強制終了のテスト用）
//!
//! - `oneshot <入力> <出力>`: 入力ファイルのコマンドを 1 回実行し、出力ファイルを書いて終わる
//!
//! `command/execute` のコマンドは、名前の最後で選ぶ: `echo`（args をそのまま返す）、`target`（target を返す）、
//! `fail`（エラー `boom`）、`log`（`log/message` を 1 行送る。`oneshot` では標準出力と標準エラーに書く）、
//! `exit`（答えずに終わる）、`ask`（args の `method` と `params` で YUI に要求を送り、答えかエラーを返す）、
//! `burst`（args の `methods` の要求を、答えを待たずに全部送り、答えを届いた順に並べて返す）、
//! `hang`（`oneshot` で、終わらない）。
#![allow(dead_code)]

#[path = "../src/plugin_process/protocol.rs"]
mod protocol;

use protocol::{Message, RpcError, read_message, write_message};
use rmpv::Value;
use serde_json::json;
use std::io::{BufReader, stdin, stdout};
use std::thread::sleep;
use std::time::Duration;

/// `oneshot`: 入力ファイルのコマンドを実行して、出力ファイルを書く
fn run_oneshot(input: &str, output: &str) {
    let bytes = std::fs::read(input).expect("read the input file");
    let value = rmpv::decode::read_value(&mut bytes.as_slice()).expect("msgpack");
    let get = |key: &str| {
        value
            .as_map()
            .and_then(|map| map.iter().find(|(k, _)| k.as_str() == Some(key)))
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Nil)
    };
    let command = get("command").as_str().unwrap_or("").to_string();
    let (ok, error, result) = match command.rsplit('.').next().unwrap_or("") {
        "echo" => (true, Value::Nil, get("args")),
        "fail" => (false, Value::from("boom"), Value::Nil),
        "log" => {
            println!("printed to stdout");
            eprintln!("written to stderr");
            (true, Value::Nil, Value::Nil)
        }
        "exit" => {
            eprintln!("goodbye from exit");
            std::process::exit(3);
        }
        "hang" => loop {
            sleep(Duration::from_secs(1));
        },
        other => (
            false,
            Value::from(format!("unknown command '{other}'")),
            Value::Nil,
        ),
    };
    let reply = Value::Map(vec![
        (Value::from("v"), Value::from(protocol::PROTOCOL_VERSION)),
        (Value::from("ok"), Value::Boolean(ok)),
        (Value::from("error"), error),
        (Value::from("result"), result),
    ]);
    let mut body = Vec::new();
    rmpv::encode::write_value(&mut body, &reply).expect("encode");
    std::fs::write(output, body).expect("write the output file");
}

fn initialize_result(mode: &str) -> serde_json::Value {
    json!({
        "name": if mode == "wrongname" { "someone-else" } else { "test-plugin" },
        "version": "1.0",
        "apiVersion": if mode == "newapi" { "1.9" } else { "1.0" },
        "capabilities": {
            "commands": ["plugin.test-plugin.echo", "plugin.test-plugin.fail"],
            "menuItems": [{
                "location": "menu/view",
                "order": 500,
                "label": "Echo",
                "command": "plugin.test-plugin.echo"
            }]
        }
    })
}

/// `initialize` の内容の要点（テストが標準エラーで確かめる）
fn describe_initialize(params: &serde_json::Value) -> String {
    let text = |value: &serde_json::Value| value.as_str().unwrap_or("?").to_string();
    let methods: Vec<String> = params["api"]["methods"]
        .as_array()
        .map(|list| list.iter().map(text).collect())
        .unwrap_or_default();
    format!(
        "initialize: protocolVersion={} app={} api={} methods={} plugin={}",
        params["protocolVersion"],
        text(&params["app"]["name"]),
        text(&params["api"]["version"]),
        methods.join(","),
        text(&params["plugin"]["name"]),
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_default();
    if mode == "oneshot" {
        run_oneshot(&args[2], &args[3]);
        return;
    }
    let mut out = stdout().lock();
    let mut input = BufReader::new(stdin().lock());

    if mode == "stderr" {
        eprintln!("hello on stderr");
    }
    if mode == "garbage" {
        use std::io::Write;
        writeln!(out, "this is not json").expect("garbage");
        out.flush().expect("flush");
        // YUI が読むのをやめても、標準入力が閉じるまで待つ
        while let Ok(Some(_)) = read_message(&mut input) {}
        return;
    }

    if mode == "nullid" {
        let question = Message::Request {
            id: serde_json::Value::Null,
            method: "rpc.discover".into(),
            params: serde_json::Value::Null,
        };
        write_message(&mut out, &question).expect("null id");
        while let Ok(Some(message)) = read_message(&mut input) {
            if let Message::Response {
                id,
                outcome: Err(e),
            } = message
            {
                eprintln!("answer to id {id}: {}", e.code);
            }
        }
        return;
    }

    // 標準入力が閉じる（YUI が終わらせる）まで、要求に答える
    while let Ok(Some(message)) = read_message(&mut input) {
        match message {
            Message::Notification { method, .. } => {
                if method == "initialized" && mode == "stderr" {
                    eprintln!("got initialized");
                }
            }
            Message::Request { id, method, params } if method == "initialize" => {
                match mode.as_str() {
                    "silent" => continue,
                    "dieinit" => std::process::exit(3),
                    "badinit" => {
                        let error = RpcError::new(-32000, "unsupported protocol");
                        write_message(&mut out, &Message::failure(id, error)).expect("error");
                        continue;
                    }
                    _ => {}
                }
                if mode == "stderr" {
                    eprintln!("{}", describe_initialize(&params));
                }
                write_message(&mut out, &Message::success(id, initialize_result(&mode)))
                    .expect("initialize");
                if mode == "flood" {
                    for i in 0u64.. {
                        let ask = Message::request(i, "test/big", serde_json::Value::Null);
                        if write_message(&mut out, &ask).is_err() {
                            return;
                        }
                    }
                }
                if mode == "stubborn" {
                    loop {
                        sleep(Duration::from_secs(1));
                    }
                }
            }
            Message::Request { id, method, params } if method == "command/execute" => {
                let command = params["command"].as_str().unwrap_or("").to_string();
                let reply = match command.rsplit('.').next().unwrap_or("") {
                    "echo" => Message::success(id, params["args"].clone()),
                    "target" => Message::success(id, params["target"].clone()),
                    "fail" => Message::failure(id, RpcError::new(-32000, "boom")),
                    "log" => {
                        write_message(
                            &mut out,
                            &Message::notification("log/message", json!({"message": "a log line"})),
                        )
                        .expect("log");
                        Message::success(id, serde_json::Value::Null)
                    }
                    "exit" => {
                        eprintln!("goodbye from exit");
                        std::process::exit(3);
                    }
                    "ask" => {
                        let ask = &params["args"];
                        let question = Message::Request {
                            id: json!("q1"),
                            method: ask["method"].as_str().unwrap_or("").to_string(),
                            params: ask["params"].clone(),
                        };
                        write_message(&mut out, &question).expect("ask");
                        // 答えが来るまで読む（その間に届く、ほかのメッセージは捨てる）
                        let mut answer = json!({});
                        while let Ok(Some(next)) = read_message(&mut input) {
                            if let Message::Response { id, outcome } = next
                                && id == json!("q1")
                            {
                                answer = match outcome {
                                    Ok(value) => json!({"result": value}),
                                    Err(e) => {
                                        json!({"error": {"code": e.code, "message": e.message}})
                                    }
                                };
                                break;
                            }
                        }
                        Message::success(id, answer)
                    }
                    "burst" => {
                        let methods = params["args"]["methods"].as_array().expect("methods");
                        for (i, method) in methods.iter().enumerate() {
                            let ask = Message::request(
                                i as u64,
                                method.as_str().expect("a method"),
                                serde_json::Value::Null,
                            );
                            write_message(&mut out, &ask).expect("ask");
                        }
                        let mut answers = Vec::new();
                        while answers.len() < methods.len() {
                            match read_message(&mut input) {
                                Ok(Some(Message::Response { id, .. })) => answers.push(id),
                                Ok(Some(_)) => {}
                                _ => return,
                            }
                        }
                        Message::success(id, json!(answers))
                    }
                    other => Message::failure(
                        id,
                        RpcError::new(-32000, format!("unknown command '{other}'")),
                    ),
                };
                write_message(&mut out, &reply).expect("result");
            }
            Message::Request { id, method, .. } => {
                write_message(
                    &mut out,
                    &Message::failure(id, RpcError::method_not_found(&method)),
                )
                .expect("method not found");
            }
            Message::Response { .. } => {}
        }
    }
}
