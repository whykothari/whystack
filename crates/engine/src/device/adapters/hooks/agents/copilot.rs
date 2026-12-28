use super::*;

pub(super) const FORMAT: Format = Format {
    id: "copilot",
    home: ".copilot/hooks/whystack.json",
    project: ".github/hooks/whystack.json",
    shape: Shape::Flat("bash", "timeoutSec"),
    events: &[
        ("SessionStart", "sessionStart"),
        ("SessionEnd", "sessionEnd"),
        ("UserPromptSubmit", "userPromptSubmitted"),
        ("UserPromptExpansion", "userPromptTransformed"),
        ("PreToolUse", "preToolUse"),
        ("PostToolUse", "postToolUse"),
        ("PostToolUseFailure", "postToolUseFailure"),
        ("PermissionRequest", "permissionRequest"),
        ("PreCompact", "preCompact"),
        ("Notification", "notification"),
        ("SubagentStart", "subagentStart"),
        ("SubagentStop", "subagentStop"),
        ("Stop", "agentStop"),
        ("ErrorOccurred", "errorOccurred"),
    ],
};
