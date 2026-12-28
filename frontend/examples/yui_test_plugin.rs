//! テスト専用: プラグインのふりをする子プロセス（`plugin_process::child` のテストが起動する）。
//!
//! 1 つ目の引数でふるまいを、2 つ目の引数で名乗る名前（省くと `test-plugin`）を選ぶ（標準入出力の JSON-RPC 2.0。
//! `initialize` の要求を待って答える）:
//! - なし / `stderr`: `initialize` に答え、`command/execute` に答える（`stderr` は標準エラーにも書く）
//! - `silent`: `initialize` に答えない（受け取ったら、番号を標準エラーに書く）
//! - `badinit`: `initialize` にエラーで答える
//! - `newapi`: 新しい API の版（1.9）を必要とすると答える。`wrongname`: 別の名前で答える
//! - `dieinit`: `initialize` を受けたら終わる
//! - `garbage`: JSON ではない行を送る
//! - `nullid`: `id` が null の要求を送り、答えのエラーコードを標準エラーに書く
//! - `flood`: `initialize` に答えたあと、標準入力を読まずに、要求 `test/big` を送り続ける
//! - `stubborn`: `initialize` に答えたあと、標準入力が閉じても終わらない（強制終了のテスト用）
//! - `badcaps`: 受け付けられない能力（名前空間の外のコマンド、知らない場所の項目）を答える
//!
//! `command/execute` のコマンドは、名前の最後で選ぶ: `echo`（args をそのまま返す）、`target`（target を返す）、
//! `fail`（エラー `boom`）、`log`（`log/message` を 1 行送る）、
//! `exit`（答えずに終わる）、`ask`（args の `method` と `params` で YUI に要求を送り、答えかエラーを返す）、
//! `burst`（args の `methods` の要求を、答えを待たずに全部送り、答えを届いた順に並べて返す）、
//! `pid`（プロセスの番号を返す）、`count`（このプロセスで `count` を実行した回数を返す）、
//! `hang`（番号をログに書き、答えずに止まる。標準入力が閉じても終わらない）、
//! `bye`（args の数だけ `x` を並べた文字列を答えて、すぐ終わる）、
//! `linger`（番号を答えてから、`hang` と同じように止まる）、`garble`（JSON ではない行を書いて止まる）、
//! `look`（選択と構造を YUI に頼み、構造のファイルを読んで、番号、答え、ファイルの大きさを返す）、
//! `hold`（構造を頼み、ファイルのパスと番号をログに書いて、`hang` と同じように止まる）。
#![allow(dead_code)]

#[path = "../src/plugin_process/protocol.rs"]
mod protocol;

use protocol::{Message, RpcError, read_message, write_message};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write, stdin, stdout};
use std::thread::sleep;
use std::time::Duration;

/// YUI に要求を送り、答え（`result` か `error` を持つ JSON）を待つ。その間に届く、ほかのメッセージは捨てる
fn ask(out: &mut impl Write, input: &mut impl BufRead, method: &str, params: Value) -> Value {
    let question = Message::Request {
        id: json!("q1"),
        method: method.to_string(),
        params,
    };
    write_message(out, &question).expect("ask");
    while let Ok(Some(next)) = read_message(input) {
        if let Message::Response { id, outcome } = next
            && id == json!("q1")
        {
            return match outcome {
                Ok(value) => json!({"result": value}),
                Err(e) => json!({"error": {"code": e.code, "message": e.message}}),
            };
        }
    }
    json!({})
}

fn log(out: &mut impl Write, message: String) {
    let line = Message::notification("log/message", json!({"message": message}));
    write_message(out, &line).expect("log");
}

/// 止められるまで、何もしない
fn hang() -> ! {
    loop {
        sleep(Duration::from_secs(1));
    }
}

fn initialize_result(mode: &str, name: &str) -> Value {
    let echo = if mode == "badcaps" {
        "file.new".to_string()
    } else {
        format!("plugin.{name}.echo")
    };
    json!({
        "name": if mode == "wrongname" { "someone-else" } else { name },
        "version": "1.0",
        "apiVersion": if mode == "newapi" { "1.9" } else { "1.0" },
        "capabilities": {
            "commands": [echo, format!("plugin.{name}.fail")],
            "menuItems": [{
                "location": if mode == "badcaps" { "menu/nowhere" } else { "menu/view" },
                "order": 500,
                "label": "Echo",
                "command": echo
            }]
        }
    })
}

