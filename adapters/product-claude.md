# Project instructions

Follow @AGENTS.md for B3 operating context, `B3_HOME` resolution, precedence, and review standards.

- Local Claude Code activation (gitignored): `.claude/skills/<name>` (core B3 skills + command skills such as `b3-ship`) and `.claude/agents` → `{B3_HOME}/agents`.
- Do not copy B3 skills into this product repository. Runtime state lives under `~/.b3/state/<repo-key>/`; local `.b3/config.toml` and `.b3/pr-feedback/` stay local (gitignored alongside legacy `.b3/ship/` and `.b3/research-ship/`; commit `.b3/home` and `.b3/policy.toml`).
