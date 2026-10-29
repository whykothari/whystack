# whystack

This repository is my agentic setup: roles, skills, agent config, and Claude Code mods. The README shows how the parts fit. My machine setup is in the private why-setup repo, and my taste is in the private why-me repo.

## Rules

- The repository is public. Put no secrets, tokens, private emails, device paths, or private business data in it. My preferences go in why-me. Secrets go in the macOS Keychain.
- Edit agent files here. Each Mac links to them, so an edit is live at once.
- A role is a folder in `roles/`: `skills/`, `config/`, and `plugin.json`. Put a new skill in the role that uses it, or in `company` when every role uses it. Ask me before you add a role.
- Each role and sub-role has `config/<name>.toml`. A sub-role file overrides its role file. Lists replace.
- Skills follow the Agent Skills format. Each skill folder stands alone, because `npx skills add` copies one folder.
- Put only keys that I chose in `agents/claude/settings.json` and `agents/codex/config.toml`. Never add machine state such as permissions, project paths, or env.
- Keep `bin/whystack` compatible with the bash 3.2 that macOS ships.
- After a change, run `bin/whystack check`.
