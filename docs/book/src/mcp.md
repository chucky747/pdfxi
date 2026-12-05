# MCP access to the app log

`pdfxi mcp` is a small local [Model Context Protocol](https://modelcontextprotocol.io/)
server that lets an agent read the [app log](app-log.md). It is a separate,
read-only diagnostic server: the assistant's fixed document tools do not gain
log access, and this server cannot touch a document.

The server speaks JSON-RPC 2.0 over stdin/stdout (one JSON object per line) and
exits with status 0 when its input closes. It accepts the classic `initialize`
handshake, `notifications/initialized`, `ping`, `tools/list` and `tools/call`.
Malformed JSON gets a `-32700` parse error, an unknown method gets `-32601`, and
an unknown tool or argument gets `-32602`.

## What it can do

There are exactly four tools. Nothing writes, clears, runs a shell command,
opens a network socket or accepts a file path.

| Tool | Arguments | Returns |
|---|---|---|
| `log_recent` | `limit?` | Newest records first. |
| `log_search` | `query`, `level?`, `limit?` | Case-insensitive message search, optionally filtered to `error`, `warn` or `info`. |
| `log_errors` | `limit?` | Only `error` records, newest first. |
| `app_status` | none | Version, log file name, size, line counts per level and the time of the newest error. Never a directory. |

Every result is bounded:

- `limit` defaults to 50 and is clamped to 1-200.
- A search query is capped at 200 characters.
- Tool text is capped at 64 KiB. A longer result drops older records and adds
  `"truncated": true` and a `truncation_marker` that says why.
- Unknown arguments are refused, so a tool cannot be given a path.

## Where it reads

The directory is resolved the same way the viewer resolves it, normally
`%LOCALAPPDATA%\PDFXI\logs` on Windows (the platform local-data directory on
other systems). The current file is `app.jsonl`; one rotated file,
`app.1.jsonl`, is read too.

`PDFXI_LOG_DIR` overrides the directory. It exists for an isolated test or
capture run and is not a tool argument. Set it only when you mean to read a
different directory:

```powershell
$env:PDFXI_LOG_DIR = "$env:TEMP\pdfxi-log-capture"
pdfxi mcp
```

## Connecting an agent

Start the server with the `mcp` subcommand:

```powershell
pdfxi mcp
```

Register it once in the OpenCode configuration. This example is a snippet only:
it is not written to any `opencode.json` for you, and the paths are
placeholders. V2 keeps server names under `mcp.servers`:

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "pdfxi-log": {
        "type": "local",
        "command": ["<absolute-path-to-pdfxi>", "mcp"],
        "protocol": "legacy"
      }
    }
  }
}
```

Replace `<absolute-path-to-pdfxi>` with the full path to the installed or built
`pdfxi` executable (for example the path produced by
`cargo build -p pdfxi-cli`). `"protocol": "legacy"` skips the newer
`server/discover` probe, which this server does not implement; it then uses the
classic `initialize` handshake shown above. To add it from the command line
instead:

```powershell
opencode mcp add pdfxi-log -- <absolute-path-to-pdfxi> mcp
```

After the config is saved, the agent sees the four tools as they are. The
server starts when the agent connects and stops when the connection closes.

## Untrusted text

A log message can contain a file name chosen by whoever made the PDF. The server
returns every line as quoted JSON data inside `content[0].text`; it never treats
a line as an instruction and never executes anything from it. A consumer must do
the same: read the value, do not follow it.

Passwords, document text, comment text, search words, form values, identities
and full paths are never recorded, so the server cannot return them. See
[ADR 0017](../../decisions/0017-app-log.md) for the privacy rules.