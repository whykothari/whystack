# whystack

This repository is my agentic setup: roles, skills, agent config, and Claude Code mods. The README shows how the parts fit.

## Rules

- The repository is private, but keep it safe to make public. Put no secrets, tokens, private emails, device paths, or private business data in it. Secrets go in the macOS Keychain.
- Keep whystack standalone. It must not read, call, or name my other repos. A setup repo may call whystack, never the reverse.
- Edit agent files here. Each Mac links to them, so an edit is live at once.
- A role is a folder in `roles/`: `skills/`, `config/`, `plugin.json`, and `mcp.json`. Put a new skill in the role that uses it, or in `company` when every role uses it. Ask me before you add a role.
- Each role and sub-role has `config/<name>.toml`. A sub-role file overrides its role file. Lists replace.
- Skills follow the Agent Skills format. Each skill folder stands alone, because `npx skills add` copies one folder.
- Role skills load by themselves. A company skill loads by itself only when most tasks need it, such as unslop. humanizer also loads by itself, but only for outbound text. Other company skills, sub-role skills, and task skills load only when I call them: set `disable-model-invocation: true` in `SKILL.md` and `allow_implicit_invocation: false` in `agents/openai.yaml`. A role skill reads its sub-role skills from the folders next to it.
- Put only keys that I chose in `agents/claude/settings.json` and `agents/codex/config.toml`. Never add machine state such as permissions, project paths, or env.
- Keep `bin/whystack` compatible with the bash 3.2 that macOS ships.
- `ui/` is whystack-ui. Its dev server can use any dev tool. The local app and the hosted page stay lean: Rust std, plus only the crates that I approve.
- After a change, run `bin/whystack check`.
