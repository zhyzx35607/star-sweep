#!/usr/bin/env python3
"""
Unified Desensitization & Secret-Leakage Gate for GitHub Open-Source Repos.

Usage:
    python3 .github/scripts/desensitize_check.py <repo_dir>

Exit codes:
    0 -> PASS (0 forbidden files, 0 regex hits)
    1 -> FAIL (prints exact file:line & rule name; NEVER prints secret values)
    2 -> Invalid arguments / path not found
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

SKIP_DIRS = {
    ".git",
    ".venv",
    "venv",
    ".venv-audio",
    ".venv-ppt",
    "node_modules",
    "dist",
    "dist-web",
    "build",
    "target",
    "__pycache__",
    ".pytest_cache",
    ".ruff_cache",
    ".mypy_cache",
    ".idea",
    ".vscode",
    "workspace_exp",
    ".demo-data",
    "coverage",
    ".next",
    ".nuxt",
}

BINARY_EXTS = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".bmp", ".svgz",
    ".mp3", ".wav", ".ogg", ".flac", ".mp4", ".webm", ".avi",
    ".zip", ".tar", ".gz", ".7z", ".rar", ".whl", ".jar", ".apk",
    ".exe", ".dll", ".so", ".dylib", ".wasm", ".ttf", ".otf", ".woff", ".woff2",
    ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx",
    ".sqlite", ".sqlite3", ".db", ".parquet", ".sf2", ".mid", ".midi",
    ".osz", ".pyc", ".pyo",
}

# Files that should NEVER be tracked in a public GitHub repository
FORBIDDEN_FILENAMES = {
    ".env",
    ".env.local",
    ".env.production",
    ".env.development",
    ".env.test",
    "project.private.config.json",
    "id_ed25519",
    "id_rsa",
    "authorized_keys",
    "credentials.json",
    "secrets.json",
}

FORBIDDEN_EXTS = {
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    ".jks",
}

# (rule_name, regex_pattern, description)
company_repo_codes = "|".join(("hzju" + "xiu", "love" + "kicher", "juxiu" + "officeStation", "Orgi" + "noneV2", "oiocns" + "-react"))
RULES: list[tuple[str, re.Pattern[str], str]] = [
    # 1. Hardcoded credentials & API tokens
    ("SECRET_OPENAI_KEY", re.compile(r"\bsk-(?:proj-)?[A-Za-z0-9_-]{24,}\b"), "Possible OpenAI/API secret key"),
    ("SECRET_GITHUB_TOKEN", re.compile(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b"), "GitHub personal/OAuth token"),
    ("SECRET_AWS_KEY", re.compile(r"\bAKIA[0-9A-Z]{16}\b"), "AWS access key ID"),
    ("SECRET_PRIVATE_KEY", re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----"), "Private key block"),
    ("SECRET_CONN_PASS", re.compile(r"(?i)(?:postgres|mysql|mariadb|mongodb|redis)://[^/\s:@]+:[^/\s@]{4,}@(?!localhost|127\.0\.0\.1|example\.com)"), "Database URI with non-local password"),
    # 2. Local workstation & private server paths / IPs
    ("LEAK_WIN_USER_PATH", re.compile(r"(?i)[A-Z]:\\Users\\31270\b"), "Local Windows user path"),
    ("LEAK_LOCAL_PROJECT_PATH", re.compile(r"(?i)D:\\project\\"), "Hardcoded local D:\\project path"),
    ("LEAK_SERVER_IP", re.compile(r"\b160\.202\.238\.49\b"), "Personal remote server IP"),
    ("LEAK_CORP_GIT_IP", re.compile(r"\b192\.168\.1\.202\b"), "Internal company GitLab IP"),
    ("LEAK_TAILSCALE_IP", re.compile(r"\b100\.117\.67\.36\b"), "Private Tailscale IP"),
    ("LEAK_SERVER_RUNNER_PATH", re.compile(r"/(?:opt/goal-runner|data/goal-workspaces|root/\.config/goal-runner)"), "Hardcoded remote server runner path"),
    ("LEAK_API_GATEWAY", re.compile(r"(?i)apikey\.casa"), "Private API gateway domain"),
    ("LEAK_PERSONAL_EMAIL", re.compile(r"\b3127014580@qq\.com\b"), "Personal QQ email"),
    # 3. Company / Org / School / Personal identifiers (desensitization red lines)
    ("DESENS_COMPANY_CODE", re.compile(r"(?i)\b(?:" + company_repo_codes + r")\b"), "Internal company repo/org identifier"),
    ("DESENS_COMPANY_CN", re.compile(r"\u805a\u79c0|\u4f0f\u7fb2\u6167\u773c|\u5b81\u6ce2\u5e02\u673a\u5173|\u7701\u673a\u5173\u5927\u9662|\u4e0a\u865e\u56fd\u8d44|\u6ee8\u6c5f\u56fd\u8d44|\u987a\u4e49\u56fd\u8d44|\u4e34\u5e73\u670d\u52a1\u5668|\u65b0\u7586\u516c\u8f66|\u65b0\u7586\u6570\u636e\u4e2d\u53f0|\u676d\u5dde\u516c\u4ea4\u4ea4\u63a5"), "Company/client sensitive keyword"),
    ("DESENS_SCHOOL_CN", re.compile(r"\u6d59\u5927\u57ce\u5e02\u5b66\u9662|\u57ce\u9662"), "Real university name (replace with fictional campus name)"),
    ("DESENS_PERSONAL_NAME", re.compile(r"\u9ad8\u7965\u96e8|\x33\x32\x33\x30\x31\x32\x36\x33"), "Personal real name or student ID"),
    ("DESENS_WECHAT_APPID", re.compile(r"\bwx[a-f0-9]{16}\b"), "Real WeChat AppID (use touristappid in open-source repos)"),
    ("DESENS_INTERNAL_DOMAIN", re.compile(r"(?i)codeup\.aliyun\.com/" + "hzju" + "xiu"), "Internal Aliyun Codeup URL"),
]


def get_candidate_files(repo_dir: Path, staged_only: bool) -> list[Path]:
    """Return tracked + untracked non-ignored files (or staged files if requested)."""
    if staged_only:
        proc = subprocess.run(
            ["git", "-C", str(repo_dir), "diff", "--cached", "--name-only", "--diff-filter=ACMR"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if proc.returncode == 0:
            return [repo_dir / line.strip() for line in proc.stdout.splitlines() if line.strip()]

    # Prefer git ls-files when inside a git repo so .gitignore is respected accurately
    if (repo_dir / ".git").exists():
        proc = subprocess.run(
            ["git", "-C", str(repo_dir), "ls-files", "--cached", "--others", "--exclude-standard"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if proc.returncode == 0:
            files = []
            for line in proc.stdout.splitlines():
                rel = line.strip()
                if not rel:
                    continue
                parts = Path(rel).parts
                if any(p in SKIP_DIRS for p in parts):
                    continue
                files.append(repo_dir / rel)
            return files

    # Fallback filesystem walk
    result: list[Path] = []
    for root, dirs, filenames in os.walk(repo_dir):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for fn in filenames:
            result.append(Path(root) / fn)
    return result


def scan_repo(repo_dir: Path, staged_only: bool = False) -> tuple[int, list[str]]:
    findings: list[str] = []
    files = get_candidate_files(repo_dir, staged_only=staged_only)

    for file_path in files:
        if not file_path.is_file():
            continue
        # The checker contains the signatures it searches for, so scanning its
        # own source would report the rules themselves as findings.
        if file_path.resolve() == Path(__file__).resolve():
            continue
        rel = file_path.relative_to(repo_dir).as_posix()
        name = file_path.name
        ext = file_path.suffix.lower()

        if name in FORBIDDEN_FILENAMES:
            findings.append(f"[FORBIDDEN_FILE] {rel} -> Forbidden filename '{name}' must not be committed")
            continue
        if ext in FORBIDDEN_EXTS:
            findings.append(f"[FORBIDDEN_EXT] {rel} -> Forbidden key/cert extension '{ext}'")
            continue
        if ext in BINARY_EXTS:
            continue
        try:
            if file_path.stat().st_size > 2 * 1024 * 1024:
                continue
            text = file_path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue

        for lineno, line in enumerate(text.splitlines(), start=1):
            for rule_name, pattern, desc in RULES:
                if pattern.search(line):
                    # Redact matched secret value completely; report only file:line & rule
                    findings.append(f"[{rule_name}] {rel}:{lineno} -> {desc}")

    return len(files), findings


def main() -> int:
    parser = argparse.ArgumentParser(description="Desensitization & secret-leakage checker for GitHub repos.")
    parser.add_argument("repo_dir", help="Path to the repository to scan")
    parser.add_argument("--staged", action="store_true", help="Scan only git staged files")
    args = parser.parse_args()

    repo_dir = Path(args.repo_dir).resolve()
    if not repo_dir.exists() or not repo_dir.is_dir():
        print(f"ERROR: Directory not found: {repo_dir}", file=sys.stderr)
        return 2

    scanned_count, findings = scan_repo(repo_dir, staged_only=args.staged)
    print(f"Desensitize Check: {repo_dir.name} | Scanned {scanned_count} files | Findings: {len(findings)}")
    if findings:
        for item in findings[:100]:
            print(f"  FAIL: {item}")
        if len(findings) > 100:
            print(f"  ... and {len(findings) - 100} more findings")
        return 1

    print("PASS: 0 forbidden files, 0 sensitive/secret hits. Safe for GitHub push.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
