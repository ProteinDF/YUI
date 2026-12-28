"""YUI plugin runner (architecture.md section 6.4).

YUI starts this file as a child process, with the Python chosen for plugins:

    python -X utf8 -c <this file> <plugin folder> <plugin name> <plugin version>

It talks to YUI over its standard input and output in JSON-RPC 2.0, one message per line (UTF-8 JSON, ended by a
newline). YUI sends the request `initialize` first; the runner then imports the plugin package
(`<folder>/__init__.py`), calls `register(app)`, and answers with the plugin's name, version, the lowest API version
it needs (`apiVersion`) and its `capabilities` (`commands`, `menuItems`). YUI then sends the notification
`initialized`, and later the request `command/execute` (`command`, `target`, `args`). The runner sends the
notification `log/message` (`message`) for `app.log`. Commands can read the structure and selection through the API.

The plugin author's API provides `register(app)`, `app.log(message)`, `app.add_command(id, func)`,
`app.add_menu_item(location, order, label, command, args=None)`, `func(ctx, args)` with `ctx.target`,
and the read-only methods `app.api_info()`, `app.has()`, `app.structure()` and `app.selection()`.

The runner does not know the plugin's lifetime (`mode` in `plugin.yaml`). For `resident` it runs while YUI runs; for
`on_demand` YUI starts it for each command, sends `initialize` and one `command/execute`, and closes the standard input
after the answer. YUI then ignores the `capabilities` in the answer to `initialize`.

The messages need only the standard library (`json`). A msgpack reader is kept for the structure data files (a plugin's
`msgpack` package is used when it is installed; otherwise the small built-in one is used).

The real standard output is kept for the protocol only. `print()` and anything else the plugin
writes to the standard output goes to the standard error, which YUI writes to `plugin.log`.
"""

import _thread
import importlib.util
import json
import os
import signal
import struct
import sys
import time
import traceback
from collections import deque

# The version of the message rules (`protocolVersion` of `initialize`).
PROTOCOL_VERSION = 1
# The lowest API version that the plugins of this runner need.
API_VERSION = "1.0"
MAX_MESSAGE_BYTES = 16 * 1024 * 1024

# JSON-RPC 2.0 error codes.
PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
INTERNAL_ERROR = -32603
# The plugin's own failure (an exception in `register` or in a command).
PLUGIN_ERROR = -32000


# ---------------------------------------------------------------------------
# A small msgpack reader (maps, arrays, str, bytes, integers, floats, booleans, nil).
# ---------------------------------------------------------------------------

def _take(data, pos, n):
    if pos + n > len(data):
        raise ValueError("msgpack data ended early")
    return data[pos:pos + n], pos + n


def _length(data, pos, fmt):
    size = struct.calcsize(fmt)
    raw, pos = _take(data, pos, size)
    return struct.unpack(fmt, raw)[0], pos


_FIXED = {
    0xCA: ">f", 0xCB: ">d",
    0xCC: ">B", 0xCD: ">H", 0xCE: ">I", 0xCF: ">Q",
    0xD0: ">b", 0xD1: ">h", 0xD2: ">i", 0xD3: ">q",
}
_BIN = {0xC4: ">B", 0xC5: ">H", 0xC6: ">I"}
_STR = {0xD9: ">B", 0xDA: ">H", 0xDB: ">I"}
_ARRAY = {0xDC: ">H", 0xDD: ">I"}
_MAP = {0xDE: ">H", 0xDF: ">I"}


def _unpack_array(data, pos, n):
    items = []
    for _ in range(n):
        item, pos = _unpack_from(data, pos)
        items.append(item)
    return items, pos


def _unpack_map(data, pos, n):
    result = {}
    for _ in range(n):
        key, pos = _unpack_from(data, pos)
        value, pos = _unpack_from(data, pos)
        result[key] = value
    return result, pos


