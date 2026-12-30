# Writing a YUI plugin

> [!NOTE]
> [Japanese version (日本語版)](plugin-authoring.ja.md) is also available.

A YUI plugin adds commands and menu items to the native desktop app. A plugin is usually a Python package written against the public `app` object described below. The design is in [architecture.md](../../architecture.md) §6.4.

> [!WARNING]
> A plugin runs with the same rights as any Python script you run. It is not sandboxed. Enable only plugins you trust.

## How a plugin runs

YUI runs each enabled plugin in its own process (when YUI starts, or for each command; see `mode` below) and talks to it over the standard input and output of that process. A plugin that crashes or hangs cannot stop YUI.

- A plugin with an `__init__.py` and no `command` in its `plugin.yaml` is a Python package. YUI runs it with a runner that it ships, using the Python named by `plugins.python` in `settings.yaml` (a path or a command name), or `python3` on the `PATH` (`python` on Windows) when that is not set. Python 3.8 or later is needed.
- Nothing else has to be installed: the runner speaks JSON with the standard library only. Packages installed in the chosen Python (for example `numpy`) can be imported by the plugin.
- What the plugin prints, and anything else it writes to the standard output or the standard error, goes to `plugin.log`.
- A plugin with a `command` in its `plugin.yaml` is run as it is, so it can be written in any language. The protocol it must speak is described in [plugin-protocol.md](plugin-protocol.md).

```yaml
plugins:
  enabled: [hello-yui]
  python: /usr/bin/python3      # optional; without it, python3 on the PATH is used
```

## Folder layout

Each plugin is one folder under the plugins folder of your configuration folder:

```text
<config>/yui/plugins/<name>/
    plugin.yaml
    __init__.py
    (other modules of the package)
```

`<config>` is your per-user configuration folder (on Linux `~/.config`, on macOS `~/Library/Application Support`, on Windows `%APPDATA%`). The example plugin in `examples/plugins/hello-yui/` shows the smallest working plugin.

## plugin.yaml

| Key | Required | Meaning |
|-----|----------|---------|
| `name` | yes | Must equal the folder name. Letters, digits, `_` and `-`; starts with a letter; at most 64 characters. Also the plugin's namespace. |
| `version` | yes | A version string, for example `0.1.0`. |
| `api_version` | yes | The lowest version of the plugin API that the plugin needs, as `major.minor` (`1` means `1.0`; write a minor number in quotes, as in `"1.2"`). The app must offer the same major number and at least that minor number (currently `1.0`). |
| `description` | no | One line shown in the plugin list. |
| `author` | no | Shown in the plugin list. |
| `command` | no | The program and its arguments, as a list (no shell). Leave it out for a Python package. |
| `mode` | no | `resident` (the default): one process that runs while YUI runs. `on_demand`: a new process for each command call (see "The on_demand mode"). |
| `menu_items` | no | on_demand only: the menu items, as a list of `{location, order, label, command, args}` (`args` is optional). |
| `commands` | no | on_demand only: ids of commands that have no menu item. An `on_demand` plugin needs at least one menu item or command. |

A plugin whose `plugin.yaml` does not fit is not loaded; the reason is shown in the plugin list and in `plugin.log`.

## Enabling a plugin

A plugin is not run until you enable it. Either open View → Plugins..., or list its name in `settings.yaml`:

```yaml
plugins:
  enabled: [hello-yui]
```

Changes apply the next time YUI starts. This includes enabling or disabling a plugin in View → Plugins...: restart YUI afterwards, or the plugin's menu items do not appear.

## The app object

`register(app)` is called once in each process: at startup, or for each call in the `on_demand` mode. The `app` object has these methods.

### `app.log(message)`

Appends `<name>: <message>` to `plugin.log` in the plugins folder.

### `app.add_command(id, func)`

Registers a command. `id` must start with `plugin.<name>.`, so a plugin cannot replace a built-in command or another plugin's command. `func(ctx, args)` is called in the plugin's own process when the command runs. `func` must be callable.

