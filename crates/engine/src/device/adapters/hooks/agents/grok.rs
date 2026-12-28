use super::*;

pub(super) const FORMAT: Format = Format {
    id: "grok",
    home: ".grok/hooks/whystack.json",
    project: ".grok/hooks/whystack.json",
    shape: Shape::Grouped,
    events: &[
        ("SessionStart", "SessionStart"),
        ("SessionEnd", "SessionEnd"),
        ("UserPromptSubmit", "UserPromptSubmit"),
        ("PreToolUse", "PreToolUse"),
        ("PostToolUse", "PostToolUse"),
        ("PostToolUseFailure", "PostToolUseFailure"),
        ("PermissionDenied", "PermissionDenied"),
        ("Notification", "Notification"),
        ("SubagentStart", "SubagentStart"),
        ("SubagentStop", "SubagentStop"),
        ("PreCompact", "PreCompact"),
        ("PostCompact", "PostCompact"),
        ("Stop", "Stop"),
        ("StopFailure", "StopFailure"),
        ("Interrupt", "StopCancelled"),
    ],
};
