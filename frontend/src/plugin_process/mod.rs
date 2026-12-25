//! 子プロセスとして動くプラグイン（architecture.md §6.4）。
//!
//! `protocol` は YUI とプラグインの間のメッセージ（JSON-RPC 2.0、1 行に 1 つ）、`child` は子プロセスの起動・
//! 通信・終了、`on_demand` は呼び出しごとにプロセスを起動する寿命（`child` を使う）、
//! `python` は Python のプラグインを動かすランナー、`private_files` はファイルを渡すための一時フォルダーである。
//! プラグインの読み込みと実行（`plugins.rs`）が使う。

pub mod child;
pub mod on_demand;
pub mod private_files;
pub mod protocol;
pub mod python;
