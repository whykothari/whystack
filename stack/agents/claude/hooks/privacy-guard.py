#!/usr/bin/env python3
"""PreToolUse guard: stop personal data and secrets from leaving the machine.

Checks outbound tools (web, third-party MCP connectors, network shell commands).
A term from ~/.claude/hooks/private-terms.txt denies the call. A pattern match,
such as an email address, a card number, or an API key, asks first, because a
pattern can also match data that is not personal.

private-terms.txt stays on each Mac and never goes in a repo:
  one term per line, # for a comment
  ask-dir: <folder>   in this folder, a term match asks instead of denies
"""
import json
import re
import sys
from pathlib import Path

TERMS_FILE = Path.home() / ".claude" / "hooks" / "private-terms.txt"
# Data sent to the user's own accounts stays with the user, so ask instead of deny.
OWN_ACCOUNT_PREFIXES = (
    "mcp__claude_ai_Gmail__",
    "mcp__claude_ai_Google_",
    "mcp__claude_ai_Claude_Docs__",
)
# These MCP servers run on this Mac and send nothing off it.
LOCAL_MCP_PREFIXES = (
    "mcp__ccd_",
    "mcp__diagram-pane__",
    "mcp__easel__",
    "mcp__terminal__",
    "mcp__visualize__",
)
NETWORK_SHELL = re.compile(
    r"\b(curl|wget|yt-dlp|http|https|nc|ncat|ssh|scp|rsync|ftp|telnet|gh\s+(api|gist|issue|pr))\b|https?://",
    re.IGNORECASE,
)

EMAIL = re.compile(r"\b([A-Za-z0-9._%+-]+)@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,})\b")
# Placeholder, git remote, and no-reply addresses are not personal.
SAFE_EMAIL_DOMAIN = re.compile(r"(^|\.)(example\.(com|org|net)|users\.noreply\.github\.com|localhost)$", re.IGNORECASE)
SAFE_EMAIL_USER = re.compile(r"^(git|no-?reply)$", re.IGNORECASE)
# Separators are required, so a long order number or timestamp does not match.
PHONE = re.compile(
    r"(?<![\w+])(?:\+?1[ .-])?\(?\d{3}\)?[ .-]\d{3}[ .-]\d{4}(?![\w-])"
    r"|(?<![\w+])\+\d{1,3}[ .-]\d{2,5}(?:[ .-]\d{2,5}){1,3}(?![\w-])"
)
SSN = re.compile(r"(?<![\w-])(?!000|666|9\d\d)\d{3}-(?!00)\d{2}-(?!0000)\d{4}(?![\w-])")
CARD = re.compile(r"(?<![\w-])\d(?:[ -]?\d){12,18}(?![\w-])")
IBAN = re.compile(r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]){11,30}\b")
PASSPORT = re.compile(r"passport\W{0,20}(?:no\.?|number|#)?\W{0,5}([A-Z0-9]{6,9})\b", re.IGNORECASE)
SECRETS = re.compile(
    r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"
    r"|\bgh[pousr]_[A-Za-z0-9]{36,}"
    r"|\bgithub_pat_[A-Za-z0-9_]{50,}"
    r"|\bsk-ant-[A-Za-z0-9_-]{20,}"
    r"|\bsk-(?:proj-)?[A-Za-z0-9_-]{32,}"
    r"|\bxox[abprs]-[A-Za-z0-9-]{10,}"
    r"|\b[rs]k_live_[A-Za-z0-9]{20,}"
    r"|\bAIza[0-9A-Za-z_-]{35}"
    r"|\bshp(?:at|ss|ca|pa)_[a-fA-F0-9]{32}"
    r"|-----BEGIN [A-Z ]*PRIVATE KEY-----"
    r"|\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}"
    r"|(?:api[_-]?key|secret|token|passw(?:or)?d)[\"']?\s*[:=]\s*[\"'][^\"'\s]{12,}[\"']",
    re.IGNORECASE,
)


def load_terms():
    terms, ask_dirs = [], []
    try:
        lines = TERMS_FILE.read_text().splitlines()
    except OSError:
        return terms, ask_dirs
    for line in lines:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("ask-dir:"):
            ask_dirs.append(Path(line[len("ask-dir:"):].strip()).expanduser().resolve())
        else:
            terms.append(line)
    return terms, ask_dirs


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for v in value.values():
            yield from strings(v)
    elif isinstance(value, list):
        for v in value:
            yield from strings(v)


def luhn(digits):
    total = 0
    for i, d in enumerate(reversed(digits)):
        n = int(d)
        if i % 2:
            n = n * 2 - 9 if n > 4 else n * 2
        total += n
    return total % 10 == 0


def iban_ok(raw):
    s = raw.replace(" ", "")
    if not 15 <= len(s) <= 34:
        return False
    moved = s[4:] + s[:4]
    return int("".join(str(int(c, 36)) for c in moved)) % 97 == 1


def pattern_kinds(text):
    kinds = []
    for m in EMAIL.finditer(text):
        if not (SAFE_EMAIL_DOMAIN.search(m.group(2)) or SAFE_EMAIL_USER.match(m.group(1))):
            kinds.append("an email address")
            break
    if PHONE.search(text):
        kinds.append("a phone number")
    if SSN.search(text):
        kinds.append("a US Social Security number")
    if any(luhn(d) for d in (re.sub(r"\D", "", m.group()) for m in CARD.finditer(text)) if 13 <= len(d) <= 19):
        kinds.append("a card number")
    if any(iban_ok(m.group()) for m in IBAN.finditer(text)):
        kinds.append("a bank account number (IBAN)")
    if PASSPORT.search(text):
        kinds.append("a passport number")
    if SECRETS.search(text):
        kinds.append("a secret such as an API key or token")
    return kinds


def is_outbound(tool, tool_input):
    if tool in ("WebSearch", "WebFetch"):
        return True
    if tool == "Bash":
        return bool(NETWORK_SHELL.search(tool_input.get("command", "")))
    if tool.startswith("mcp__"):
        return not tool.startswith(LOCAL_MCP_PREFIXES)
    return False


def decide(event):
    tool = event.get("tool_name", "")
    tool_input = event.get("tool_input", {}) or {}
    if not is_outbound(tool, tool_input):
        return None
    text = "\n".join(strings(tool_input))
    terms, ask_dirs = load_terms()
    lowered = text.lower()
    hits = [t for t in terms if t.lower() in lowered]
    if hits:
        cwd = Path(event.get("cwd", "") or ".").resolve()
        in_ask_dir = any(cwd == d or d in cwd.parents for d in ask_dirs)
        if in_ask_dir or tool.startswith(OWN_ACCOUNT_PREFIXES):
            return "ask", (f"Privacy guard: this {tool} call contains {len(hits)} term(s) from private-terms.txt. "
                           "Confirm only if this folder or your own account needs it.")
        return "deny", (f"Privacy guard: this {tool} call contains {len(hits)} term(s) from private-terms.txt. "
                        "Remove the personal information, or use abc@example.com for a contact email.")
    kinds = pattern_kinds(text)
    if kinds:
        return "ask", (f"Privacy guard: this {tool} call seems to contain {', '.join(kinds)}. "
                       "Confirm only if the data is not personal or secret, or if the call needs it.")
    return None


def main():
    result = decide(json.load(sys.stdin))
    if not result:
        return
    decision, reason = result
    print(json.dumps({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
        "permissionDecisionReason": reason,
    }}))


if __name__ == "__main__":
    main()
