"""A plugin that speaks the YUI plugin protocol directly, without the runner that YUI ships.

It needs nothing but the Python standard library: the messages are JSON-RPC 2.0, one JSON object per line.
See docs/plugins/plugin-protocol.md. To try it, copy this folder to <config>/yui/plugins/raw-python/ and
enable "raw-python".
"""

import json
import sys

NAME = "raw-python"

# YUI writes UTF-8 and expects UTF-8, whatever the locale is.
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")


def send(message):
    """One message: a JSON object on one line. The standard output is for the protocol only."""
    message["jsonrpc"] = "2.0"
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def receive():
    """The next message, or None when YUI has closed the standard input (time to end)."""
    line = sys.stdin.readline()
    return json.loads(line) if line else None


def log(text):
    send({"method": "log/message", "params": {"message": text}})


while True:
    message = receive()
    if message is None:
        break
    method, request_id = message.get("method"), message.get("id")

    if method == "initialize":
        # Say who you are, which API version you need, and what you offer. Answer within five seconds.
        api = message["params"]["api"]
        log(f"YUI offers API {api['version']} with {len(api['methods'])} methods")
        send({"id": request_id, "result": {
            "name": NAME,
            "version": "0.1.0",
            "apiVersion": "1.0",
            "capabilities": {
                "commands": [f"plugin.{NAME}.echo"],
                "menuItems": [{
                    "location": "menu/view",
                    "order": 700,
                    "label": "Echo (raw protocol)",
                    "command": f"plugin.{NAME}.echo",
                    "args": {"greeting": "hi"},
                }],
            },
        }})

    elif method == "command/execute":
        # Answer every command with a response that has the same id, until YUI closes the standard input.
        params = message["params"]
        log(f"echo {params.get('args')!r} for {params.get('target')!r}")
        send({"id": request_id, "result": params.get("args")})

    elif request_id is not None and method is not None:
        send({"id": request_id, "error": {"code": -32601, "message": f"method not found: {method}"}})
    # Anything else (the notification "initialized", responses) needs no answer.
