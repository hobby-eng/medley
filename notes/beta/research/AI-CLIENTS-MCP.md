# AI assistants and local models that can use Medley's MCP server

Research date: 2026-12-12. Every fact below was checked on that date against the linked official
page, repository file or package registry. **gap** marks something that could not be confirmed;
**third-party** marks a fact found only in non-official sources. Nothing was installed, downloaded
or built. Scope: which assistants a Medley user can connect to an MCP server that Medley runs on
the same computer, how, with which account, and whether images returned by a tool reach the model;
local Qwen models for offline use; the `rmcp` crate and the current MCP specification.

## 1. Summary

| Assistant                                                                           | Local server                              | Transports it offers                                                          | MCP config (Linux; macOS; Windows)                                                                                                                                                                 | Account needed                                                                                                                   | Tool images reach the model                             | Elicitation                                     |
| ----------------------------------------------------------------------------------- | ----------------------------------------- | ----------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- | ----------------------------------------------- |
| Claude Desktop                                                                      | Yes, config file or `.mcpb` extension     | stdio for local servers (remote connectors are called from Anthropic's cloud) | `~/.config/Claude/claude_desktop_config.json`; `~/Library/Application Support/Claude/claude_desktop_config.json`; `%APPDATA%\Claude\claude_desktop_config.json`                                    | claude.ai account; extensions "available to all users". Linux app is beta (Ubuntu 22.04+, Debian 12+)                            | Yes (same-turn delivery fixed in Aug 2026)              | No (open feature request)                       |
| Claude Code (CLI, IDE, Desktop "Code" tab)                                          | Yes                                       | stdio, Streamable HTTP, WebSocket; SSE deprecated                             | `~/.claude.json` (user, local scope), `.mcp.json` (project); same file under the home folder on all three                                                                                          | Pro, Max, Ultra, Team, Enterprise or Console; Bedrock, Vertex, Foundry; or an Anthropic-compatible local endpoint such as Ollama | Yes, inline, original also saved                        | Yes, form and URL                               |
| OpenAI Codex (CLI, IDE extension, ChatGPT desktop app)                              | Yes                                       | stdio, Streamable HTTP                                                        | `~/.codex/config.toml` (or `$CODEX_HOME`); Windows `%USERPROFILE%\.codex\config.toml`; project `.codex/config.toml`                                                                                | ChatGPT Free, Go, Plus, Pro, Business, Edu, Enterprise, or an API key; local models through Ollama                               | Yes, unless the result also carries `structuredContent` | Yes (form and URL, via the app-server protocol) |
| Gemini CLI                                                                          | Yes                                       | stdio, SSE, Streamable HTTP                                                   | `~/.gemini/settings.json`, `.gemini/settings.json`; system file `/etc/gemini-cli/settings.json`, `/Library/Application Support/GeminiCli/settings.json`, `C:\ProgramData\gemini-cli\settings.json` | Since 2026-06-18 only Gemini Code Assist Standard/Enterprise, Code Assist for GitHub, legacy paid API or Vertex keys             | Yes                                                     | gap                                             |
| Antigravity CLI and App (Google's successor for free and Google AI Pro/Ultra users) | Yes                                       | stdio, Streamable HTTP (no SSE)                                               | `~/.gemini/config/mcp_config.json`; workspace `.agents/mcp_config.json`                                                                                                                            | Free tier, Google AI Pro/Ultra, Gemini Enterprise                                                                                | gap                                                     | gap                                             |
| Gemini app (web, mobile)                                                            | No: Google's servers call a URL you enter | Remote URL only                                                               | Connected Apps settings at gemini.google.com                                                                                                                                                       | Personal Google account, 18+, in the US, English, History on                                                                     | gap                                                     | gap                                             |
| Kimi Code CLI and Kimi Code Desktop                                                 | Yes                                       | stdio, HTTP, SSE                                                              | `~/.kimi-code/mcp.json` (Windows `C:\Users\<name>\.kimi-code\mcp.json`); project `.kimi-code/mcp.json`                                                                                             | Kimi membership Plus or higher, or a Kimi Platform API key; other providers, including OpenAI-compatible local servers           | Yes, when the model accepts images                      | gap                                             |
| Kimi app (kimi.com)                                                                 | gap                                       |                                                                               |                                                                                                                                                                                                    |                                                                                                                                  |                                                         |                                                 |
| Qwen Code                                                                           | Yes                                       | stdio, Streamable HTTP (`httpUrl`), SSE                                       | `~/.qwen/settings.json`, `.qwen/settings.json`; system file `/etc/qwen-code/settings.json`, `/Library/Application Support/QwenCode/settings.json`, `C:\ProgramData\qwen-code\settings.json`        | Qwen account with a Plus or Pro subscription, QwenCloud or Alibaba ModelStudio keys, or a local OpenAI-compatible server         | Yes                                                     | Handler present in the source; not in user docs |
| Qwen app (chat.qwen.ai, Qwen desktop)                                               | gap (third-party reports only)            |                                                                               |                                                                                                                                                                                                    |                                                                                                                                  |                                                         |                                                 |

What follows from this for Medley:

- Every assistant that can start a local server speaks **stdio**. One stdio entry point (for
  example `medley mcp`, which talks to the running Medley instance) covers Claude Desktop, Claude
  Code, Codex, Gemini CLI, Antigravity, Kimi Code, Qwen Code and most local-model apps in §3. A
  Streamable HTTP endpoint on `127.0.0.1` is needed only for Open WebUI (native MCP is Streamable
  HTTP only) and for the browser side of llama.cpp's chat.
- Assistants that live only on the web (claude.ai custom connectors, ChatGPT web plugins, the
  Gemini app) reach MCP servers from the vendor's cloud, so they cannot see a server on the user's
  computer without a public tunnel. They are out of scope.
- Elicitation is not available everywhere (Claude Desktop chat lacks it; Gemini CLI, Antigravity
  and Kimi Code do not document it), and some clients run tools without asking (Goose by default).
  Confirmation of changes therefore has to happen in Medley's own window, as already planned.
- Offline: Qwen3.5-9B or Qwen3-VL-8B (about 6–7 GB at 4-bit) fit a 16 GB laptop and see images;
  Qwen3.5-35B-A3B or Qwen3.6-35B-A3B (22–23 GB) need about 32 GB of RAM and run without a GPU.
- `rmcp` 3.13.0 (Apache-2.0, Tier 1 official SDK) implements MCP 2026-07-28 and stays compatible with
  2025-11-25; it supports stdio, Streamable HTTP, tool annotations and elicitation.

## 2. Assistants in detail

### Claude Desktop (Anthropic)

- Local servers are listed under `mcpServers` in `claude_desktop_config.json` with `command`,
  `args` and `env`, then the app is restarted. Paths are in the table above; logs are in
  `~/.config/Claude/logs`, `~/Library/Logs/Claude` and `%APPDATA%\Claude\logs`
  ([MCP: connect local servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)).
  Anthropic's own help article gives `%LOCALAPPDATA%\Claude\logs` for Windows
  ([support article](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop)),
  so one of the two Windows log paths is out of date.
- Every tool call asks the user for approval before it runs (same MCP guide).
- The other way in is a desktop extension: a `.mcpb` bundle (MCP Bundles) installed by drag and
  drop under Settings > Desktop app > Extensions. The manifest allows `"type": "binary"` servers
  and `compatibility.platforms` `darwin`, `win32`, `linux`; the MCPB README speaks of "Claude for
  macOS and Windows" ([mcpb README](https://github.com/modelcontextprotocol/mcpb),
  [MANIFEST.md](https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md)). Whether the
  Linux beta installs extensions: **gap** (the support article does mention the Linux keychain for
  "sensitive" fields).
- Plans: "Desktop extensions are available to all users on Claude Desktop"
  ([connectors article](https://support.claude.com/en/articles/11176164-use-connectors-to-extend-claude-s-capabilities)).
  The claude.com page on custom connectors adds only that an extension installs "when you're
  signed in to claude.ai". Custom connectors by URL "connect to your MCP server from
  Anthropic's cloud, not from your local device" (same article), so they cannot reach a local
  Medley.
- Linux: the desktop app is in beta for Debian-based systems only (Ubuntu 22.04+, Debian 12+,
  x86_64 or arm64); Fedora and RHEL are not supported yet
  ([Claude Desktop on Linux](https://code.claude.com/docs/en/desktop-linux)).
- Images: an Anthropic collaborator wrote on 2026-10-18 that images in MCP tool results had reached
  the model only on the following turn and that this was fixed in early August 2026
  ([claude-ai-mcp #643](https://github.com/anthropics/claude-ai-mcp/issues/643)).
- Elicitation: the request to support it in claude.ai and Desktop is still open
  ([claude-ai-mcp #153](https://github.com/anthropics/claude-ai-mcp/issues/153), opened 2026-04-06).
- Local model: Ollama can point Claude Desktop at local models on macOS; "Windows support coming
  soon" ([Ollama: Claude Desktop](https://docs.ollama.com/integrations/claude-desktop)). Whether a
  claude.ai sign-in is still required in that mode: **gap**.

### Claude Code (Anthropic)

- Add a local server with `claude mcp add --transport stdio <name> -- <command> [args]`; `--scope
  user` makes it global. Transports: stdio, `http` (Streamable HTTP), `ws`; SSE is deprecated
  ([Claude Code MCP](https://code.claude.com/docs/en/mcp)). `claude mcp add-from-claude-desktop`
  imports Desktop servers, on macOS and WSL only.
- Output limits: a warning above 10,000 tokens; the default maximum is 25,000 tokens
  (`MAX_MCP_OUTPUT_TOKENS`). Text results over 50,000 characters are saved to a file, and image
  results also count against `MAX_MCP_OUTPUT_TOKENS`.
- Images: PNG, JPEG, GIF and WebP results are shown to Claude inline, possibly scaled down; since
  v2.1.283 the original bytes are also saved to a file whose path Claude receives.
- Annotations: `readOnlyHint` tools run in parallel with other read-only calls; `readOnlyHint` or
  `idempotentHint` lets Claude Code repeat a call after an HTTP reconnect. A tool with
  `_meta["anthropic/requiresUserInteraction"]: true` prompts on every call, even in auto and bypass
  modes, and in non-interactive runs the call is denied.
- Elicitation: form mode and URL mode dialogs. Claude Code declares both modes for stdio, `http`
  and `ws` servers in the user's own configuration (v2.1.287+) and on connections using protocol
  revision 2026-07-28.
- Account: "Pro, Max, Ultra, Team, Enterprise, or Console account"; the free plan does not include
  Claude Code. Bedrock, Google's Agent Platform and Microsoft Foundry also work. Runs on macOS 13+,
  Windows 10 1809+, Ubuntu 20.04+, Debian 10+, Alpine 3.19+
  ([setup](https://code.claude.com/docs/en/setup)).
- Local model: `ollama launch claude`, or `ANTHROPIC_BASE_URL=http://localhost:11434`,
  `ANTHROPIC_AUTH_TOKEN=ollama`, `ANTHROPIC_API_KEY=""`
  ([Ollama: Claude Code](https://docs.ollama.com/integrations/claude-code)).

### OpenAI Codex (CLI, IDE extension, ChatGPT desktop app)

- The Codex docs moved to learn.chatgpt.com (`developers.openai.com/codex/mcp` redirects there). The
  Codex desktop app is now Codex mode inside the ChatGPT desktop app, available for macOS and
  Windows and as a Linux preview for Ubuntu 24.04/26.04, Debian 13 and Fedora 43/44
  ([desktop app](https://learn.chatgpt.com/docs/app),
  [Linux](https://learn.chatgpt.com/docs/linux/linux-app)).
- "The ChatGPT desktop app, Codex CLI, and IDE extension share this configuration"
  ([Codex MCP](https://learn.chatgpt.com/docs/extend/mcp?surface=cli)). Servers go in
  `[mcp_servers.<name>]` with `command`, `args`, `env`, `cwd` (stdio) or `url` plus
  `bearer_token_env_var` or `http_headers` (Streamable HTTP). `codex mcp add <name> -- <command>`
  writes the same entry; the desktop app has Settings > MCP servers.
- Useful keys: `startup_timeout_sec` (default 10), `tool_timeout_sec` (default 60),
  `enabled_tools`, `disabled_tools`, `default_tools_approval_mode` (`auto`, `prompt`, `writes`,
  `approve`; "The `writes` mode prompts for tools that aren't marked read-only") and
  `tools.<tool>.output_token_limit`. Codex uses the server's `instructions` field; the docs ask to
  keep its first 512 characters self-contained.
- Paths: `CODEX_HOME` defaults to `~/.codex`
  ([environment variables](https://learn.chatgpt.com/docs/config-file/environment-variables));
  on Windows the home is `%USERPROFILE%\.codex`
  ([Windows app](https://learn.chatgpt.com/docs/windows/windows-app)).
- Images: in `codex-rs/protocol/src/models.rs` on `main`, `as_function_call_output_payload`
  turns MCP image content into `InputImage` items, **but if the result has a non-null
  `structuredContent`, only that JSON is sent to the model as text** and the images are dropped
  ([source](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/models.rs)).
- Elicitation: the app-server protocol forwards `mcpServer/elicitation/request` in form or URL mode,
  and `approval_policy` has a granular `mcp_elicitations` switch
  ([full docs export](https://learn.chatgpt.com/docs/llms-full.txt)).
- Account: Codex is included in ChatGPT Free, Go, Plus, Pro, Business, Edu and Enterprise; Free and
  Go list "GPT-6 Luna at Standard speed in the desktop app, subject to rollout"
  ([pricing](https://learn.chatgpt.com/docs/pricing)). An API key is the usage-billed alternative
  ([auth](https://learn.chatgpt.com/docs/auth)).
- Local model: `ollama launch codex` for the CLI; Ollama 0.34.0+ also adds local models to Codex mode
  in the ChatGPT desktop app ([Ollama: Codex](https://docs.ollama.com/integrations/codex),
  [Ollama: ChatGPT](https://docs.ollama.com/integrations/chatgpt)).

### Google: Gemini CLI, Antigravity, Gemini app

- **Gemini CLI** is now aimed at enterprise users. Its README says free individual access and
  Google AI Pro/Ultra "moved to Antigravity CLI on June 18, 2026"; Gemini CLI remains for Gemini Code
  Assist Standard/Enterprise, Code Assist for GitHub and legacy paid API or Vertex keys
  ([README](https://github.com/google-gemini/gemini-cli)). Licence Apache-2.0.
- Gemini CLI's MCP support: `mcpServers` in `settings.json` with `command`/`args`/`env`/`cwd`
  (stdio), `url` (SSE) or `httpUrl` (Streamable HTTP), `includeTools`/`excludeTools`, and `trust`,
  which "bypasses all tool call confirmations for this server". Tool results may contain text,
  image, audio and resources; images go to the model as separate inline-data parts. MCP prompts
  become slash commands ([MCP doc](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md),
  [configuration](https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md)).
  A code search found no MCP elicitation handler: **gap**.
- **Antigravity** (App, CLI `agy`, IDE and IDE extensions on macOS, Windows and Linux) supports
  local stdio servers and remote Streamable HTTP servers (`serverUrl` or `url`); "The legacy
  HTTP+SSE transport and the `httpUrl` and `sseUrl` fields aren't supported". Servers live in
  `~/.gemini/config/mcp_config.json` or `<workspace>/.agents/mcp_config.json`; `agy mcp add` and
  `/mcp` manage them. Unconfigured MCP tools run in Ask mode, and rules such as `mcp(server/*)`
  allow them ([Antigravity MCP](https://antigravity.google/docs/mcp)). The migration guide moves
  Gemini CLI `mcpServers` into `mcp_config.json`
  ([migration](https://antigravity.google/docs/cli/gcli-migration)). Plans: free tier, Google AI Pro
  and Ultra, Gemini Enterprise ([llms.txt](https://antigravity.google/llms.txt)). Images in tool
  results and elicitation: **gap**. The docs write the path only as `~/.gemini`, with no Windows form: **gap**.
- **Gemini app**: a custom MCP server is added by URL in the Gemini web app; conditions are a
  personal Google account, age 18+, being in the US, English, and History on
  ([help](https://support.google.com/gemini/answer/17209137)). The page does not say whether a local
  address works; Google's developer-mode page speaks of a deployed HTTPS endpoint
  ([dev mode](https://developers.google.com/connected-apps/mcp/dev-mode)). Not usable for Medley.

### Moonshot: Kimi Code, Kimi app

- The Python **Kimi CLI** is archived. Its replacement is **Kimi Code CLI** (`kimi`, MIT licence),
  with a **Kimi Code Desktop** app from the same repository
  ([kimi-cli](https://github.com/MoonshotAI/kimi-cli), [kimi-code](https://github.com/MoonshotAI/kimi-code)).
- MCP: stdio (entries with `command`), HTTP (entries with `url`), legacy SSE (`transport: "sse"`).
  User file `~/.kimi-code/mcp.json` (or `$KIMI_CODE_HOME/mcp.json`), project file
  `.kimi-code/mcp.json`, which runs only in trusted workspaces; `/mcp-config` edits servers in the
  TUI. One stdio message may be at most 32 MiB. MCP calls that match no permission rule ask for
  approval; rules go in `[[permission.rules]]` in `config.toml`
  ([Kimi Code MCP](https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/customization/mcp.md),
  [data locations](https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/configuration/data-locations.md)).
- Tool results: text and structured data go to the model; image, audio and video originals are
  kept in session storage, and images are sent to providers that accept them (same MCP page).
  MCP elicitation: **gap** (the repository implements elicitation only for its ACP editor
  protocol).
- The desktop app reads the same `mcp.json`; its docs cover macOS and Windows, Linux: **gap**
  ([desktop settings](https://www.kimi.com/code/docs/en/kimi-code-desktop/settings-and-extensions.html)).
- Account: `/login` offers Kimi Code OAuth or a Kimi Platform API key
  ([getting started](https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/guides/getting-started.md)).
  Kimi Code quota comes with membership "Plus and above" (legacy "Andante and above"); Go has no
  coding quota ([benefits](https://www.kimi.com/en/help/kimi-code/benefits)). Other providers,
  including any OpenAI-compatible endpoint, are set in `config.toml`
  ([providers](https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/configuration/providers.md)).
- **Kimi app** (kimi.com chat, Kimi desktop): no official statement on custom MCP servers found:
  **gap**. A third-party pull request says the general Kimi desktop app embeds its own Kimi Code
  with a separate config folder (**third-party**).

### Alibaba: Qwen Code, Qwen app

- **Qwen Code** (Apache-2.0, release v0.29.10 on 2026-12-12) reads `mcpServers` from
  `settings.json`: `command`/`args`/`cwd`/`env` for stdio, `httpUrl` for Streamable HTTP, `url` for
  SSE; `qwen mcp add` writes the same entries. User file `~/.qwen/settings.json`, project file
  `.qwen/settings.json`; system paths are in the table
  ([MCP](https://github.com/QwenLM/qwen-code/blob/main/docs/users/features/mcp.md),
  [settings](https://github.com/QwenLM/qwen-code/blob/main/docs/users/configuration/settings.md)).
- `trust: true` skips confirmations only in a trusted workspace; untrusted folders restrict project
  servers. A call is replayed after a dropped connection only for a trusted server whose tool
  declares `idempotentHint: true` or a consistent read-only annotation. Discovery waits 30 s for
  stdio and 5 s for remote servers.
- Images: a result with text and an image reaches the model with the image as a separate
  `inlineData` part ([developer MCP doc](https://github.com/QwenLM/qwen-code/blob/main/docs/developers/tools/mcp-server.md));
  a text-only model can hand image turns to a configured vision model
  ([model providers](https://github.com/QwenLM/qwen-code/blob/main/docs/users/configuration/model-providers.md)).
- Elicitation: `packages/harness/core/src/mcp/elicitation.ts` registers an `elicitation/create`
  handler, including URL mode ([source](https://github.com/QwenLM/qwen-code/blob/main/packages/harness/core/src/mcp/elicitation.ts)).
  The user docs do not describe it.
- Account: Qwen OAuth needs "an active Plus or Pro subscription" from chat.qwen.ai; alternatives
  are QwenCloud (Token Plan or pay-as-you-go key), Alibaba ModelStudio Coding Plan, third-party
  keys, or a local OpenAI-compatible server
  ([auth](https://github.com/QwenLM/qwen-code/blob/main/docs/users/configuration/auth.md)). The docs
  show Ollama at `http://localhost:11434/v1`, vLLM at `:8000/v1` and LM Studio at `:1234/v1`, and
  note that Qwen Code sends tool definitions on every request, so the local server must have tool
  calling enabled.
- **Qwen app**: no official page on custom MCP servers in Qwen Chat or its desktop app was found:
  **gap**. News sites reported MCP support in the Qwen Chat desktop app for macOS and Windows in
  2025 (**third-party**,
  [AlternativeTo](https://alternativeto.net/news/2025/8/qwen-chat-desktop-arrives-on-windows-with-mcp-support/)).

## 3. Offline use with local Qwen models

### Runners

- **Ollama** serves models over an OpenAI-compatible API (`localhost:11434/v1`) and an
  Anthropic-compatible one. Its docs list no MCP client of its own; instead it connects Claude
  Desktop (macOS), Claude Code, Codex CLI, ChatGPT desktop (Codex mode), Goose, VS Code, Zed and
  others to local models ([docs index](https://docs.ollama.com/llms.txt)). It runs on CPU alone:
  `ollama ps` reports `100% CPU` when a model sits wholly in system memory, and the context size is
  set with `num_ctx` ([FAQ](https://docs.ollama.com/faq), [hardware](https://docs.ollama.com/gpu)).
- **LM Studio** has been an MCP host since 0.3.17, for local and remote servers, using Cursor's
  `mcp.json` format in `~/.lmstudio/mcp.json` (Windows `%USERPROFILE%/.lmstudio/mcp.json`). A dialog
  shows each tool call with editable arguments before it runs, with allow-once or allow-always
  ([MCP docs](https://lmstudio.ai/docs/app/mcp), [0.3.17 notes](https://lmstudio.ai/blog/lmstudio-v0.3.17)).
  It warns that servers written for cloud models can overflow a local model's context. Needs AVX2
  on x64; 16 GB RAM recommended; Linux build is an AppImage ([docs index](https://lmstudio.ai/llms.txt)).
  Images returned by an MCP tool are reported not to reach the vision model in the built-in chat
  as of 0.4.25 (**third-party**, [bug #1596](https://github.com/lmstudio-ai/lmstudio-bug-tracker/issues/1596)).
- **llama.cpp `llama-server`** runs on CPU and GPU. `--mcp-servers-config` (experimental, stdio
  only, Cursor format) spawns MCP servers and exposes their tools in its "Llama Chat" web UI; the
  browser chat can also reach network MCP servers itself, and `--ui-mcp-proxy` refuses local
  addresses unless `--ui-mcp-proxy-allow-private-urls` is set
  ([server README](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md)).

### Chat and agent apps that act as MCP clients with a local model

| App                                             | Local model through                                                                                                          | Transports to Medley                                                         | Config                                                                                                                                                                                                | Tool approval                                                                                                           | Tool images to model                                                     |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| Claude Code, Codex, Qwen Code, Kimi Code        | Ollama, LM Studio, vLLM or any OpenAI/Anthropic-compatible server (§2)                                                       | stdio, HTTP                                                                  | §2                                                                                                                                                                                                    | Per client, §2                                                                                                          | Codex and Qwen Code yes; Claude Code with a non-Anthropic model: **gap** |
| Goose (Desktop, CLI)                            | Ollama, LM Studio, Docker Model Runner, Ramalama, others ([providers](https://goose-docs.ai/docs/getting-started/providers)) | stdio, Streamable HTTP                                                       | `~/.config/goose/config.yaml`; Windows `%APPDATA%\Block\goose\config\config.yaml` ([config files](https://goose-docs.ai/docs/guides/config-files))                                                    | "goose operates autonomously by default" ([extensions](https://goose-docs.ai/docs/getting-started/using-extensions))    | **gap**                                                                  |
| Open WebUI                                      | Ollama or OpenAI-compatible servers (not re-checked here)                                                                    | Native: Streamable HTTP only; stdio through the `mcpo` proxy (OpenAPI)       | Admin settings; in Docker use `host.docker.internal`                                                                                                                                                  | Shows elicitation dialogs ([MCP](https://docs.openwebui.com/features/tools/mcp))                                        | **gap**                                                                  |
| Jan                                             | Models downloaded in Jan, or cloud providers                                                                                 | stdio by command (HTTP: **gap**)                                             | Settings > MCP Servers                                                                                                                                                                                | Each call approved with its arguments, or "Allow All MCP Tool Permissions" ([MCP](https://www.jan.ai/docs/desktop/mcp)) | Docs say screenshot tools need an image-capable model; details **gap**   |
| AnythingLLM                                     | Not re-checked in this pass                                                                                                  | stdio, SSE, Streamable HTTP; tools only, no resources, prompts or sampling   | `plugins/anythingllm_mcp_servers.json` in its storage folder ([overview](https://docs.anythingllm.com/mcp-compatibility/overview), [desktop](https://docs.anythingllm.com/mcp-compatibility/desktop)) | **gap**                                                                                                                 | **gap**                                                                  |
| Cherry Studio (AGPL-3.0; Windows, macOS, Linux) | Ollama, LM Studio ([README](https://github.com/CherryHQ/cherry-studio))                                                      | STDIO and `streamableHttp` (**third-party**: issues and docs search results) | Settings > MCP servers                                                                                                                                                                                | **gap**                                                                                                                 | **gap**                                                                  |
| LM Studio, llama.cpp                            | Their own runtime                                                                                                            | see Runners                                                                  | see Runners                                                                                                                                                                                           | LM Studio: dialog                                                                                                       | LM Studio: reported broken; llama.cpp: **gap**                           |

### Qwen models

All models below are open weights under Apache-2.0 and accept text and images (Hugging Face task
`image-text-to-text`; Ollama tags marked "vision tools thinking"). Since Qwen3.5 the main Qwen line
is natively multimodal, so a separate "VL" model is no longer needed; Qwen states that Qwen3.5
outperforms the Qwen3-VL models ([Qwen3.5-9B card](https://huggingface.co/Qwen/Qwen3.5-9B)).
Tool-calling scores are Qwen's own (BFCL-V4 for function calling, TAU2-Bench for multi-turn agent
tasks), taken from the model cards; no independent check was made.

| Model (release)                                             | Parameters                                                | Ollama 4-bit download     | BFCL-V4 / TAU2               | Practical fit (estimate)                                   |
| ----------------------------------------------------------- | --------------------------------------------------------- | ------------------------- | ---------------------------- | ---------------------------------------------------------- |
| Qwen3.5-0.8B (Feb 2026)                                     | 0.9 B                                                     | 1.2–1.3 GB                | 25.3 / 11.6                  | Too weak for tool use                                      |
| Qwen3.5-2B (Feb 2026)                                       | 2.3 B                                                     | 2.7–3.1 GB                | 43.6 / 48.8                  | Simple single calls at best                                |
| Qwen3.5-4B (Feb 2026)                                       | 4.7 B                                                     | 3.3 GB (`q4_K_M`)         | 50.3 / 79.9                  | 8 GB RAM laptop, CPU                                       |
| Qwen3.5-9B (Feb 2026)                                       | 9.7 B                                                     | 6.6 GB (`q4_K_M`)         | 66.1 / 79.1                  | 16 GB RAM laptop, or 8 GB GPU with a short context         |
| Qwen3-VL-8B-Instruct (Oct 2025)                             | 8.8 B                                                     | 6.2 GB                    | not checked                  | 16 GB; older than Qwen3.5                                  |
| Qwen3.5-27B, Qwen3.6-27B (Apr 2026), Qwen3.8-27B (Aug 2026) | about 28 B dense                                          | 17–20 GB, 18–19 GB, 18 GB | Qwen3.5-27B: 68.5 / 79.0     | 32 GB; slow on CPU because all weights work on every token |
| Qwen3.5-35B-A3B, Qwen3.6-35B-A3B (Apr 2026)                 | 36 B total, 3 B active                                    | 22 GB, 23 GB              | Qwen3.5-35B-A3B: 67.3 / 81.2 | 32 GB RAM, workable without a GPU                          |
| Qwen4-35B-A3B (2026-12-03)                                  | 35 B + 3 B active, plus 20 B n-gram embedding and 2 B MTP | 36–37 GB                  | not extracted                | 48 GB+ machines; not a normal laptop                       |

Sources: [Hugging Face Qwen models](https://huggingface.co/Qwen),
[Qwen3.5-2B](https://huggingface.co/Qwen/Qwen3.5-2B), [Qwen3.5-35B-A3B](https://huggingface.co/Qwen/Qwen3.5-35B-A3B),
[Qwen4-35B-A3B](https://huggingface.co/Qwen/Qwen4-35B-A3B), and the Ollama tag lists for
[qwen3.5](https://ollama.com/library/qwen3.5/tags), [qwen3.6](https://ollama.com/library/qwen3.6/tags),
[qwen3.8](https://ollama.com/library/qwen3.8/tags), [qwen3-vl](https://ollama.com/library/qwen3-vl/tags) and
[qwen4](https://ollama.com/library/qwen4/tags). Larger releases (Qwen3.5-122B-A10B at 81 GB,
Qwen3.8-Flash-Next at 180 B under a non-Apache licence) are outside laptop range.

Notes on memory and CPU:

- The sizes are downloads of the weights. Running memory is larger by the context cache, which
  grows with `num_ctx`. Qwen advises at least 128K context to keep the thinking mode working well
  (Qwen3.5 and Qwen3.6 cards), which a 16 GB laptop cannot afford; for Medley's short tool
  exchanges a small context is the practical choice. The "practical fit" column is my estimate,
  not a vendor figure; speeds were not measured (**gap**).
- On CPU alone, the A3B models compute about 3 B parameters per token, so they are far faster than
  the 27 B dense models of similar size on disk, but all 22–23 GB must fit in RAM. Dense 4B and 9B
  models are the choice for 8–16 GB machines.
- Qwen3.5-2B runs in non-thinking mode by default; the larger Qwen3.5 models think by default.
- With vLLM or SGLang the server needs tool calling and a reasoning parser enabled (for example
  `--tool-call-parser qwen3_coder --reasoning-parser qwen3` on the Qwen3.6 card); Ollama and LM
  Studio handle this themselves.

## 4. Other MCP clients worth listing

- **VS Code with GitHub Copilot**: stdio and HTTP servers, workspace `.mcp.json` or the user's
  global Copilot configuration ([VS Code](https://code.visualstudio.com/docs/copilot/customization/mcp-servers),
  [GitHub docs](https://docs.github.com/en/copilot/how-tos/provide-context/use-mcp/extend-copilot-chat-with-mcp)).
- **Cursor**: the MCP page at cursor.com/docs now names the product "Grok Build" (page title
  "SpaceXSI Docs"); it lists stdio, SSE and Streamable HTTP, image results, elicitation and MCP
  Apps ([page](https://cursor.com/docs/context/mcp)).
- **Zed**: supports MCP servers; its docs list elicitation among the features still to be added
  ([Zed MCP](https://zed.dev/docs/ai/mcp)).
- **Windows**: "MCP on Windows" provides an On-device Agent Registry for agent connectors from
  local apps ([Microsoft Learn](https://learn.microsoft.com/en-us/windows/ai/mcp/overview)). Whether
  Medley should register there: not researched.

## 5. The Rust SDK: `rmcp`

- Latest version **3.13.0**, published 2026-12-09; 77 releases since 0.1.0 (2025-03-16); majors
  1.0.0 (2026-03-03), 2.0.0 (2026-06-29) and 3.0.0 (2026-07-28, the same date as the current spec
  revision); MSRV 1.88; about 63.8 million downloads ([crates.io](https://crates.io/crates/rmcp)).
  Breaking changes arrive with each major (a 3.x migration guide exists), so pin the minor version.
- Licence: Apache-2.0 on crates.io. The repository's LICENSE describes the MCP project's move from
  MIT to Apache-2.0, with old contributions whose authors did not consent staying MIT
  ([rust-sdk](https://github.com/modelcontextprotocol/rust-sdk)). Medley (MIT OR Apache-2.0) can
  depend on it; binary releases need to carry the Apache-2.0 notice.
- Maturity: listed as **Tier 1** among the official SDKs, alongside TypeScript, Python, C#, Go and
  Ruby ([SDK list](https://modelcontextprotocol.io/docs/sdk)). The README states it "implements the
  stable MCP `2026-07-28` specification while remaining fully compatible with the `2025-11-25`
  release and earlier versions". Built on tokio.
- Transports (Cargo features): stdio (`transport-io`), child-process client
  (`transport-child-process`), Streamable HTTP server (`transport-streamable-http-server`, a Tower
  service for axum or hyper), Streamable HTTP client (`transport-streamable-http-client-reqwest`,
  plus a Unix-socket variant) and an in-process worker.
- Tool annotations: `ToolAnnotations { title, read_only_hint, destructive_hint, idempotent_hint,
  open_world_hint }`, settable through `#[tool(annotations(...))]`
  ([model/tool.rs](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/src/model/tool.rs),
  [macro](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp-macros/src/tool.rs)).
- Elicitation: feature `elicitation`; a server calls `elicit::<T>()` with a `schemars` type marked
  `elicit_safe!` (form mode) or `elicit_url` (URL mode); clients implement
  `ClientHandler::create_elicitation`. The README also covers multi-round-trip requests,
  subscriptions, tasks, caching and stateless Streamable HTTP.

## 6. MCP specification 2026-07-28 and its security guidance

- The current protocol version is **2026-07-28**
  ([versioning](https://modelcontextprotocol.io/docs/learn/versioning)). Main changes since
  2025-11-25 ([changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog)):
  no `initialize` handshake (each request carries its version and client capabilities in `_meta`),
  a required `server/discover`, no sessions in Streamable HTTP, and server-to-client requests
  (elicitation, sampling, roots) replaced by multi-round-trip requests: the server answers with an
  `InputRequiredResult` and the client retries. Roots, Sampling and Logging are deprecated, and so
  is HTTP+SSE. Of the clients above only Claude Code documents 2026-07-28 support; for the others
  the negotiated version is a **gap**, which is why rmcp's backward compatibility matters.
- Human in the loop: "there SHOULD always be a human in the loop with the ability to deny tool
  invocations"; clients SHOULD prompt for confirmation on sensitive operations, show tool inputs
  before calling, and validate tool results before passing them to the model; servers MUST validate
  inputs, enforce access control, rate-limit and sanitize outputs
  ([tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)). The key
  principles say hosts must obtain explicit consent before invoking any tool
  ([spec index](https://modelcontextprotocol.io/specification/2026-07-28)).
- Annotations are hints and "Clients should never make tool use decisions based on
  ToolAnnotations received from untrusted servers". Defaults: `readOnlyHint` false;
  `destructiveHint` true (meaningful only when not read-only); `idempotentHint` false;
  `openWorldHint` for tools that reach outside systems
  ([schema](https://modelcontextprotocol.io/specification/2026-07-28/schema)).
- Elicitation: form mode must not ask for secrets or credentials (URL mode is for those); clients
  should let users review and change form answers and show the target domain before opening a URL
  ([elicitation](https://modelcontextprotocol.io/specification/2026-07-28/client/elicitation)).
- Local servers ([local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security)):
  a stdio server and its client share one trust domain and stdio is not a sandbox; "Prompt
  injection in untrusted content can steer an honest server into the same overreach, using
  whatever access it was given"; tool names and descriptions are instructions the model reads, can
  be poisoned and can change after approval. Clients that offer one-click install must show the
  exact command before it runs
  ([security best practices](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices)).
- Local HTTP servers MUST validate the `Origin` header (403 on a bad one) against DNS rebinding,
  SHOULD bind to 127.0.0.1 only and SHOULD authenticate every connection
  ([Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http)).
- The specification says nothing more specific about injection carried inside tool results. For
  Medley this means file names, EXIF/XMP/ID3 text, album names and any other text taken from files
  are untrusted input that reaches the model.

## 7. Consequences for Medley's design

1. Ship a stdio server first; add Streamable HTTP on 127.0.0.1 with an `Origin` check and a token
   only for Open WebUI and browser clients.
2. Offer an `.mcpb` bundle (`server.type: "binary"`) for Claude Desktop on macOS and Windows, and
   copy-paste snippets for the config files in §1.
3. Keep write operations as proposals that Medley shows and the user confirms in Medley. Do not
   depend on client approval (Goose runs tools by default, `trust` flags skip prompts) or on
   elicitation (missing in Claude Desktop chat, undocumented in several clients).
4. Mark search and metadata tools `readOnlyHint: true` (Codex `writes` mode and Claude Code
   parallel calls use it) and any tool that changes files `destructiveHint: true`; consider
   `_meta["anthropic/requiresUserInteraction"]` for the "apply" tool in Claude Code.
5. Return thumbnails as small image content (Claude Code counts images against its 25,000-token
   limit). Do not attach `structuredContent` to results that carry images, or Codex drops the
   images.
6. Mark text taken from media files as data in tool results, and never let a tool result alone
   trigger a change.
7. For local models keep the tool list short and schemas flat; Qwen3.5-4B is the smallest model
   with usable tool scores, and 9B or 35B-A3B are better.

## 8. Gaps

- Claude Desktop: Free-plan behaviour for hand-edited `claude_desktop_config.json` (the support
  article covers extensions); `.mcpb` on the Linux beta; whether Ollama mode still needs a sign-in;
  which Windows log path is current.
- Gemini CLI: MCP elicitation. Antigravity: images in tool results, elicitation, Windows path.
  Gemini app: whether any local address works (Google calls the URL from its servers).
- Kimi Code: MCP elicitation; Linux build of Kimi Code Desktop. Kimi app (kimi.com): any custom MCP
  support.
- Qwen app (chat.qwen.ai, Qwen desktop): no official MCP documentation found.
- Claude Code with non-Anthropic local models: whether images from tools reach the model.
- Image handling in Goose, Open WebUI, Jan, AnythingLLM, Cherry Studio and llama.cpp; LM Studio only
  through a user bug report. Jan's HTTP transport; Cherry Studio's own docs were not reachable.
- Protocol version negotiated by each client (only Claude Code documents 2026-07-28).
- Speed of the Qwen models on CPU-only laptops; the memory column is an estimate.

## 9. Sources (all read on 2026-12-12)

- Anthropic: [Claude Code MCP](https://code.claude.com/docs/en/mcp), [managed MCP](https://code.claude.com/docs/en/managed-mcp),
  [setup](https://code.claude.com/docs/en/setup), [Claude Desktop on Linux](https://code.claude.com/docs/en/desktop-linux),
  [local MCP servers article](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop),
  [connectors article](https://support.claude.com/en/articles/11176164-use-connectors-to-extend-claude-s-capabilities),
  [add an unlisted connector](https://claude.com/docs/connectors/custom/desktop-extensions),
  [issue #643](https://github.com/anthropics/claude-ai-mcp/issues/643), [issue #153](https://github.com/anthropics/claude-ai-mcp/issues/153),
  [MCPB](https://github.com/modelcontextprotocol/mcpb).
- OpenAI: [Codex MCP](https://learn.chatgpt.com/docs/extend/mcp?surface=cli), [pricing](https://learn.chatgpt.com/docs/pricing),
  [auth](https://learn.chatgpt.com/docs/auth), [config basics](https://learn.chatgpt.com/docs/config-file/config-basic),
  [environment variables](https://learn.chatgpt.com/docs/config-file/environment-variables),
  [desktop app](https://learn.chatgpt.com/docs/app), [Linux app](https://learn.chatgpt.com/docs/linux/linux-app),
  [Windows app](https://learn.chatgpt.com/docs/windows/windows-app), [docs export](https://learn.chatgpt.com/docs/llms-full.txt),
  [codex models.rs](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/models.rs).
- Google: [Gemini CLI README](https://github.com/google-gemini/gemini-cli),
  [Gemini CLI MCP](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md),
  [Gemini CLI configuration](https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md),
  [Antigravity MCP](https://antigravity.google/docs/mcp), [Antigravity migration](https://antigravity.google/docs/cli/gcli-migration),
  [Antigravity index](https://antigravity.google/llms.txt), [Gemini Apps help](https://support.google.com/gemini/answer/17209137),
  [Connected Apps dev mode](https://developers.google.com/connected-apps/mcp/dev-mode).
- Moonshot: [kimi-cli](https://github.com/MoonshotAI/kimi-cli), [kimi-code](https://github.com/MoonshotAI/kimi-code) and its
  docs under `docs/en/` (MCP, data locations, providers, getting started, ACP reference),
  [Kimi Code benefits](https://www.kimi.com/en/help/kimi-code/benefits),
  [Kimi Code Desktop settings](https://www.kimi.com/code/docs/en/kimi-code-desktop/settings-and-extensions.html).
- Alibaba: [qwen-code](https://github.com/QwenLM/qwen-code) docs under `docs/users/` and `docs/developers/`,
  [elicitation.ts](https://github.com/QwenLM/qwen-code/blob/main/packages/harness/core/src/mcp/elicitation.ts),
  Qwen model cards on [Hugging Face](https://huggingface.co/Qwen) (Qwen3.5-0.8B to 35B-A3B, Qwen3.6, Qwen3.8-27B, Qwen4-35B-A3B, Qwen3-VL).
- Local runners and apps: [Ollama docs](https://docs.ollama.com/llms.txt) and integration pages, [Ollama library](https://ollama.com/library),
  [LM Studio MCP](https://lmstudio.ai/docs/app/mcp), [LM Studio 0.3.17](https://lmstudio.ai/blog/lmstudio-v0.3.17),
  [LM Studio bug #1596](https://github.com/lmstudio-ai/lmstudio-bug-tracker/issues/1596),
  [llama.cpp server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md),
  [Goose docs](https://goose-docs.ai/llms.txt), [Open WebUI MCP](https://docs.openwebui.com/features/tools/mcp),
  [Jan MCP](https://www.jan.ai/docs/desktop/mcp), [AnythingLLM MCP](https://docs.anythingllm.com/mcp-compatibility/overview),
  [Cherry Studio](https://github.com/CherryHQ/cherry-studio).
- Other clients: [VS Code](https://code.visualstudio.com/docs/copilot/customization/mcp-servers),
  [GitHub Copilot](https://docs.github.com/en/copilot/how-tos/provide-context/use-mcp/extend-copilot-chat-with-mcp),
  [Cursor / Grok Build](https://cursor.com/docs/context/mcp), [Zed](https://zed.dev/docs/ai/mcp),
  [MCP on Windows](https://learn.microsoft.com/en-us/windows/ai/mcp/overview).
- MCP: [versioning](https://modelcontextprotocol.io/docs/learn/versioning),
  [changelog 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/changelog),
  [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools),
  [schema](https://modelcontextprotocol.io/specification/2026-07-28/schema),
  [elicitation](https://modelcontextprotocol.io/specification/2026-07-28/client/elicitation),
  [Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http),
  [local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security),
  [security best practices](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices),
  [SDK tiers](https://modelcontextprotocol.io/docs/sdk), [rust-sdk](https://github.com/modelcontextprotocol/rust-sdk),
  [rmcp on crates.io](https://crates.io/crates/rmcp).
