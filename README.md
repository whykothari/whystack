<p align="center">
  <a href="https://tools.whykothari.com/whystack/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockups/whystack-horizontal-light.svg">
      <img src="assets/brand/lockups/whystack-horizontal-dark.svg" width="280" alt="whystack">
    </picture>
  </a>
</p>

<h3 align="center">Choose what your agents know before you type a word.</h3>

<p align="center">See the skills, plugins, and rules that every session starts with, and give each project its own tools.</p>

<p align="center">
  <a href="https://tools.whykothari.com/whystack/">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="docs/guide.md">Docs</a> ·
  <a href="https://github.com/whykothari/whystack-registry">Skills</a> ·
  <a href="https://github.com/whykothari/whystack/releases">Changelog</a>
</p>

<p align="center">
  <a href="https://github.com/whykothari/whystack/releases"><img src="https://img.shields.io/github/v/release/whykothari/whystack?style=flat-square&color=81AD9D" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/whykothari/whystack?style=flat-square&color=91B4CB" alt="Apache 2.0 license"></a>
</p>

<p align="center"><img src="assets/readme/first-page.webp" width="100%" alt="The first page of whystack: a card for each agent, with the skills used in the last 30 days, the ones not used, and the ones with a different copy in another agent"></p>

Claude Code, Codex, and every other coding agent keep their own copy of your setup. whystack puts your skills, plugins, and rules in one git repo on your computer, and your agents read from it.

It works with Claude Code, Codex, Antigravity, Grok Build, GitHub Copilot, Cursor, OpenCode, and Pi.

## What you get

- **See what you have.** One card for each agent: the skills you used in the last 30 days, the ones you didn't, and the ones that differ between agents.
- **Change it once.** Edit a skill or a rule in one place. Your agents read it in the next session.
- **A role for each project.** Your storefront gets design tools. The API next to it gets engineering tools.
- **Read each change first.** You see the exact lines before whystack changes a settings file.
- **Go back at any time.** Restore puts your setup back as it was before whystack.
- **Cost and limits.** Tokens, estimated cost, and plan limits, from the logs that your agents already keep.
- **Runs on your computer.** No account. Your stack is a git repo that you own.

## Install

For macOS and Linux:

```bash
curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash
whystack ui
```

The first page only looks. Nothing changes until you press **Set up whystack**.

## Give a project a role

```bash
whystack mode design ~/storefront
```

<table>
<tr>
<td width="50%"><img src="assets/readme/role.webp" alt="The design role with its plugins and skills"></td>
<td width="50%"><img src="assets/readme/preview.webp" alt="A preview of the lines that change in a project"></td>
</tr>
<tr>
<td align="center">Pick the skills and plugins of a role</td>
<td align="center">Read the changes, then apply them</td>
</tr>
</table>

The starter roles are engineering, design, and marketing. Change them, or make your own.

## Agents

| | Skills | Rules | Plugins | MCP servers | Hooks |
| --- | :---: | :---: | :---: | :---: | :---: |
| Claude Code | ✓ | ✓ | ✓ | ✓ | ✓ |
| Codex | ✓ | ✓ | ✓ | ✓ | ✓ |
| Antigravity | ✓ | ✓ | ✓ | ✓ | ✓ |
| Grok Build | ✓ | ✓ | ✓ | ✓ | ✓ |
| GitHub Copilot | ✓ | ✓ | ✓ | ✓ | ✓ |
| Cursor | ✓ | | ✓ | ✓ | ✓ |
| OpenCode | ✓ | ✓ | | ✓ | |
| Pi | ✓ | ✓ | | ✓ | |

The [guide](docs/guide.md#harness-compatibility) has the limits of each agent.

## Documentation

- [Set up a stack](docs/guide.md#a-stack-of-your-own)
- [Roles and projects](docs/guide.md#use-a-role)
- [Commands](docs/guide.md#commands)
- [Marketplaces](docs/guide.md#registries)

## Contributing

Found a bug? [Open an issue](https://github.com/whykothari/whystack/issues/new/choose). To run whystack from source, see the [guide](docs/guide.md#layout).

## License

[Apache 2.0](LICENSE). The brand files in `assets/brand/` and `crates/ui/web/icons/` are not under Apache 2.0. They have [their own license](assets/brand/LICENSE). Some skills and mods are adapted from other projects, and each keeps its own `LICENSE`.
