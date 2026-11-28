//! Setup instructions for specific agents. Meshly never edits an agent's
//! configuration on its own; it prints what to run.

use anyhow::{bail, Result};

pub fn print(agent: &str) -> Result<()> {
    let text = match agent {
        "claude-code" | "claude" => CLAUDE_CODE,
        "codex" => CODEX,
        "opencode" => OPENCODE,
        "cursor" => CURSOR,
        "gemini" | "gemini-cli" => GEMINI,
        "generic" | "other" | "cli" => GENERIC,
        other => bail!(
            "unknown agent {other:?}; choose claude-code, codex, opencode, cursor, gemini or generic"
        ),
    };
    println!("{}", text.trim());
    Ok(())
}

const CLAUDE_CODE: &str = r#"
Claude Code — recommended: install the Meshly plugin (MCP tools + skill + live hooks)

  claude plugin marketplace add Abuhurera00/meshly
  claude plugin install meshly@meshly

Or wire it up by hand:

  claude mcp add meshly --scope user -- meshly mcp

and, for clicks to arrive live inside the conversation, add to ~/.claude/settings.json:

  "hooks": {
    "SessionStart":     [{ "hooks": [{ "type": "command", "command": "meshly hook claude-code" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "meshly hook claude-code" }] }],
    "PostToolUse":      [{ "matcher": "*", "hooks": [{ "type": "command", "command": "meshly hook claude-code" }] }],
    "Stop":             [{ "hooks": [{ "type": "command", "command": "meshly hook claude-code" }] }]
  }
"#;

const CODEX: &str = r#"
Codex — add the MCP server to ~/.codex/config.toml:

  [mcp_servers.meshly]
  command = "meshly"
  args = ["mcp"]

Then ask Codex to "use meshly to show me ...". It collects clicks with the
meshly_wait_for_actions tool. Shell-only alternative: `meshly skill` prints a
guide you can paste into AGENTS.md.
"#;

const OPENCODE: &str = r#"
OpenCode — add to opencode.json:

  {
    "mcp": {
      "meshly": { "type": "local", "command": ["meshly", "mcp"], "enabled": true }
    }
  }
"#;

const CURSOR: &str = r#"
Cursor — add to ~/.cursor/mcp.json (or .cursor/mcp.json in a project):

  {
    "mcpServers": {
      "meshly": { "command": "meshly", "args": ["mcp"] }
    }
  }
"#;

const GEMINI: &str = r#"
Gemini CLI — add to ~/.gemini/settings.json:

  {
    "mcpServers": {
      "meshly": { "command": "meshly", "args": ["mcp"] }
    }
  }
"#;

const GENERIC: &str = r#"
Any agent that can run shell commands can drive Meshly:

  meshly skill                       # print the guide; put it in the agent's instructions
  meshly create -t "Title" -f page.html --show all
  meshly wait --text                 # block until the person acts
  meshly update <id> --patch '{"status":"done"}'
  meshly say <id> "Done!"

Any MCP client: run `meshly mcp` as a stdio server.
Any language: use the HTTP API (docs/protocol.md) or the TypeScript SDK (@meshly/sdk).
"#;