def _unpack_from(data, pos):
    raw, pos = _take(data, pos, 1)
    b = raw[0]
    if b <= 0x7F:
        return b, pos
    if b >= 0xE0:
        return b - 256, pos
    if 0x80 <= b <= 0x8F:
        return _unpack_map(data, pos, b & 0x0F)
    if 0x90 <= b <= 0x9F:
        return _unpack_array(data, pos, b & 0x0F)
    if 0xA0 <= b <= 0xBF:
        raw, pos = _take(data, pos, b & 0x1F)
        return bytes(raw).decode("utf-8"), pos
    if b == 0xC0:
        return None, pos
    if b == 0xC2:
        return False, pos
    if b == 0xC3:
        return True, pos
    if b in _FIXED:
        fmt = _FIXED[b]
        raw, pos = _take(data, pos, struct.calcsize(fmt))
        return struct.unpack(fmt, raw)[0], pos
    if b in _BIN:
        n, pos = _length(data, pos, _BIN[b])
        raw, pos = _take(data, pos, n)
        return bytes(raw), pos
    if b in _STR:
        n, pos = _length(data, pos, _STR[b])
        raw, pos = _take(data, pos, n)
        return bytes(raw).decode("utf-8"), pos
    if b in _ARRAY:
        n, pos = _length(data, pos, _ARRAY[b])
        return _unpack_array(data, pos, n)
    if b in _MAP:
        n, pos = _length(data, pos, _MAP[b])
        return _unpack_map(data, pos, n)
    raise ValueError("unsupported msgpack type 0x%02x" % b)


def _builtin_unpackb(data):
    value, pos = _unpack_from(data, 0)
    if pos != len(data):
        raise ValueError("extra bytes after a msgpack value")
    return value


def _choose_unpackb():
    """The reader of the `msgpack` package when it is installed, otherwise the built-in one."""
    try:
        import msgpack
    except ImportError:
        return _builtin_unpackb
    return lambda data: msgpack.unpackb(data, raw=False)


# ---------------------------------------------------------------------------
# The protocol: JSON-RPC 2.0, one JSON object per line.
# ---------------------------------------------------------------------------

# What YUI's JSON reader takes: it refuses deeper nesting (128) and numbers that do not fit in a float.
MAX_DEPTH = 100
MAX_NUMBER = 10 ** 308
# Longer log lines and error messages are cut, so that they always fit in a message.
MAX_TEXT = 256 * 1024


class _Stop(BaseException):
    def __init__(self, status, message=""):
        self.status = status
        self.message = message


class YuiError(Exception):
    def __init__(self, code, message):
        self.code = code
        self.message = message
        super().__init__("%s: %s" % (code, message))


class Structure:
    def __init__(self, model, atoms, bonds):
        self.model = model
        self.atoms = atoms
        self.bonds = bonds


def _check(value, depth=0):
    """ValueError when the value is JSON that YUI cannot read."""
    if depth > MAX_DEPTH:
        raise ValueError("the value is nested too deeply")
    if isinstance(value, dict):
        for item in value.values():
            _check(item, depth + 1)
    elif isinstance(value, (list, tuple)):
        for item in value:
            _check(item, depth + 1)
    elif isinstance(value, int) and abs(value) > MAX_NUMBER:
        raise ValueError("the integer is too large")


def _without_surrogates(text):
    """`text` with each lone surrogate (for example from a file name that is not UTF-8) replaced by U+FFFD."""
    try:
        text.encode("utf-8")
        return text
    except UnicodeEncodeError:
        return text.encode("utf-16-le", "surrogatepass").decode("utf-16-le", "replace")


def _shorten(text):
    return text if len(text) <= MAX_TEXT else text[:MAX_TEXT] + "... (cut)"


class _Channel:
    def __init__(self, stream_in, stream_out):
        self._in = stream_in
        self._out = stream_out
        self.pending = deque()
        self.stopped = None

    def stop(self, status, message=""):
        self.stopped = (status, message)
        _thread.start_new_thread(_force_exit, (status,))
        raise _Stop(status, message)

    def send(self, message):
        """Write one message. ValueError, TypeError or RecursionError, with nothing written, when YUI could not read it."""
        if self.stopped is not None:
            raise _Stop(*self.stopped)
        message = dict(message)
        message["jsonrpc"] = "2.0"
        _check(message)
        # `allow_nan=False` refuses NaN and infinity, which JSON cannot hold.
        line = _without_surrogates(json.dumps(message, ensure_ascii=False, allow_nan=False)) + "\n"
        if len(line.encode("utf-8")) > MAX_MESSAGE_BYTES:
            raise ValueError("the message is larger than %d bytes" % MAX_MESSAGE_BYTES)
        try:
            self._out.write(line)
            self._out.flush()
        except (OSError, ValueError) as e:
            self.stop(1, "cannot write to YUI: %s" % e)

    def notify(self, method, params):
        self.send({"method": method, "params": params})

    def respond(self, request_id, result):
        self.send({"id": request_id, "result": result})

    def fail(self, request_id, code, message):
        self.send({"id": request_id, "error": {"code": code, "message": _shorten(message)}})

    def receive(self):
        """The next message (a dict), or None when YUI closed the standard input."""
        if self.stopped is not None:
            raise _Stop(*self.stopped)
        if self.pending:
            return self.pending.popleft()
        return self.read()

    def read(self):
        if self.stopped is not None:
            raise _Stop(*self.stopped)
        while True:
            try:
                line = self._in.readline(MAX_MESSAGE_BYTES + 1)
            except (OSError, UnicodeError) as e:
                self.stop(1, "cannot read from YUI: %s" % e)
            if line == "":
                return None
            if len(line) > MAX_MESSAGE_BYTES:
                raise ValueError("a message is too large")
            line = line.strip()
            if not line:
                continue
            try:
                message = json.loads(line)
            except ValueError as e:
                raise ValueError("not JSON (%s)" % (e,))
            if not isinstance(message, dict) or message.get("jsonrpc") != "2.0":
                raise ValueError("not a JSON-RPC 2.0 message")
            return message


