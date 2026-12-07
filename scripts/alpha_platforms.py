"""Compare each platform with the last published alfa that shipped its assets."""
from __future__ import annotations

import argparse
import json
import re
import subprocess

from alpha_release import read_app_version

ASSETS = {
    "windows": frozenset(
        {"KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256",
         "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256"}
    ),
    "android": frozenset({"KeyTune-Android.apk", "KeyTune-Android.apk.sha256"}),
}
CONSTANTS = "src/player/constants.py"
RELEASE_WORKFLOW = ".github/workflows/release-windows.yml"
ALPHA_PLANNER = "scripts/alpha_platforms.py"
SHARED_PATHS = {
    RELEASE_WORKFLOW,
    "scripts/alpha_release.py",
    "src/player/update/channels.py",
}


def _only_workflow_job_changed(before: str, after: str, job: str) -> bool:
    """Limit the workflow diff to its named job; unknown layouts are shared."""
    def outside_job(text: str) -> tuple[str, str] | None:
        start = re.search(rf"(?m)^  {re.escape(job)}:[ 	]*$", text)
        if start is None:
            return None
        rest = text[start.end():]
        next_key = re.search(r"(?m)^(?:  |)[A-Za-z0-9_-]+:[ 	]*(?:#.*)?$", rest)
        if next_key is None:
            return None
        return text[:start.start()], rest[next_key.start():]

    unchanged = outside_job(before)
    return before != after and unchanged is not None and unchanged == outside_job(after)


def android_only_workflow_change(before: str, after: str) -> bool:
    return _only_workflow_job_changed(before, after, "build-android")


def windows_only_workflow_change(before: str, after: str) -> bool:
    return _only_workflow_job_changed(before, after, "build-release")


def indicators(
    paths: set[str], *, version_changed: bool, android_only_workflow: bool = False,
    windows_only_workflow: bool = False,
) -> dict[str, bool]:
    # The planner and its tests don't change what goes into an APK or installer.
    include_android_job = android_only_workflow and RELEASE_WORKFLOW in paths
    include_windows_job = windows_only_workflow and RELEASE_WORKFLOW in paths
    if include_android_job or include_windows_job:
        paths = paths - {RELEASE_WORKFLOW}
    # Android consumes committed Android XML, not the desktop gettext catalogs.
    # If a desktop fallback affects Android, Android CI requires the regenerated
    # XML to be committed, so that change is also detected by its android/ path.
    shared = version_changed or bool(paths & SHARED_PATHS) or any(
        path.startswith("docs/credits") for path in paths
    )
    windows = shared or include_windows_job or any(
        path.startswith(("src/", "installer/", "locale/", "third_party/", "docs/changelog/", "docs/manual", "docs/plugins", "runtime/portable_plugins/"))
        or (path.startswith("scripts/") and path != ALPHA_PLANNER and not path.endswith("audit_ui_accessibility.py"))
        or path in {"pyproject.toml", "uv.lock", ".python-version", "LICENSE"}
        for path in paths
    )
    android = shared or include_android_job or any(path.startswith("android/") for path in paths)
    return {"windows": windows, "android": android}


def published_bases(releases: list[dict]) -> dict[str, str]:
    """The release API returns newest first; pre-releases without assets don't count."""
    bases = {}
    for release in releases:
        tag = release.get("tag_name", "")
        if release.get("draft") or not release.get("prerelease") or not re.fullmatch(r"v\d+\.\d+\.\d+-alpha\.\d+", tag):
            continue
        names = {asset["name"] for asset in release.get("assets", []) if asset.get("state") == "uploaded" and asset.get("size", 0) > 0}
        for platform, required in ASSETS.items():
            if required <= names:
                bases.setdefault(platform, tag)
        if len(bases) == len(ASSETS):
            break
    return bases


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args]).decode("utf-8", errors="surrogateescape")


def platform_changed(platform: str, base_tag: str | None, head: str) -> bool:
    if base_tag is None:
        return True
    try:
        base = git("rev-parse", "--verify", f"refs/tags/{base_tag}^{{commit}}").strip()
    except subprocess.CalledProcessError:
        # A missing/moved reference shouldn't silently suppress an update.
        return True
    if base == head:
        return False
    # Don't publish an obsolete snapshot when an older run is retried.
    if subprocess.run(["git", "merge-base", "--is-ancestor", head, base]).returncode == 0:
        return False
    paths = set(git("diff", "--no-renames", "--name-only", "-z", base, head).split("\0")) - {""}
    changed_version = CONSTANTS in paths and (
        read_app_version(git("show", f"{base}:{CONSTANTS}"))
        != read_app_version(git("show", f"{head}:{CONSTANTS}"))
    )
    android_only_workflow = windows_only_workflow = False
    if RELEASE_WORKFLOW in paths:
        try:
            before = git("show", f"{base}:{RELEASE_WORKFLOW}")
            after = git("show", f"{head}:{RELEASE_WORKFLOW}")
            android_only_workflow = android_only_workflow_change(before, after)
            windows_only_workflow = windows_only_workflow_change(before, after)
        except subprocess.CalledProcessError:
            pass  # Missing, renamed or new workflows must be treated as shared.
    return indicators(
        paths, version_changed=changed_version, android_only_workflow=android_only_workflow,
        windows_only_workflow=windows_only_workflow,
    )[platform]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--github-output", required=True)
    args = parser.parse_args()
    pages = json.loads(subprocess.check_output([
        "gh", "api", "--paginate", "--slurp", f"repos/{args.repository}/releases?per_page=100",
    ]))
    bases = published_bases([release for page in pages for release in page])
    with open(args.github_output, "a", encoding="utf-8") as output:
        for platform in ASSETS:
            base = bases.get(platform)
            changed = platform_changed(platform, base, args.head)
            print(f"{platform}: {base or '(sem alfa anterior)'} -> {args.head[:7]}: {changed}")
            output.write(f"{platform}={str(changed).lower()}\n")


if __name__ == "__main__":
    main()
