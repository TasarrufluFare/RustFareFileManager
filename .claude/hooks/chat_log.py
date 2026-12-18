"""Append each chat turn to docs/log/chat.md (Claude Code hook).

UserPromptSubmit -> the user's prompt.  Stop -> Claude's last reply, read from
the transcript. Never fails a turn: any error exits 0 silently.
"""
import json, os, sys
from datetime import datetime
from pathlib import Path


def last_assistant_text(transcript):
    text = ""
    with open(transcript, encoding="utf-8") as f:
        for line in f:
            try:
                rec = json.loads(line)
            except ValueError:
                continue
            msg = rec.get("message") or {}
            if rec.get("type") != "assistant" or msg.get("role") != "assistant":
                continue
            parts = [c.get("text", "") for c in msg.get("content", []) if isinstance(c, dict) and c.get("type") == "text"]
            if any(p.strip() for p in parts):
                text = "\n".join(parts).strip()
    return text


def main():
    data = json.loads(sys.stdin.buffer.read().decode("utf-8", "replace") or "{}")
    event = data.get("hook_event_name")
    if event == "UserPromptSubmit":
        who, body = "user", data.get("prompt", "")
    elif event == "Stop":
        who, body = "claude", data.get("last_assistant_message") or last_assistant_text(data["transcript_path"])
    else:
        return
    if not body.strip():
        return
    root = Path(os.environ.get("CLAUDE_PROJECT_DIR") or data.get("cwd") or ".")
    log = root / "docs" / "log" / "chat.md"
    log.parent.mkdir(parents=True, exist_ok=True)
    new = not log.exists()
    with open(log, "a", encoding="utf-8") as f:
        if new:
            f.write("# Sohbet kaydı\n\nHook ile otomatik eklenir; elle düzenleme.\n")
        f.write(f"\n## {datetime.now():%Y-%m-%d %H:%M} · {who}\n\n{body.strip()}\n")


if __name__ == "__main__":
    try:
        main()
    except Exception:
        pass
    sys.exit(0)
