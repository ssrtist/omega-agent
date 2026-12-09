"""Reference CLI connector stub for M7 conformance tests (`04-CONNECTOR-HOOKS.md §9.2`, `CT-*`, `CL-*`).

Modes (passed via `--mode <name>` or verb):
  ok               - returns standard list rows
  slow             - sleeps 30s (tests budget timeout CT-03)
  spawn-child      - spawns a child sleeper process (tests Job-object tree kill CT-04)
  envelope         - returns structured error envelope (unavailable)
  legacy-unavail   - returns legacy `{"error": "unavailable: down"}` (CT-15)
  exit-only        - prints nothing and exits with `--code N` (CT-16)
  garbage          - prints non-JSON garbage (CT-12)
  huge             - prints > 8 MB stdout (CT-13)
  not-utf8         - prints invalid UTF-8 bytes inside valid JSON (CT-14)
  with-log         - returns rows + `_log` with >200-char string (CT-17)
  env-dump         - returns all env var names as rows (CT-18)
  secret-check     - returns SHA-256 prefix of SH_SECRET_API_KEY (CT-19)
  secret-leak      - prints SH_SECRET_API_KEY directly in title (CT-20)
  echo-argv        - returns raw sys.argv[1:] as JSON (CT-22)
  py-missing       - prints `No module named 'fake_pkg'` on stderr and exits 1 (CT-25)
  noise-then-json  - prints banner noise then JSON array (CL-01)
  jsonl            - prints JSON Lines rows (CL-01)
  empty            - prints nothing and exits 0 (CL-02)
  missing-id       - returns rows where one row lacks id (CL-06)
  paged            - supports `--cursor` pagination returning 2 pages + repeat test (CL-07)
"""

import hashlib
import json
import os
import subprocess
import sys
import time


def main() -> int:
    args = sys.argv[1:]
    mode = "ok"
    code = 0
    cursor = ""
    i = 0
    while i < len(args):
        if args[i] == "--mode" and i + 1 < len(args):
            mode = args[i + 1]
            i += 2
        elif args[i] == "--code" and i + 1 < len(args):
            code = int(args[i + 1])
            i += 2
        elif args[i] == "--cursor" and i + 1 < len(args):
            cursor = args[i + 1]
            i += 2
        else:
            i += 1

    if mode == "echo-argv":
        print(json.dumps({"items": [{"id": "argv", "title": "argv", "argv": args}]}))
        return 0

    if mode == "ok":
        print(
            json.dumps(
                {
                    "items": [
                        {"id": "T-1", "title": "First item", "status": "Open", "owner": "Ada"},
                        {"id": "T-2", "title": "Second item", "status": "Done", "owner": "Lin"},
                    ]
                }
            )
        )
        return 0

    if mode == "slow":
        time.sleep(30)
        print(json.dumps({"items": []}))
        return 0

    if mode == "spawn-child":
        pid_file = os.environ.get("SH_TEST_CHILD_PID_FILE", "")
        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
        if pid_file:
            with open(pid_file, "w", encoding="utf-8") as f:
                f.write(str(child.pid))
        time.sleep(30)
        return 0

    if mode == "envelope":
        print(
            json.dumps(
                {
                    "error": {
                        "code": "unavailable",
                        "message": "Upstream service is down.",
                        "retryable": True,
                        "retryAfterSeconds": 0,
                    }
                }
            )
        )
        return 0

    if mode == "legacy-unavail":
        print(json.dumps({"error": "unavailable: maintenance window"}))
        return 1

    if mode == "exit-only":
        return code

    if mode == "garbage":
        print("NOT VALID JSON AT ALL <<<>>>")
        return 0

    if mode == "huge":
        chunk = "A" * 1024 * 256
        for _ in range(40):  # 10 MB > 8 MB cap
            sys.stdout.write(chunk)
            sys.stdout.flush()
        return 0

    if mode == "not-utf8":
        sys.stdout.buffer.write(b'{"items":[{"id":"1","title":"hi ')
        sys.stdout.buffer.write(b"\xff\xfe")
        sys.stdout.buffer.write(b' there"}]}\n')
        sys.stdout.buffer.flush()
        return 0

    if mode == "with-log":
        print(
            json.dumps(
                {
                    "_log": {
                        "count": 1,
                        "short": "ok",
                        "tooLong": "X" * 260,
                    },
                    "items": [{"id": "1", "title": "Logged item"}],
                }
            )
        )
        return 0

    if mode == "env-dump":
        keys = sorted(os.environ.keys())
        print(json.dumps({"items": [{"id": "env", "title": "env", "keys": keys}]}))
        return 0

    if mode == "secret-check":
        sec = os.environ.get("SH_SECRET_API_KEY", "")
        digest = hashlib.sha256(sec.encode("utf-8")).hexdigest()[:8]
        print(json.dumps({"items": [{"id": "sec", "title": digest}]}))
        return 0

    if mode == "secret-leak":
        sec = os.environ.get("SH_SECRET_API_KEY", "")
        print(json.dumps({"items": [{"id": "leak", "title": f"leaked {sec}"}]}))
        return 0

    if mode == "py-missing":
        sys.stderr.write("ModuleNotFoundError: No module named 'fake_pkg'\n")
        return 1

    if mode == "noise-then-json":
        print("Loading plugin cache...\nReady!\n" + json.dumps([{"id": "N-1", "title": "Noisy"}]))
        return 0

    if mode == "jsonl":
        print(json.dumps({"id": "L-1", "title": "Line one"}))
        print(json.dumps({"id": "L-2", "title": "Line two"}))
        return 0

    if mode == "empty":
        return 0

    if mode == "missing-id":
        print(json.dumps([{"id": "OK-1", "title": "Valid"}, {"title": "No ID row"}]))
        return 0

    if mode == "paged":
        if not cursor:
            print(json.dumps({"items": [{"id": "P-1", "title": "Page 1"}], "nextCursor": "c2"}))
        elif cursor == "c2":
            print(json.dumps({"items": [{"id": "P-2", "title": "Page 2"}], "nextCursor": "c2"}))
        else:
            print(json.dumps({"items": []}))
        return 0

    print(json.dumps({"error": {"code": "bad_args", "message": f"Unknown mode {mode}"}}))
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