# ---------------------------------------------------------------------------
# The plugin side.
# ---------------------------------------------------------------------------

def _force_exit(status):
    time.sleep(2)
    os._exit(status)


class _App:
    YuiError = YuiError

    def __init__(self, channel):
        self._channel = channel
        self.commands = {}
        self.items = []
        self._info = {"api": None, "app": None}
        self._command_thread = None
        self._next_id = 0

    def api_info(self):
        return json.loads(json.dumps(self._info))

    def has(self, method):
        api = self._info["api"]
        return isinstance(api, dict) and method in api.get("methods", [])

    def _request(self, method):
        if self._command_thread != _thread.get_ident():
            raise RuntimeError(
                "Call app.structure() and app.selection() only inside a command function, "
                "from the thread executing that command"
            )
        channel = self._channel
        if channel.stopped is not None:
            raise _Stop(*channel.stopped)
        self._next_id += 1
        request_id = self._next_id
        channel.send({"id": request_id, "method": method})
        while True:
            try:
                message = channel.read()
            except (ValueError, RecursionError) as e:
                channel.stop(1, "protocol error: %s" % e)
            if message is None:
                channel.stop(0)
            if "method" in message:
                channel.pending.append(message)
                continue
            response_id = message.get("id")
            if response_id != request_id and not (response_id is None and "error" in message):
                continue
            if "error" in message:
                error = message["error"]
                if not isinstance(error, dict) or not isinstance(error.get("code"), int) or not isinstance(error.get("message"), str):
                    channel.stop(1, "protocol error: invalid error response")
                raise YuiError(error["code"], error["message"])
            if "result" not in message:
                channel.stop(1, "protocol error: invalid response")
            return message["result"]

    def structure(self):
        result = self._request("structure/get")
        if result is None:
            return None
        try:
            path = result["path"]
            with open(path, "rb") as source:
                data = _choose_unpackb()(source.read())
            if not isinstance(data, dict) or data.get("format") != "yui.structure":
                raise ValueError("invalid structure format")
            if type(data.get("format_version")) is not int or data["format_version"] != 1:
                raise ValueError("unsupported structure format_version")
            model, atoms, bonds = data["model"], data["atoms"], data["bonds"]
            if not isinstance(atoms, dict) or not isinstance(bonds, dict):
                raise ValueError("invalid structure columns")
            return Structure(model, atoms, bonds)
        except Exception as e:
            raise YuiError(INTERNAL_ERROR, "cannot read structure: %s: %s" % (type(e).__name__, e))

    def selection(self):
        result = self._request("selection/get")
        if not isinstance(result, dict) or not isinstance(result.get("atoms"), list):
            raise YuiError(INTERNAL_ERROR, "invalid selection result")
        return result["atoms"]

    def log(self, message):
        if self._channel.stopped is not None:
            try:
                sys.stderr.write(str(message) + "\n")
            except (OSError, ValueError):
                pass
            return
        self._channel.notify("log/message", {"message": _shorten(str(message))})

    def add_command(self, command_id, func):
        if not callable(func):
            raise TypeError("add_command needs a function")
        self.commands[str(command_id)] = func

    def add_menu_item(self, location, order, label, command, args=None):
        self.items.append({
            "location": str(location),
            "order": int(order),
            "label": str(label),
            "command": str(command),
            "args": {} if args is None else args,
        })


class _Context:
    def __init__(self, target):
        self.target = target


