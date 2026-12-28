# YUI のプラグインのプロトコル

> [!NOTE]
> [英語版 (English canonical version)](plugin-protocol.md) が正本です。

この文書は、Python 以外の言語でプラグインを書く人と、YUI が同梱するランナーを使わずに Python でプラグインを書く人のためのものです。Python のパッケージとして書くプラグイン（`register(app)`。[plugin-authoring.ja.md](plugin-authoring.ja.md) を参照）には要りません。設計は [architecture.ja.md](../../architecture.ja.md) の 6.4 節にあり、YUI が答えるメソッドは [openrpc.json](openrpc.json) に記述しています。

> [!WARNING]
> プラグインは、利用者が実行するどのプログラムとも同じ権限で動きます。サンドボックスはありません。信頼できるプラグインだけを有効にしてください。

## 概要

YUI は、あなたのプログラムを子プロセスとして起動し、そのプロセスの標準入力と標準出力で、[JSON-RPC 2.0](https://www.jsonrpc.org/specification) のメッセージを 1 行に 1 つずつやり取りします。LSP と MCP と同じ形です。必要なのは、その言語の JSON のライブラリ（たいていの言語にあります）だけです。

方式は 2 つあり、`plugin.yaml` の `mode` で選びます。メッセージとプラグイン API は、どちらも同じです。

- `resident`（既定）: YUI の起動とともにプログラムが起動し、動き続けます。YUI が `initialize` を送ったときに、提供するものを伝え、YUI が送るコマンドに答えます。YUI にデータを頼む（プラグイン API）こともできます。
- `on_demand`: コマンドを呼ぶたびにプログラムを起動し、答えたら止めます。わずかな違いは「on_demand の方式」を参照してください。

## プロセスの起動

`plugin.yaml` の `command` に、プログラムと引数をリストで書きます（シェルは通しません）。

```yaml
name: raw-python
version: 0.1.0
api_version: 1
command: [python3, plugin.py]
```

- 作業フォルダーは、プラグインのフォルダーです。ディレクトリを含まないプログラム名（`python3`）は `PATH` から探し、ディレクトリを含む相対パス（`bin/run`）は、プラグインのフォルダーからのパスとして扱います。
- 標準出力は、プロトコル専用です。ほかのものを出力しないでください。
- 標準エラーに書いたものは、プラグインのフォルダーの `plugin.log` に、1 行ずつ `<name>: <行>` の形で追記されます。デバッグの出力に使えます。`initialize` に答える前にプログラムが終わったときは、最後の行が失敗の理由として表示されます。
- 起動から 5 秒以内に、要求 `initialize` に答えなければなりません（下を参照）。間に合わなければ、そのプラグイン（`on_demand` では、その呼び出し）は失敗になります。

## メッセージ

メッセージは、1 行に書いた 1 つの JSON オブジェクトです。UTF-8 の JSON を、改行で終えます。JSON は文字列の中の改行を `\n` と書くので、メッセージの中に生の改行は入りません。1 つのメッセージは 16 MiB までです。大きなデータは、ファイルのパスで渡してください。空の行は無視されます。バッチ（メッセージの JSON 配列）には対応しません。

どのメッセージも `"jsonrpc": "2.0"` を持ち、次の 3 種類のどれかです。双方が 3 種類とも送ります。

- **要求**は、`id`（あなたが決める数か文字列。null は不可）、`method`、あれば `params`（オブジェクトか配列）を持ちます。相手が答えます。
- **応答**は、要求の `id` と、`result` か `error` のどちらか（両方は不可）を持ちます。`error` は、`code`（整数）、`message`（文字列）、任意の `data` を持つオブジェクトです。
- **通知**は、`method` と `params` を持ち、`id` の項目がありません。答えはありません。`"id": null` と `method` を持つメッセージは、通知ではなく、不正な要求です。

要求の `id` は、双方がそれぞれ決めます。メソッド名は、各部分を `/` で区切ります（`command/execute`）。知らない鍵は無視されます。

エラーコードは JSON-RPC のものです: `-32700` パースエラー、`-32600` 不正な要求、`-32601` メソッドが見つからない、`-32602` 不正なパラメーター、`-32603` 内部エラー。`-32000` から `-32099` は、答える側が決めるエラーのためのものです。あなたのエラー（たとえば、失敗したコマンドに `-32000`）に使ってください。YUI の応答には、今は独自のコードはありません。後で決めたら、[openrpc.json](openrpc.json) に載せます。

JSON でない行、または JSON-RPC 2.0 のメッセージでない行は、プロトコルの誤りです。YUI は、エラー（`id` は null、コードは `-32700` か `-32600`）で答え、`plugin.log` に書き、そのプラグインからの読み取りをやめます。そのプラグインは、まだ `initialize` に答えていなければすぐに、答えていれば次のコマンドで、失敗になります。`on_demand` では、その呼び出しが失敗になります。YUI の知らない要求には、エラー `-32601` で答えます。あなたも、知らない要求には同じように答えてください。

## initialize（YUI からプラグインへ）

最初のメッセージです。要求なので、5 秒以内に答えてください。`params` は次のとおりです。

| 鍵 | 意味 |
|-----|---------|
| `protocolVersion` | このメッセージの規則の版。整数で、今は `1`。対応していなければ、エラーで答えて終わってください。 |
| `app` | YUI の `name` と `version`。 |
| `api` | `version`（この YUI が持つプラグイン API の版。`"1.0"`）と、`methods`（この YUI が答える API のメソッドの名前。「API を呼ぶ」を参照）。 |
| `plugin` | `name`。YUI がそのプラグインを知っている名前（フォルダーの名前）。 |

答えの `result` は次のとおりです。

- `name`: 文字列。`plugin.yaml` の `name`、つまりフォルダーの名前と同じでなければなりません。
- `version`: 文字列。
- `apiVersion`: あなたが必要とする、プラグイン API の最低の版を `"major.minor"` で（`"1.0"`。整数の `1` も `1.0` の意味）。major は YUI と同じで、minor は YUI 以下でなければなりません。そうでなければ、そのプラグインは読み込まれず、理由に両方の版が出ます。YUI は、プログラムを起動する前に、`plugin.yaml` の `api_version` も同じように検査します。`plugin.yaml` では、minor は引用符をつけて書いてください（`"1.10"`）。引用符のない `1.10` は、YAML では数の `1.1` になるので、YUI は受け付けません。
- `capabilities`: 提供するもの。
  - `commands`: コマンドの識別子（文字列）のリスト。どの識別子も `plugin.<name>.` で始まらなければなりません。
  - `menuItems`: `location`、`order`、`label`、`command`、`args`（省略できる。任意の JSON の値）を持つオブジェクトのリスト。`location` は `menu/file`、`menu/view`、`menu/help`、`context/viewport`、`context/structure_tree`、`context/representation`、`context/file` のどれか。`order` は 32 ビットに収まる整数で、項目はこの順（小さい順）に並ぶ（組み込みの項目は 100 刻み）。`command` は、`commands` のどれかでなければならない。`args` は、`command/execute` で返される。

どこかが誤っていれば、そのプラグインは失敗になり、項目は何も出ません。メニュー項目とコマンドは、あとから変えられません。答えが受け入れられると、YUI は通知 `initialized` を送ります。答えたあとは、プラグイン API（下を参照）を使い始めてかまいません。それまでは、`initialize` 以外の YUI からの要求は届きません。

## command/execute（YUI からプラグインへ）

利用者が、あなたのメニュー項目を選んだときに送られる要求です。`params` は、`command`、`target`、`args`。`target` は右クリックした対象で、メニューバーの項目のときは null です。`kind` を持つオブジェクトです。

| `kind` | ほかの鍵 |
|--------|------------|
| `atom` | `atom_id`（原子の番号） |
| `tree_node` | `key`（構造ツリーのノードの鍵） |
| `representation` | `index`（表示の一覧の行の番号） |
| `file` | `path`（プロジェクトツリーのファイル） |

後の版で、鍵が増えることがあります。同じ `id` の応答で答えてください。`result` は任意の JSON の値です（YUI は、今は使いません）。`error` を返すと、そのコマンドだけが失敗になります。`message` はステータスバーに出て `plugin.log` に書かれ、プラグインは動き続けます。YUI は、前の要求に答える前に、新しい要求を送ることがあります。それぞれに `id` で、順不同で答えてください。

## log/message（プラグインから YUI へ）

`plugin.log` に 1 行足す通知です。`params` は `{"message": "..."}` で、`<name>: <message>` の形で書かれます。

## API を呼ぶ

プラグイン API は、YUI が答えるメソッドの集まりです。プログラムが動いている間はいつでも、要求として送ってかまいません（`resident` は、コマンドの外でもよい）。答えは `id` で読みます。この YUI が答えるメソッドの一覧は、`initialize` の `api.methods` にあり、文書 [openrpc.json](openrpc.json)（OpenRPC）が記述しています。要求 `rpc.discover` は、この文書を返します。YUI は、あなたの要求に、届いた順に 1 つずつ答えます。`structure/get` と `selection/get` には更新ループで答えるので、答えは、答えた時点で利用者が見ているものと一致します。答えは読んでください。読まれるのを待つ答えが 64 個を超えると、YUI は、あなたが読むまで要求を読むのを待ちます。64 個のメッセージが待っていて渡せないコマンドは、失敗（「busy」）になります。待っている間に、YUI がほかのメッセージ（たとえば `command/execute`）を送ることがあります。読み続けてください。

| メソッド | 答え |
|--------|--------|
| `rpc.discover` | この YUI が答える API の OpenRPC 文書。 |
| `structure/get` | 今表示している構造（有効なモデル。軌跡があれば、今のフレームの座標）。構造を読み込んでいなければ `null`。読み込んでいれば `{"path": ..., "atomCount": ..., "bondCount": ...}` で、`path` は下の構造の形式のファイル。 |
| `selection/get` | `{"atoms": [...]}`: 有効なモデルの、選択している原子の id を昇順に並べたもの（選択がなければ空）。id は構造のファイルのものと同じ。 |

どれも `params` を取りません。YUI の知らないメソッドには `-32601`、`params` を取らないメソッドに `params` を付けると `-32602`、YUI の中の失敗（たとえば、ファイルが書けない）には `-32603` で答えます。メソッドは、API の minor の版で増えます。minor の版が、メソッドを削ったり変えたりすることはありません（それは major です）。

### 構造のファイル

`structure/get` は、あなたのためにファイルを書きます。長さを前に付けない、1 つの [msgpack](https://msgpack.org) の連想配列です。プロトコルを直接話す場合は読み取り処理が必要ですが、Python ランナーはパッケージなしで自動的に読みます。データは列の形です。大きな構造（約 58,000 原子）を小さく保ち、そのまま配列（たとえば `numpy`）にできます。

- `format`: `"yui.structure"`。`format_version`: `1`。鍵を足すだけなら版はそのまま、鍵を削るか意味を変えるときは版を上げます。知らない鍵は無視してください。
- `model`: 有効なモデルの名前。なければ nil。
- `atoms`: 同じ長さの配列を並べた連想配列で、1 原子に 1 要素: `id`（符号なし整数）、`name`（たとえば `CA`）、`element`（元素記号）、`x`、`y`、`z`（浮動小数点数。単位はオングストローム）、`residue_name`、`residue_index`（整数）、`chain`。
- `bonds`: 配列を並べた連想配列: `a` と `b`（原子の id）、`order`（浮動小数点数）。

YUI は、あなたのプロセスのための一時フォルダーにファイルを書き、読み戻しません。ファイルはすぐに読んでください。コマンドの実行中に頼んだファイル（別のスレッドが別の目的で頼んだものも）は、あなたの応答が届いて、ほかに実行中のコマンドがなくなったときに消えます。実行中のコマンドがないときに頼んだファイルは、同じように頼んだ新しいファイルが 8 個できるか、プロセスが止まったときに消えます。コマンドの中では、`command/execute` に答える前に読み終えてください。読み終えたファイルは消してかまいませんが、そのフォルダーには書かないでください。

## 終了

YUI は、終わるとき（`on_demand` では、答えのたびにも）、あなたのプログラムの標準入力を閉じます。入力の終わり（データが返らない読み取り）を読んだら、プログラムを終えてください。YUI は、少し（約 0.5 秒）待ってから、まだ動いていればプロセスを止めます。プラグインが失敗したときも、YUI はプロセスを止めます。

あなたのプログラムが終わると、YUI は、既に書かれたものを読んでから、約 1 秒以内に通信が終わったものとして扱います。あなたのプログラムが起動した別のプロセスが、標準出力を持ち続けていても同じです。そのプロセスが、代わりに答えることはできません。YUI は、そのプロセスを止めません。

## on_demand の方式

`mode: on_demand` では、コマンドが呼ばれるまで、プロセスは動きません。その前にメニューが要るので、メニュー項目は `plugin.yaml`（`menu_items`。項目のないコマンドは `commands`）に書きます。決まりは、`initialize` の `capabilities` と同じです。

```yaml
name: say-once
version: 0.1.0
api_version: 1
mode: on_demand
command: [./run]
menu_items:
  - {location: menu/view, order: 500, label: "Say once", command: plugin.say-once.say, args: {greeting: hi}}
```

呼ぶたびに、YUI はプログラムを起動し、`initialize`、`initialized`、1 つの `command/execute` を送り、あなたの要求に答え、`command/execute` への応答が届いたら標準入力を閉じます。`resident` のために書いたプログラムが、そのまま動きます。

- YUI は、`initialize` の答えの `name` と `apiVersion` を検査し、`capabilities` は無視します。
- 呼び出しごとに新しいプロセスです。別の呼び出しが動いている間も同じです。前の呼び出しの状態は残りません。
- `initialize` の 5 秒の制限は、呼び出しごとにかかります。`command/execute` に時間制限はありません。
- どの失敗（プログラムが起動しない、`initialize` の失敗、`error` の応答、プロセスの終了、通信の切断）も、その呼び出しだけの失敗で、プラグインは無効になりません。答える前にプロセスが終わったときは、標準エラーの最後の行を理由に添えます。
- `structure/get` のファイルは応答が届いたときに、フォルダーはプロセスが終わったときに消えます。

`command` の `{input}` と `{output}` でファイルを渡す以前の `mode: oneshot` は、リリースしておらず、受け付けません。

## 例

`examples/protocol/raw-python/plugin.py` は、プロトコルを直接話す、`resident` のプラグインの完全な例です（Python の標準ライブラリだけで動きます）。要点は次のとおりです。

```python
def send(message):
    message["jsonrpc"] = "2.0"
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()

def receive():
    line = sys.stdin.readline()
    return json.loads(line) if line else None   # None: YUI が標準入力を閉じた

while (message := receive()) is not None:
    method, request_id = message.get("method"), message.get("id")
    if method == "initialize":
        send({"id": request_id, "result": {"name": NAME, "version": "0.1.0", "apiVersion": "1.0",
                                           "capabilities": {"commands": [...], "menuItems": [...]}}})
    elif method == "command/execute":
        send({"id": request_id, "result": message["params"].get("args")})
```

フォルダー `examples/protocol/raw-python/` を `<config>/yui/plugins/raw-python/` にコピーして有効にし、YUI を再起動して、View → Echo (raw protocol) を選んでください。`plugin.log` に 1 行出ます。

## 互換性

版は 2 つあり、別々です。`protocolVersion`（`initialize` の中）はメッセージの規則の版で、既存のプラグインを壊す形で規則が変わるときだけ変わります。プラグイン API の版（`api.version`、`api_version`、`apiVersion`）は `major.minor` です。メソッドを削る、または意味を変えるときに major が上がり、メソッドやキーを足すときに minor が増えます。メッセージにキーを足す、`target` に新しいキーを足すことは、どちらの版も変えないので、知らないキーは無視してください。
