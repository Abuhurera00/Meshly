# Security policy

Please report vulnerabilities privately through GitHub Security Advisories
("Report a vulnerability" on the repository's Security tab). Do not open public issues
for security problems.

Include the version (`meshly --version`), your network mode, and steps to reproduce.
We aim to acknowledge reports within 3 working days.

## Scope

In scope: the runtime API and authentication, pairing, the WebSocket channel, the
page sandbox and bridge, the MCP server, hooks and the CLI.

Known non-goals: exposing Meshly directly to the public internet, and protecting
against other software already running as your user (which can read
`~/.meshly/admin.token`).