def _load(folder, name):
    module_name = "yui_plugin_" + name.replace("-", "_")
    spec = importlib.util.spec_from_file_location(
        module_name,
        os.path.join(folder, "__init__.py"),
        submodule_search_locations=[folder],
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = module
    spec.loader.exec_module(module)
    return module


def _execute(app, channel, request):
    """Answer the request `command/execute`."""
    request_id = request.get("id")
    params = request.get("params")
    if not isinstance(params, dict) or not isinstance(params.get("command"), str):
        channel.fail(request_id, INVALID_PARAMS, "command/execute needs a 'command'")
        return
    command = params["command"]
    func = app.commands.get(command)
    if func is None:
        channel.fail(request_id, PLUGIN_ERROR, "unknown command '%s'" % (command,))
        return
    args = params.get("args")
    try:
        app._command_thread = _thread.get_ident()
        try:
            value = func(_Context(params.get("target")), {} if args is None else args)
        finally:
            app._command_thread = None
    except Exception as e:
        traceback.print_exc()
        channel.fail(request_id, PLUGIN_ERROR, "%s: %s" % (type(e).__name__, e))
        return
    try:
        channel.respond(request_id, value)
    except (TypeError, OverflowError, ValueError, RecursionError) as e:
        # The command returned something that JSON or a message cannot hold.
        channel.fail(request_id, INTERNAL_ERROR,
                     "the result cannot be sent (%s: %s)" % (type(e).__name__, e))


def _initialize(app, channel, request, folder, name, version):
    """Answer the request `initialize`: import the package, call `register(app)`, and say what the plugin offers.

    Returns False when the plugin cannot be used (the process then ends)."""
    request_id = request.get("id")
    params = request.get("params")
    wanted = params.get("protocolVersion") if isinstance(params, dict) else None
    if wanted != PROTOCOL_VERSION:
        channel.fail(request_id, INVALID_PARAMS,
                     "protocolVersion %r is not supported (this runner speaks %d)" % (wanted, PROTOCOL_VERSION))
        return False
    app._info = json.loads(json.dumps({"api": params.get("api"), "app": params.get("app")}))
    try:
        module = _load(folder, name)
        module.register(app)
        channel.respond(request_id, {
            "name": name,
            "version": version,
            "apiVersion": API_VERSION,
            "capabilities": {"commands": list(app.commands), "menuItems": app.items},
        })
    except Exception as e:
        traceback.print_exc()
        reason = "%s: %s" % (type(e).__name__, e)
        sys.stderr.write("register failed: %s\n" % (reason,))
        channel.fail(request_id, PLUGIN_ERROR, reason)
        return False
    return True


def main(argv):
    if len(argv) < 4:
        sys.stderr.write("usage: runner <plugin folder> <plugin name> <plugin version>\n")
        return 2
    folder, name, version = argv[1], argv[2], argv[3]

    # Ctrl+C in the terminal that runs YUI must not end the plugin; YUI ends it by closing the standard input.
    try:
        signal.signal(signal.SIGINT, signal.SIG_IGN)
    except (ValueError, OSError):
        pass

    # Keep the real standard input and output for the protocol only.
    stream_out = os.fdopen(os.dup(1), "w", encoding="utf-8", newline="\n")
    stream_in = os.fdopen(os.dup(0), "r", encoding="utf-8")
    # A child process inherits fd 0, so point it at the null device: a child that reads its standard input must not take
    # the messages of YUI. On Windows the copies of standard streams made by `os.dup` are inheritable, so turn that off
    # for both: a child must not read or write the messages through them.
    os.set_inheritable(stream_in.fileno(), False)
    os.set_inheritable(stream_out.fileno(), False)
    devnull = os.open(os.devnull, os.O_RDONLY)
    os.dup2(devnull, 0)
    os.close(devnull)
    os.dup2(2, 1)
    sys.stdout = sys.stderr
    try:
        sys.stderr.reconfigure(line_buffering=True)
    except Exception:
        pass
    sys.stdin = open(os.devnull, "r")

    channel = _Channel(stream_in, stream_out)
    app = _App(channel)
    initialized = False
    while True:
        try:
            message = channel.receive()
        except Exception as e:
            sys.stderr.write("protocol error: %s: %s\n" % (type(e).__name__, e))
            return 1
        if message is None:
            return 0
        method = message.get("method")
        if method is None:
            continue  # an unsolicited response
        if "id" not in message:
            continue  # a notification (`initialized`): nothing to do
        if message["id"] is None:
            channel.fail(None, INVALID_REQUEST, "the 'id' of a request must not be null")
            continue
        if method == "initialize" and not initialized:
            if not _initialize(app, channel, message, folder, name, version):
                return 2
            initialized = True
        elif method == "command/execute" and initialized:
            _execute(app, channel, message)
        else:
            channel.fail(message["id"], METHOD_NOT_FOUND, "method not found: '%s'" % (method,))


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv))
    except _Stop as e:
        if e.message:
            try:
                sys.stderr.write(e.message + "\n")
            except (OSError, ValueError):
                pass
        sys.exit(e.status)
