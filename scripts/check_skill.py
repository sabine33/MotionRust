#!/usr/bin/env python3
"""Fail when the agent skill's runnable examples or snippets are broken.

Usage: python3 scripts/check_skill.py path/to/motionrust
"""
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILL = ROOT / "skills" / "motionrust-video"


def main() -> int:
    binary = str(Path(sys.argv[1]).resolve())
    errors = []

    front = (SKILL / "SKILL.md").read_text(encoding="utf-8").split("\n---\n")[0]
    block = front.split("description: >-\n", 1)[1]
    description = " ".join(line.strip() for line in block.splitlines())
    if len(description) > 1024:
        errors.append(f"description is {len(description)} characters (limit 1024)")

    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "assets").mkdir()
        shutil.copy(ROOT / "assets" / "DejaVuSans-Bold.ttf", work / "assets")
        projects = 0
        for doc in sorted(SKILL.rglob("*.md")):
            text = doc.read_text(encoding="utf-8")
            for code in re.findall(r"<<'PY'\n(.*?)\nPY\n", text, re.S):
                try:
                    compile(code, str(doc), "exec")
                except SyntaxError as exc:
                    errors.append(f"{doc.name}: Python snippet: {exc}")
            blocks = re.findall(r"```ya?ml\n(.*?)```", text, re.S)
            for number, code in enumerate(blocks):
                is_project = re.search(r"(?m)^schema:", code) and re.search(
                    r"(?m)^compositions:", code
                )
                # Include files, multi-file roots and `[ ... ]` listings are fragments.
                fragment = (
                    "[ ... ]" in code
                    or code.startswith("# scenes/")
                    or re.search(r"(?m)^includes:", code)
                )
                if not is_project or fragment:
                    continue
                projects += 1
                path = work / f"{doc.stem}_{number}.yaml"
                path.write_text(code, encoding="utf-8")
                run = subprocess.run(
                    [binary, "check", str(path)], capture_output=True, text=True
                )
                if run.returncode != 0:
                    errors.append(f"{doc.name} yaml block {number}:\n{run.stderr.strip()}")

    for error in errors:
        print(f"ERROR: {error}")
    print(f"checked {projects} skill projects, {len(errors)} error(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
