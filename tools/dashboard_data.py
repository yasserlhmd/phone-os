#!/usr/bin/env python3
"""Build data for the roadmap progress dashboard, or check docs/progress.json.

  python3 tools/dashboard_data.py --check            # validate docs/progress.json
  python3 tools/dashboard_data.py --out data.json    # fetch GitHub status, write dashboard data

The dashboard page cannot call GitHub itself, so a scheduled task runs this
script and republishes the JSON it writes. It only reads public GitHub data.
"""

import argparse
import json
import os
import subprocess
import sys
import urllib.request
from datetime import datetime, timezone

REPO = "yasserlhmd/phone-os"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRESS = os.path.join(ROOT, "docs", "progress.json")
ITEM_STATUS = {"done", "active", "todo", "blocked"}
PHASE_STATUS = {"done", "active", "next", "waiting", "later"}


def check(progress):
    """Return a list of problems with a progress document (empty when valid)."""
    errs = []
    if progress.get("schema") != 1:
        errs.append("schema must be 1")
    try:
        datetime.fromisoformat(str(progress.get("updated", "")).replace("Z", "+00:00"))
    except ValueError:
        errs.append("updated must be an ISO time, like 2026-12-06T00:45:00Z")
    phases = progress.get("phases")
    if not isinstance(phases, list) or not phases:
        return errs + ["phases must be a non-empty list"]
    ids = [p.get("id") for p in phases]
    if ids != list(range(len(phases))):
        errs.append("phase ids must be 0, 1, 2, ... in order")
    if progress.get("current_phase") not in ids:
        errs.append("current_phase must be one of the phase ids")
    for p in phases:
        where = "phase %s" % p.get("id")
        if not p.get("name"):
            errs.append(where + ": name is missing")
        if p.get("status") not in PHASE_STATUS:
            errs.append(where + ": status must be one of " + ", ".join(sorted(PHASE_STATUS)))
        for i, item in enumerate(p.get("items", [])):
            if not item.get("text") or item.get("status") not in ITEM_STATUS:
                errs.append("%s item %d: needs text and a status in %s" % (where, i, sorted(ITEM_STATUS)))
        for i, d in enumerate(p.get("done_when", [])):
            if not d.get("text") or not isinstance(d.get("done"), bool):
                errs.append("%s done_when %d: needs text and done true/false" % (where, i))
    return errs


def get(path):
    req = urllib.request.Request(
        "https://api.github.com/repos/%s%s" % (REPO, path),
        headers={"Accept": "application/vnd.github+json", "User-Agent": "phoneos-dashboard"},
    )
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        req.add_header("Authorization", "Bearer " + token)
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def raw_progress():
    url = "https://raw.githubusercontent.com/%s/main/docs/progress.json" % REPO
    try:
        with urllib.request.urlopen(url, timeout=30) as r:
            return json.load(r), "main"
    except Exception:  # not merged yet, or offline: use the local copy
        with open(PROGRESS, encoding="utf-8") as f:
            return json.load(f), "local"


def count_tests():
    """Count Rust test functions on origin/main (or the working tree)."""
    for ref in (["origin/main"], []):
        try:
            out = subprocess.run(
                ["git", "-C", ROOT, "grep", "-c", "-E", r"#\[(tokio::)?test\]"] + ref + ["--", "crates"],
                capture_output=True, text=True, check=True,
            ).stdout
            return sum(int(line.rsplit(":", 1)[1]) for line in out.splitlines() if line)
        except (subprocess.CalledProcessError, OSError, ValueError):
            continue
    return None


def build():
    progress, source = raw_progress()
    runs = get("/actions/runs?per_page=60")["workflow_runs"]
    commits = get("/commits?sha=main&per_page=100")
    repo = get("")
    pulls = get("/pulls?state=open&per_page=50")
    return {
        "generated": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "progress_source": source,
        "progress": progress,
        "repo": {
            "url": repo["html_url"],
            "stars": repo["stargazers_count"],
            "open_issues": repo["open_issues_count"] - len(pulls),
            "open_prs": len(pulls),
            "pushed_at": repo["pushed_at"],
        },
        "tests": count_tests(),
        "runs": [
            {
                "workflow": r["name"],
                "branch": r["head_branch"],
                "event": r["event"],
                "status": r["status"],
                "conclusion": r["conclusion"],
                "title": r["display_title"],
                "number": r["run_number"],
                "url": r["html_url"],
                "started": r["run_started_at"] or r["created_at"],
                "updated": r["updated_at"],
            }
            for r in runs
        ],
        "commits": [
            {
                "sha": c["sha"][:7],
                "message": c["commit"]["message"].splitlines()[0],
                "date": c["commit"]["committer"]["date"],
                "url": c["html_url"],
            }
            for c in commits
        ],
        "pulls": [
            {"number": p["number"], "title": p["title"], "url": p["html_url"], "draft": p["draft"]}
            for p in pulls
        ],
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--check", action="store_true", help="validate docs/progress.json and exit")
    ap.add_argument("--out", help="write dashboard data to this file")
    args = ap.parse_args()
    if args.check:
        with open(PROGRESS, encoding="utf-8") as f:
            errs = check(json.load(f))
        for e in errs:
            print("docs/progress.json: " + e, file=sys.stderr)
        print("docs/progress.json is valid" if not errs else "%d problem(s)" % len(errs))
        return 1 if errs else 0
    data = build()
    errs = check(data["progress"])
    if errs:
        print("progress.json has problems: " + "; ".join(errs), file=sys.stderr)
    text = json.dumps(data, ensure_ascii=False, indent=1)
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text + "\n")
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
