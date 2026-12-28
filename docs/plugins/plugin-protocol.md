# The YUI plugin protocol

> [!NOTE]
> [Japanese version (日本語版)](plugin-protocol.ja.md) is also available.

This page is for writing a plugin in a language other than Python, or a Python plugin that does not use the runner that YUI ships. A plugin that is a Python package (`register(app)`, see [plugin-authoring.md](plugin-authoring.md)) does not need it. The design is in [architecture.md](../../architecture.md) §6.4; the methods that YUI answers are described in [openrpc.json](openrpc.json).

> [!WARNING]
> A plugin runs with the same rights as any program you run. It is not sandboxed. Enable only plugins you trust.

## Overview

YUI starts your program as a child process and talks to it over the standard input and the standard output of that process, in [JSON-RPC 2.0](https://www.jsonrpc.org/specification), one message per line. This is the form that LSP and MCP use. You need a JSON library for your language (most languages have one) and nothing else.

There are two modes, chosen by `mode` in `plugin.yaml`. The messages and the plugin API are the same for both:

- `resident` (the default): your program starts when YUI starts and keeps running. It tells YUI what it offers when YUI sends `initialize`, and answers the commands YUI sends. It may also ask YUI for data (the plugin API).
- `on_demand`: your program is started anew for each command call and stopped after its answer. See "The on_demand mode" for the few differences.

## Starting the process

In `plugin.yaml`, give the program and its arguments as a list in `command` (no shell is used):

```yaml
name: raw-python
version: 0.1.0
api_version: 1
command: [python3, plugin.py]
```

- The working directory is the plugin folder. A program name without a directory (`python3`) is searched in the `PATH`; a relative path with a directory (`bin/run`) is taken from the plugin folder.
- The standard output is for the protocol only. Do not print anything else there.
- Whatever you write to the standard error is appended to `plugin.log` in the plugins folder, one line at a time, as `<name>: <line>`. Use it for debug output. When your program ends before it has answered `initialize`, the last line is shown as the reason.
- Within five seconds of the start you must answer the request `initialize` (see below). Otherwise the plugin (in the `on_demand` mode, that call) fails.

## Messages

A message is one JSON object on one line: UTF-8 JSON ended by a newline. JSON writes a newline inside a string as `\n`, so a message never contains a raw newline. A message may be at most 16 MiB; send big data as a file path instead. Empty lines are ignored. Batches (a JSON array of messages) are not supported.

Every message has `"jsonrpc": "2.0"` and is one of three kinds. Both sides send all three:

- A **request** has `id` (a number or a string that you choose, never null), `method` and, if it has any, `params` (an object or an array). The other side answers it.
- A **response** has the `id` of the request and either `result` or `error`, never both. An `error` is an object with `code` (an integer), `message` (a string) and optionally `data`.
- A **notification** has `method` and `params` but no `id` at all. It gets no answer. A message with `"id": null` and a `method` is not a notification but an invalid request.

Each side chooses its own request ids. Method names use `/` between their parts (`command/execute`). Unknown keys are ignored.

The error codes are those of JSON-RPC: `-32700` parse error, `-32600` invalid request, `-32601` method not found, `-32602` invalid params, `-32603` internal error. The range `-32000` to `-32099` is for errors that the answering side defines. Use it for your own errors (for example, `-32000` for a command that fails). YUI defines none in its answers now; one that it defines later will be listed in [openrpc.json](openrpc.json).

A line that is not JSON, or not a JSON-RPC 2.0 message, is a protocol error: YUI answers with an error (`id` null, code `-32700` or `-32600`), writes it to `plugin.log` and stops reading from the plugin. The plugin then fails: at once if it has not answered `initialize` yet, otherwise at its next command. In the `on_demand` mode, that call fails. A request that YUI does not know gets the error `-32601`; do the same for requests you do not know.

## initialize (YUI to plugin)

The first message. It is a request; answer it within five seconds. Its `params`:

| Key | Meaning |
|-----|---------|
| `protocolVersion` | The version of these message rules, an integer, now `1`. If you do not support it, answer with an error and exit. |
| `app` | `name` and `version` of YUI. |
| `api` | `version`, the version of the plugin API that this YUI offers (`"1.0"`), and `methods`, the names of the API methods that this YUI answers (see "Calling the API"). |
| `plugin` | `name`, the name that YUI knows the plugin by (the folder name). |

The `result` you answer with:

- `name`: a string. It must equal `name` in `plugin.yaml`, which is the folder name.
- `version`: a string.
- `apiVersion`: the lowest version of the plugin API that you need, as `"major.minor"` (`"1.0"`; the integer `1` also means `1.0`). The major number must be the same as YUI's and the minor number not larger, or the plugin is not loaded and the reason names both versions. YUI checks `api_version` in `plugin.yaml` in the same way before it starts your program. In `plugin.yaml`, write a minor number in quotes (`"1.10"`): YAML reads an unquoted `1.10` as the number `1.1`, so YUI refuses it.
- `capabilities`: what you offer.
  - `commands`: a list of command ids (strings). Each id must start with `plugin.<name>.`.
  - `menuItems`: a list of objects with `location`, `order`, `label`, `command` and `args` (optional; any JSON value). `location` is one of `menu/file`, `menu/view`, `menu/help`, `context/viewport`, `context/structure_tree`, `context/representation`, `context/file`. `order` is an integer that fits in 32 bits; items are sorted by it (smaller first; built-in items use multiples of 100). `command` must be one of your `commands`. `args` is given back to you in `command/execute`.

If anything is wrong, the plugin fails and none of its items appear. The menu items and commands cannot change afterwards. When the answer is accepted, YUI sends the notification `initialized`. You may start to use the plugin API (see below) after the answer; no request from YUI other than `initialize` arrives before that.

## command/execute (YUI to plugin)

A request, sent when the user chooses one of your menu items. Its `params`: `command`, `target` and `args`. `target` is what was right-clicked, or null when the item is in a menu bar. It is an object with a `kind`:

| `kind` | Other keys |
|--------|------------|
| `atom` | `atom_id` (the atom number) |
| `tree_node` | `key` (the node key in the structure tree) |
| `representation` | `index` (the row index in the representation list) |
| `file` | `path` (the file in the project tree) |

Later versions may add more keys. Answer with a response that has the same `id`. Its `result` is any JSON value (YUI does not use it yet); an `error` makes this command fail: the `message` is shown in the status bar and written to `plugin.log`, and the plugin keeps running. YUI may send a new request before you have answered the last one; answer each by its `id`, in any order.

## log/message (plugin to YUI)

A notification that adds a line to `plugin.log`. Its `params` is `{"message": "..."}`; the line is written as `<name>: <message>`.

## Calling the API

The plugin API is the set of methods that YUI answers. Send them as requests whenever your program runs (a `resident` plugin may do so outside a command, too) and read the response by its `id`. The list that your YUI answers is in `api.methods` of `initialize`, and the document [openrpc.json](openrpc.json) (OpenRPC) describes them; the request `rpc.discover` returns that document. YUI answers your requests one at a time, in the order they arrive. It answers `structure/get` and `selection/get` from its update loop, so the answer shows what the user sees at the moment it is answered. Read the answers: when more than 64 of them wait for you, YUI stops reading your requests until you do, and a command that YUI cannot pass on because 64 messages wait for you fails ("busy"). While you wait, YUI may send you other messages (for example a `command/execute`): keep reading.

| Method | Answer |
|--------|--------|
| `rpc.discover` | The OpenRPC document of the API that this YUI answers. |
| `structure/get` | The structure that is shown now (the active model; with a trajectory, the coordinates of the current frame): `null` when no structure is loaded, otherwise `{"path": ..., "atomCount": ..., "bondCount": ...}`, where `path` is a file in the structure format below. |
| `selection/get` | `{"atoms": [...]}`: the ids of the selected atoms of the active model, in ascending order (empty when nothing is selected). The ids are those of the structure file. |

None of them takes `params`. A method that YUI does not know gets `-32601`; `params` where none are expected get `-32602`; a failure inside YUI (for example, the file cannot be written) gets `-32603`. Methods are added in minor versions of the API; a minor version never removes or changes a method (that is a major version).

### The structure file

`structure/get` writes a file for you. It is one [msgpack](https://msgpack.org) map (no length in front). A raw protocol client needs a reader; the Python runner reads it automatically without requiring a package. The data is in columns, which keeps a big structure (about 58,000 atoms) small and turns directly into arrays (for example `numpy`):

- `format`: `"yui.structure"`, and `format_version`: `1`. Adding a key keeps the version; removing a key or changing its meaning raises it. Ignore keys that you do not know.
- `model`: the name of the active model, or nil.
- `atoms`: a map of arrays of the same length, one entry per atom: `id` (unsigned integer), `name` (for example `CA`), `element` (symbol), `x`, `y`, `z` (floats, in ångström), `residue_name`, `residue_index` (integer) and `chain`.
- `bonds`: a map of arrays: `a` and `b` (atom ids) and `order` (float).

YUI writes the file in a temporary folder that belongs to your process and never reads it back. Read it at once: a file that you ask for while a command runs (also from another thread, for another purpose) is deleted when your response arrives and no other command is running; a file that you ask for when no command runs is deleted when you have asked for eight newer ones in that way, or when the process stops. In a command, read the file before you answer `command/execute`. You may delete a file after you have read it; do not write in that folder.

## Stopping

When YUI quits, and in the `on_demand` mode also after each answer, it closes the standard input of your program. End your program when you read the end of the input (a read that returns no data). YUI waits a short time (about half a second) and then stops the process if it is still running. YUI also stops the process when the plugin fails.

When your program ends, YUI reads what it had already written and then treats the connection as ended, within about a second, even if another process that your program started still holds the standard output. Such a process cannot answer in place of your program, and YUI does not stop it.

## The on_demand mode

With `mode: on_demand`, no process runs until a command is called. The menu must exist before that, so the menu items are written in `plugin.yaml` (`menu_items`, and `commands` for commands that have no item). They follow the rules of `capabilities` in `initialize`:

```yaml
name: say-once
version: 0.1.0
api_version: 1
mode: on_demand
command: [./run]
menu_items:
  - {location: menu/view, order: 500, label: "Say once", command: plugin.say-once.say, args: {greeting: hi}}
```

For each call YUI starts your program and sends `initialize`, `initialized` and one `command/execute`, answers your requests, and closes the standard input when your response to `command/execute` has arrived. A program written for `resident` works unchanged:

- YUI checks `name` and `apiVersion` in your answer to `initialize` and ignores `capabilities`.
- Every call has a new process, also while another call runs. Nothing is kept from an earlier call.
- The five seconds for `initialize` apply to every call. `command/execute` has no time limit.
- Any failure (the program does not start, `initialize` fails, an `error` answer, the process ends, the connection breaks) fails only that call; the plugin is not disabled. When the process ends before it answers, the last line of the standard error is part of the reason.
- The files of `structure/get` are deleted when your response arrives, and the folder when the process has ended.

The earlier `mode: oneshot`, which passed files through `{input}` and `{output}` in `command`, was never released and is refused.

## Example

`examples/protocol/raw-python/plugin.py` is a complete `resident` plugin that speaks the protocol directly (it needs nothing but the Python standard library). The core of it:

```python
def send(message):
    message["jsonrpc"] = "2.0"
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()

def receive():
    line = sys.stdin.readline()
    return json.loads(line) if line else None   # None: YUI closed the standard input

while (message := receive()) is not None:
    method, request_id = message.get("method"), message.get("id")
    if method == "initialize":
        send({"id": request_id, "result": {"name": NAME, "version": "0.1.0", "apiVersion": "1.0",
                                           "capabilities": {"commands": [...], "menuItems": [...]}}})
    elif method == "command/execute":
        send({"id": request_id, "result": message["params"].get("args")})
```

Copy the folder `examples/protocol/raw-python/` to `<config>/yui/plugins/raw-python/`, enable it, restart YUI, and choose View → Echo (raw protocol). A line appears in `plugin.log`.

## Compatibility

Two versions are separate. `protocolVersion` (in `initialize`) is the version of the message rules; it changes only when they change in a way that breaks existing plugins. The plugin API version (`api.version`, `api_version`, `apiVersion`) is `major.minor`: the major number changes when a method is removed or changes its meaning, and the minor number grows when methods or keys are added. Adding a key to a message or a new key in `target` changes neither, so ignore keys that you do not know.
