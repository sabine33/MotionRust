#!/usr/bin/env python3
"""HyperFrames parity harness for MotionRust.

Reads parity/parity.json, compiles each benchmark project, renders review
snapshots for `expected: pass` entries, verifies they are non-blank, and
records `expected: gap` entries (known missing capabilities) without failing.

Usage:
  python3 parity/harness.py [--bin PATH] [--quick] [--json]
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent
ENGINE = ROOT.parent


def find_binary(explicit: str | None) -> pathlib.Path:
    if explicit:
        p = pathlib.Path(explicit)
        if not p.exists():
            sys.exit(f"binary not found: {p}")
        return p.resolve()
    env = os.environ.get("MOTIONRUST_BIN")
    if env and pathlib.Path(env).exists():
        return pathlib.Path(env).resolve()
    candidates = [
        ENGINE / "target" / "debug" / "motionrust",
        ENGINE / "target" / "release" / "motionrust",
    ]
    for cand in candidates:
        if cand.exists():
            return cand
    sys.exit("motionrust binary not found; run `cargo build` first (or pass --bin PATH)")


def selection_args(entry: dict) -> list[str]:
    sel = entry.get("selection") or {}
    if sel.get("timeline"):
        return ["--timeline", sel["timeline"]]
    if sel.get("composition"):
        return ["--composition", sel["composition"]]
    return []


def run(cmd: list[str], cwd: pathlib.Path | None = None, timeout: int = 600) -> subprocess.CompletedProcess:
    return subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=timeout,
    )


def measure_image(path: pathlib.Path) -> dict:
    """Return image stats using PIL/numpy when available (fallback: size)."""
    info = {"path": str(path), "bytes": path.stat().st_size}
    try:
        from PIL import Image  # type: ignore
        import numpy as np  # type: ignore

        im = np.asarray(Image.open(path).convert("RGB")).astype(int)
        colors, counts = np.unique(im.reshape(-1, 3), axis=0, return_counts=True)
        dominant = int(counts.max())
        non_dominant = int(counts.sum() - dominant)
        info.update(
            {
                "width": int(im.shape[1]),
                "height": int(im.shape[0]),
                "distinct_colors": int(len(colors)),
                "non_background_px": non_dominant,
                "non_blank": non_dominant >= 100 and len(colors) >= 3,
            }
        )
    except Exception as exc:  # pragma: no cover - fallback path
        info["measure_error"] = str(exc)
        info["non_blank"] = path.stat().st_size > 1000
    return info


def evaluate(entry: dict, binary: pathlib.Path, quick: bool, out_root: pathlib.Path) -> dict:
    pid = entry["id"]
    project = ROOT / entry["project"]
    expected = entry.get("expected", "pass")
    result = {
        "id": pid,
        "category": entry.get("category", ""),
        "expected": expected,
        "project": str(project.relative_to(ENGINE)),
        "status": "unknown",
        "notes": entry.get("notes", ""),
        "snapshots": [],
    }
    check_cmd = [str(binary), "check", str(project)]
    for k, v in (entry.get("vars") or {}).items():
        check_cmd += ["--var", f"{k}={v}"]
    check = run(check_cmd)
    result["check_rc"] = check.returncode
    combined = (check.stdout or "") + (check.stderr or "")
    result["check_output"] = combined.strip()[-1200:]

    if expected == "gap":
        if check.returncode != 0:
            result["status"] = "gap-confirmed"
        else:
            result["status"] = "gap-closed?"
            result["notes"] = (result["notes"] + " | check now passes: capability may exist").strip()
        return result

    if check.returncode != 0:
        result["status"] = "fail-check"
        return result

    if quick:
        result["status"] = "pass-compile"
        return result

    times = entry.get("snapshot_times") or []
    out_dir = out_root / pid
    out_dir.mkdir(parents=True, exist_ok=True)
    snap_cmd = [
        str(binary),
        "snapshot",
        str(project),
        *selection_args(entry),
        "--at",
        ",".join(times),
        "--output",
        str(out_dir),
        "--json",
    ]
    snap = run(snap_cmd)
    result["snapshot_rc"] = snap.returncode
    if snap.returncode != 0:
        result["status"] = "fail-snapshot"
        result["snapshot_output"] = ((snap.stdout or "") + (snap.stderr or "")).strip()[-1200:]
        return result
    try:
        rows = json.loads(snap.stdout)
    except Exception as exc:
        result["status"] = "fail-snapshot-json"
        result["snapshot_output"] = f"{exc}: {(snap.stdout or '')[:400]}"
        return result
    stats = [measure_image(pathlib.Path(row["path"])) for row in rows]
    result["snapshots"] = stats
    blank = [s["path"] for s in stats if not s.get("non_blank", False)]
    if blank:
        result["status"] = "fail-blank"
        result["notes"] = (result["notes"] + " | blank snapshots: " + ", ".join(blank)).strip()
    else:
        result["status"] = "pass"
    return result


def main() -> int:
    ap = argparse.ArgumentParser(description="MotionRust HyperFrames parity harness")
    ap.add_argument("--bin", default=None, help="path to motionrust binary")
    ap.add_argument("--quick", action="store_true", help="compile checks only (no snapshots)")
    ap.add_argument("--json", action="store_true", help="print JSON report to stdout as well")
    ap.add_argument("--only", default=None, help="comma-separated entry ids to run")
    args = ap.parse_args()

    binary = find_binary(args.bin)
    manifest = json.loads((ROOT / "parity.json").read_text())
    entries = manifest["entries"]
    if args.only:
        wanted = {x.strip() for x in args.only.split(",") if x.strip()}
        entries = [e for e in entries if e["id"] in wanted]
    out_root = ROOT / "out"
    out_root.mkdir(parents=True, exist_ok=True)

    results = []
    started = time.time()
    for entry in entries:
        res = evaluate(entry, binary, args.quick, out_root)
        results.append(res)
        mark = {
            "pass": "PASS",
            "pass-compile": "PASS*",
            "gap-confirmed": "GAP ",
            "gap-closed?": "INFO",
        }.get(res["status"], "FAIL")
        extra = ""
        if res["snapshots"]:
            extra = f" ({len(res['snapshots'])} snapshots)"
        print(f"[{mark}] {res['id']:<24} {res['category']}{extra}")
        if res["status"].startswith("fail") or res["status"] == "gap-closed?":
            msg = res.get("check_output") or res.get("snapshot_output") or ""
            tail = " | ".join(line for line in msg.splitlines()[-4:])
            if tail:
                print(f"         {tail}")

    summary = {
        "pass": sum(1 for r in results if r["status"] == "pass"),
        "pass_compile": sum(1 for r in results if r["status"] == "pass-compile"),
        "fail": sum(1 for r in results if r["status"].startswith("fail")),
        "gap_confirmed": sum(1 for r in results if r["status"] == "gap-confirmed"),
        "gap_closed": sum(1 for r in results if r["status"] == "gap-closed?"),
    }
    report = {
        "generated": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": str(binary),
        "quick": args.quick,
        "elapsed_seconds": round(time.time() - started, 2),
        "summary": summary,
        "entries": results,
    }
    (ROOT / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print(
        f"\nsummary: {summary['pass']} pass, {summary['pass_compile']} compile-only, "
        f"{summary['fail']} fail, {summary['gap_confirmed']} gap confirmed, "
        f"{summary['gap_closed']} gap closed? — report: parity/report.json"
    )
    if args.json:
        print(json.dumps(report, indent=2))
    return 1 if summary["fail"] > 0 else 0


if __name__ == "__main__":
    sys.exit(main())