/// `initialize` の内容の要点（テストが標準エラーで確かめる）
fn describe_initialize(params: &Value) -> String {
    let text = |value: &Value| value.as_str().unwrap_or("?").to_string();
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
    let name = args.get(2).map_or("test-plugin", String::as_str);
    let mut count = 0;
    let mut out = stdout().lock();
    let mut input = BufReader::new(stdin().lock());

    if mode == "stderr" {
        eprintln!("hello on stderr");
    }
    if mode == "garbage" {
        writeln!(out, "this is not json").expect("garbage");
        out.flush().expect("flush");
        // YUI が読むのをやめても、標準入力が閉じるまで待つ
        while let Ok(Some(_)) = read_message(&mut input) {}
        return;
    }

    if mode == "nullid" {
        let question = Message::Request {
            id: Value::Null,
            method: "rpc.discover".into(),
            params: Value::Null,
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
                    "silent" => {
                        eprintln!("silent in {}.", std::process::id());
                        continue;
                    }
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
                write_message(
                    &mut out,
                    &Message::success(id, initialize_result(&mode, name)),
                )
                .expect("initialize");
                if mode == "flood" {
                    for i in 0u64.. {
                        let ask = Message::request(i, "test/big", Value::Null);
                        if write_message(&mut out, &ask).is_err() {
                            return;
                        }
                    }
                }
                if mode == "stubborn" {
                    hang();
                }
            }
            Message::Request { id, method, params } if method == "command/execute" => {
                let command = params["command"].as_str().unwrap_or("").to_string();
                let reply = match command.rsplit('.').next().unwrap_or("") {
                    "echo" => Message::success(id, params["args"].clone()),
                    "target" => Message::success(id, params["target"].clone()),
                    "fail" => Message::failure(id, RpcError::new(-32000, "boom")),
                    "log" => {
                        log(&mut out, "a log line".into());
                        Message::success(id, Value::Null)
                    }
                    "pid" => Message::success(id, json!(std::process::id())),
                    "count" => {
                        count += 1;
                        Message::success(id, json!(count))
                    }
                    "hang" => {
                        log(&mut out, format!("hanging in {}.", std::process::id()));
                        hang();
                    }
                    "bye" => {
                        let size = params["args"].as_u64().unwrap_or(0) as usize;
                        let answer = Message::success(id, json!("x".repeat(size)));
                        write_message(&mut out, &answer).expect("result");
                        std::process::exit(0);
                    }
                    "linger" => {
                        let answer = Message::success(id, json!(std::process::id()));
                        write_message(&mut out, &answer).expect("result");
                        hang();
                    }
                    "garble" => {
                        writeln!(out, "this is not json").expect("garble");
                        out.flush().expect("flush");
                        hang();
                    }
                    "look" => {
                        let selection = ask(&mut out, &mut input, "selection/get", Value::Null);
                        let structure = ask(&mut out, &mut input, "structure/get", Value::Null);
                        let path = structure["result"]["path"].as_str().unwrap_or("");
                        let bytes = std::fs::read(path).map(|b| b.len()).unwrap_or(0);
                        Message::success(
                            id,
                            json!({
                                "pid": std::process::id(),
                                "selection": selection,
                                "structure": structure,
                                "bytes": bytes,
                            }),
                        )
                    }
                    "hold" => {
                        let structure = ask(&mut out, &mut input, "structure/get", Value::Null);
                        let path = structure["result"]["path"].as_str().unwrap_or("");
                        log(
                            &mut out,
                            format!("holding {path} in {}.", std::process::id()),
                        );
                        hang();
                    }
                    "exit" => {
                        eprintln!("goodbye from exit");
                        std::process::exit(3);
                    }
                    "ask" => {
                        let question = &params["args"];
                        let method = question["method"].as_str().unwrap_or("");
                        let answer = ask(&mut out, &mut input, method, question["params"].clone());
                        Message::success(id, answer)
                    }
                    "burst" => {
                        let methods = params["args"]["methods"].as_array().expect("methods");
                        for (i, method) in methods.iter().enumerate() {
                            let ask = Message::request(
                                i as u64,
                                method.as_str().expect("a method"),
                                Value::Null,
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