### `app.add_menu_item(location, order, label, command, args=None)`

Adds a menu item that runs a command you registered with `add_command`.

- `location`: one of `menu/file`, `menu/view`, `menu/help`, `context/viewport` (right-click on the 3D view), `context/structure_tree`, `context/representation`, `context/file`.
- `order`: an integer. Items are sorted by `order` (smaller first). Built-in items use multiples of 100; for example `150` puts an item between two built-in items.
- `label`: the text of the item.
- `command`: the `id` of a command your plugin added.
- `args`: optional. A value that can be written as JSON (a dictionary, list, string, number, boolean or `None`). It is passed to the command as `args`.

Plugin items are always enabled and never checked.

### Reading the app

`app.api_info()` returns a copy of `{"api": ..., "app": ...}` from `initialize`, and `app.has(method)` checks `api.methods`. Both can be used in `register`.

Inside a command, `app.structure()` returns `None` if no structure is loaded, otherwise a `Structure` with `model` (string or `None`), `atoms` and `bonds` (dictionaries of lists). Atom columns are `id`, `name`, `element`, `x`, `y`, `z`, `residue_name`, `residue_index`, `chain`; bond columns are `a`, `b`, `order`. `app.selection()` returns a list of selected atom IDs, empty if none are selected. See [the structure format](plugin-protocol.md#the-structure-file).

The runner reads the file automatically. API errors raise `app.YuiError`, an `Exception` with `code` and `message`; unreadable or invalid structure files use code `-32603`. These two request methods work only on the command execution thread while the command is running; elsewhere (including `register`, module import, other threads and after return) they raise `RuntimeError` without sending a request. They work the same in `resident` and `on_demand`. The runner does not require `numpy`; plugins can convert the lists themselves. See `examples/plugins/selection-info/`.

If the connection to YUI closes while a command is using the API, `app.structure()` and `app.selection()` raise an exception that is not an `Exception`, and so does the `app.log()` call that first finds the connection closed; later `app.log()` calls write to standard error and return. Do not swallow the exception with a bare `except:` or `except BaseException:`.

How long the process has left depends on what stops it:

- When YUI quits, and after each answer in the `on_demand` mode, YUI closes the standard input, waits about half a second, and then stops the process. A `finally` block, an `atexit` handler or a running thread has no more than that.
- The runner also has its own safety net for a process that nothing else stops, for example after YUI has crashed: once `app.structure()`, `app.selection()` or `app.log()` has found the connection closed, the runner forcibly terminates the process about two seconds later if it is still running (the exception was swallowed, or cleanup takes too long). A plugin that makes none of these calls does not start this timer, so a loop without them keeps running after a crash.

Output that has not been flushed is lost when the process is stopped by force.

## The ctx argument

`func(ctx, args)` receives two arguments:

- `args`: the `args` you gave to `add_menu_item`, or `{}`.
- `ctx.target`: what the user right-clicked, or `None` when the command comes from a menu bar item.

`ctx.target` is a dictionary with a `kind` key:

| `kind` | Other keys |
|--------|------------|
| `atom` | `atom_id` (the atom number) |
| `tree_node` | `key` (the node key in the structure tree) |
| `representation` | `index` (the row index in the representation list) |
| `file` | `path` (the file in the project tree) |

Later versions may add more keys to `ctx`. Do not rely on `ctx` having only these keys.

## Starting other programs

YUI stops only the plugin process itself, not the programs that the plugin starts. Stop them in the plugin, for example with `subprocess.run(..., timeout=...)`, or by killing and waiting for them in a `finally` block. When the process is stopped by force, no cleanup code runs, and a program that is still running then is left behind. In a Python package the standard input is empty (the null device), also for a program that you start without `stdin`: to send it data, pass `input=` or `stdin=`.

## The on_demand mode

With `mode: on_demand`, no process runs until a command is called. YUI starts a new process for each call and stops it when the command has answered. Use it for a command that is run rarely, or that should not keep memory. No process runs when the menus are built, so the menu items are written in `plugin.yaml`:

```yaml
name: say-once
version: 0.1.0
api_version: 1
mode: on_demand
menu_items:
  - {location: menu/view, order: 500, label: "Say once", command: plugin.say-once.say, args: {greeting: hi}}
```

The example plugin `examples/plugins/hello-on-demand/` shows it: each call writes its process id to `plugin.log`, and the id differs every time.

- The code is the same as for `resident`: write `register(app)` and `func(ctx, args)`. `register` is called in every new process. YUI takes the menu items and commands only from `plugin.yaml`, so items added with `app.add_menu_item` do not appear.
- Nothing is kept from an earlier call: module variables start afresh. Write what must last to a file.
- A call made while another one runs gets its own process, so two calls may run at the same time.
- Starting Python and importing packages happens on every call, and must finish within five seconds. The command itself has no time limit.
- A failed call, for any reason, never disables the plugin. The reason is shown in the status bar and written to `plugin.log`.
- After the answer, the process has about half a second to end by itself; then YUI stops it. Do not leave work running in a thread.

A program with its own `command` works the same way; it speaks the protocol described in [plugin-protocol.md](plugin-protocol.md).

## Failures and plugin.log

Every load and every failure is written to `plugin.log` in the plugins folder. Click **Open plugin.log** in View → Plugins... to watch `plugin.log` in the Log Viewer (it is not opened automatically when a failure happens). The reasons are also shown in the status bar and in the plugin list. A failure never stops YUI. For an `on_demand` plugin, only a wrong `plugin.yaml` or an unsupported `api_version` keeps it from being loaded; every other failure below fails only that call. For a `resident` plugin:

- A wrong `plugin.yaml`, or an unsupported `api_version`, means the plugin is not loaded.
- An exception in `register` means the plugin is not loaded. Nothing it added is kept.
- An exception in a command fails only that command: the reason is shown in the status bar and written to `plugin.log`, and the plugin keeps running. If the plugin process ends or cannot be reached, the plugin is disabled for the rest of the session: its menu items disappear and its commands refuse to run.
- If the plugin process cannot start (for example, Python is not found; set `plugins.python`) or ends before it answers the start-up request, the plugin is not loaded, and the last line it wrote to the standard error is the reason.
- `register` must finish, and the plugin must answer YUI's first request, within five seconds at startup; otherwise the plugin fails.
- A command has no time limit. A command that never returns keeps that plugin busy until YUI quits; other plugins are not affected.
- YUI stops every plugin process when it quits, also one that is running a command: it closes the standard input, waits about half a second, and then stops the process.

## api_version

`api_version` is the lowest version of the plugin API that the plugin needs, written `major.minor`. Put it in quotes when it has a minor number (`"1.10"`): YAML reads an unquoted `1.10` as the number `1.1`, so YUI refuses it. The major number changes only when a change breaks existing plugins, for example when a method is removed or changes its meaning; the minor number grows when methods or keys are added. A plugin that needs `M.m` runs with an app that offers `M.m'` where `m <= m'`, and is not started otherwise (the reason names both versions). The first released API is `1.0`. The API is described in [openrpc.json](openrpc.json).

## Example

`examples/plugins/hello-yui/__init__.py`:

```python
def register(app):
    def say_hello(ctx, args):
        greeting = args.get("greeting", "hello")
        if ctx.target is None:
            app.log(f"{greeting} from the View menu")
        else:
            app.log(f"{greeting} about {ctx.target}")

    app.add_command("plugin.hello-yui.say", say_hello)
    app.add_menu_item(
        "menu/view", 500, "Say hello", "plugin.hello-yui.say", {"greeting": "hello"}
    )
```

Copy the folder to `<config>/yui/plugins/hello-yui/`, enable it, restart YUI, and choose View → Say hello. A line appears in `plugin.log`.

## Not yet available

- Installing plugins with `pip` or entry points. Plugins are folders for now.
- Enabled or checked state computed by Python for a menu item.
