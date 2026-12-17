import re
from pathlib import Path

CASES = ("smoke", "desktop", "ssh", "rdp", "benchmark", "steady", "rotate")
ROLES = {case: ("windows",) for case in CASES}
ROLES["prepare"] = ("windows",)
ROLES.update(ssh=("linux", "windows"), rdp=("linux", "windows", "viewer", "client"))
# Ordered guest milestones, including a separate shell cycle for each profile.
DESKTOP = (
    "ready",
    "tools",
    "payload",
    "conpty",
    "window",
    "guard",
    "copy9",
    "terminal-pixel",
    "settings-pixel",
    "restored-pixel",
    "terminal-pixel",
    "settings-pixel",
    "restored-pixel",
    "settings2",
    "tabs20",
    "cycles10",
    "cycles10",
    "cycles10",
    "tui-tools",
    "editor-ready",
    "editor",
    "cli",
    "tui2",
)
RAM = dict(linux=2048, windows=6144, viewer=1024, client=6144)
DIGEST = re.compile("[a-f0-9]{64}")
RUN = re.compile("[a-f0-9]{32}")
REASONS = {
    "ok",
    "failed",
    "timeout",
    "ssh",
    "config",
    "resources",
    "version",
    "tools",
    "busy",
    "incomplete",
    "base",
    "artifact",
    "guest",
    "cleanup",
    "unavailable",
    "interrupted",
    "source",
    "terms",
    "focus",
    "clipboard",
    "session",
    "process",
    "samples",
    "missing",
    "duplicate",
    "overlap",
    "redraw",
    "tab_change",
    "late",
    "stopped",
    "rate",
    "environment",
    "internal",
}


class LabError(Exception):
    def __init__(self, reason):
        super().__init__(reason)
        self.reason = (
            reason if isinstance(reason, str) and reason in REASONS else "internal"
        )


def require(check, reason):
    if not check:
        raise LabError(reason)


def valid_path(value):
    return (
        isinstance(value, str)
        and re.fullmatch(r"/[A-Za-z0-9_./+-]+", value)
        and str(Path(value)) == value
        and ".." not in Path(value).parts
        and not value.startswith("//")
    )


def resources(case, platform="windows"):
    roles = ROLES.get(case, ())
    if case in ("benchmark", "steady", "rotate"):
        roles = ("linux",) if platform == "linux" else ("windows", "viewer")
    return dict(
        roles=list(roles),
        memory_mib=sum(RAM[r] for r in roles) + 1024,
        disk_mib=4096 + 8192 * len(roles),
    )


def result(case, reason="ok", cleanup="none"):
    return dict(
        case=case,
        reason=reason,
        cleanup=cleanup,
        spec="通過"
        if reason == "ok"
        else "失敗"
        if reason in ("failed", "process", "clipboard")
        else "未執行"
        if reason == "unavailable"
        else "無法判定",
        comparison="無法比較",
    )


def exit_code(rows):
    if any(r["cleanup"] in ("failed", "unknown") for r in rows):
        return 3
    if any(r["spec"] == "失敗" for r in rows):
        return 1
    return 0 if rows and all(r["spec"] == "通過" for r in rows) else 2
