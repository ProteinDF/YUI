//! 子プロセスとして動くプラグイン（architecture.md §6.4）。
//!
//! `protocol` は YUI とプラグインの間のメッセージ（JSON-RPC 2.0、1 行に 1 つ）、`child` は子プロセスの起動・
//! 通信・終了、`oneshot` は呼ぶたびに起動する方式（msgpack のファイル。`on_demand` に置き換える予定）、
//! `python` は Python のプラグインを動かすランナー、`convert` は値の変換、
//! `private_files` はファイルを渡すための一時フォルダーである。
//! プラグインの読み込みと実行（`plugins.rs`）が使う。

pub mod child;
pub mod convert;
pub mod oneshot;
pub mod private_files;
pub mod protocol;
pub mod python;
