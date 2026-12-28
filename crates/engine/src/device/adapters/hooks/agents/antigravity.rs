use super::*;

pub(super) const FORMAT: Format = Format {
    id: "antigravity",
    home: ".gemini/config/hooks.json",
    project: ".agents/hooks.json",
    shape: Shape::Named,
    events: &[
        ("SessionStart", "SessionStart"),
        ("PreToolUse", "PreToolUse"),
        ("PostToolUse", "PostToolUse"),
        ("PreModelRequest", "PreInvocation"),
        ("PostModelRequest", "PostInvocation"),
        ("Stop", "Stop"),
    ],
};
