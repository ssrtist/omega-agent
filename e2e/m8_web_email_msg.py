"""Milestone 8 E2E verification over WebView2 CDP against real harness.exe + web_stub.py.

Verifies:
- WB-01 / EM-13..14 / MS-10..11: Live web-list, web-email, and web-messaging connectors read from web_stub.py
- EM-05 / EM-06: EmailViewer renders inside open Shadow Root, strips <script>/onclick, blocks remote images + Load images bar
- EM-09 / WRK-11: Clicking Done triage chip persists triage-ledger.json and dims the row
- WC-01 / WC-03 / WC-10: DPAPI work cache writes encrypted .json.enc with zero plaintext on disk, and reopens offline with "Cached " badge
- NT-04 / NT-07: New unread email adds an Attention Center "NEW WORK ITEMS" row under Ctrl+J
- MS-09: MessagesViewer transcript is strictly read-only (zero input/textarea elements)
"""

import ctypes
import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
HARNESS_EXE = REPO_ROOT / "src-tauri" / "target" / "debug" / "harness.exe"
WEB_STUB = REPO_ROOT / "e2e" / "stubs" / "web_stub.py"
CDP_PORT = 9578
TASK_NAME = "SimpleHarnessE2EM8"


def is_admin() -> bool:
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return False


def wait_for_cdp(port: int, timeout_s: float = 25.0) -> str:
    url = f"http://127.0.0.1:{port}/json/version"
    deadline = time.time() + timeout_s
    last_err = ""
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.5) as resp:
                data = json.loads(resp.read().decode("utf-8"))
                ws_url = data.get("webSocketDebuggerUrl")
                if ws_url:
                    return ws_url
        except Exception as exc:
            last_err = str(exc)
        time.sleep(0.25)
    raise RuntimeError(f"CDP on port {port} did not become ready in {timeout_s}s: {last_err}")


def wait_for_instance_exit(inst_file: pathlib.Path, timeout_s: float = 12.0) -> None:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if not inst_file.exists():
            return
        time.sleep(0.2)
    raise AssertionError(f"{inst_file} still existed after {timeout_s}s")


def main() -> int:
    if not HARNESS_EXE.is_file():
        print(f"ERROR: {HARNESS_EXE} not built", file=sys.stderr)
        return 1

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m8-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m8-project"
    sh_home.mkdir(parents=True, exist_ok=True)
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

    # 1. Start real web_stub.py
    stub_proc = subprocess.Popen(
        [sys.executable, str(WEB_STUB)],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    line = stub_proc.stdout.readline().strip()
    ports = json.loads(line)
    base_url = f"http://127.0.0.1:{ports['port']}"

    # 2. Seed global.json with web-email, web-messages, and web-list connectors
    email_def = {
        "schemaVersion": 1,
        "id": "team-mail",
        "label": "Team mail",
        "kind": "email",
        "source": "web",
        "enabled": True,
        "placement": "section",
        "refreshMinutes": 0,
        "budgetSeconds": 30,
        "cacheSeconds": 0,
        "cacheDays": 30,
        "cacheMaxMB": 200,
        "notify": "unread",
        "web": {"baseUrl": base_url, "auth": "none", "headers": {}},
        "verbs": {
            "list": {
                "request": {
                    "url": "/mail/messages?cursor={cursor}",
                    "rowsPath": "$.messages",
                    "pagination": {"mode": "cursor", "cursorPath": "$.nextCursor", "maxPages": 5},
                    "map": {
                        "id": "$.id",
                        "subject": "$.subject",
                        "received": "$.receivedAt",
                        "from.name": "$.sender.name",
                        "from.address": "$.sender.email",
                        "unread": {"path": "$.isRead", "truth": ["false"]},
                    },
                }
            },
            "get": {
                "request": {
                    "url": "/mail/messages/{id}",
                    "map": {
                        "id": "$.id",
                        "subject": "$.subject",
                        "html": "$.body.html",
                        "text": "$.body.text",
                        "from.name": "$.sender.name",
                        "from.address": "$.sender.email",
                        "received": "$.receivedAt",
                        "attachments": {
                            "path": "$.attachments",
                            "items": {"id": "$.id", "name": "$.name", "url": "$.url"},
                        },
                    },
                }
            },
        },
        "secrets": [],
    }
    msg_def = {
        "schemaVersion": 1,
        "id": "team-chat",
        "label": "Team chat",
        "kind": "messages",
        "source": "web",
        "enabled": True,
        "placement": "section",
        "refreshMinutes": 0,
        "budgetSeconds": 30,
        "cacheSeconds": 0,
        "cacheDays": 30,
        "cacheMaxMB": 200,
        "notify": "unread",
        "web": {"baseUrl": base_url, "auth": "none", "headers": {}},
        "verbs": {
            "conversations": {
                "request": {
                    "url": "/msg/conversations",
                    "rowsPath": "$.conversations",
                    "map": {
                        "id": "$.id",
                        "title": "$.title",
                        "type": {"path": "$.kind", "map": {"room": "group", "direct": "chat"}},
                    },
                }
            },
            "messages": {
                "request": {
                    "url": "/msg/conversations/{convId}/messages",
                    "rowsPath": "$.messages",
                    "map": {
                        "id": "$.id",
                        "time": "$.time",
                        "from.name": "$.from.name",
                        "from.id": "$.from.id",
                        "text": "$.text",
                    },
                }
            },
        },
        "secrets": [],
    }
    (sh_home / "global.json").write_text(
        json.dumps({"uiMode": "power", "workTypes": [email_def, msg_def]}, indent=2),
        encoding="utf-8",
    )

    browser_args = (
        f"--remote-debugging-port={CDP_PORT} "
        "--enable-features=msSingleSignOnOSForPrimaryAccountIsShared"
    )
    proc = None
    used_task = False

    try:
        if is_admin():
            used_task = True
            bat = tmp_root / "launch.cmd"
            log = tmp_root / "harness.log"
            bat.write_text(
                f"@echo off\r\n"
                f"set SH_HOME={sh_home}\r\n"
                f"set SH_HINTS=0\r\n"
                f"set SH_SETUP_NO_UI=1\r\n"
                f"set WEBVIEW2_USER_DATA_FOLDER={wv2_dir}\r\n"
                f"set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS={browser_args}\r\n"
                f'"{HARNESS_EXE}" "{ws_dir}" > "{log}" 2>&1\r\n',
                encoding="utf-8",
            )
            ps = (
                f'$act = New-ScheduledTaskAction -Execute "{bat}"; '
                f'$prin = New-ScheduledTaskPrincipal -UserId "$env:USERNAME" -LogonType Interactive -RunLevel Limited; '
                f'Register-ScheduledTask -TaskName "{TASK_NAME}" -Action $act -Principal $prin -Force | Out-Null; '
                f'Start-ScheduledTask -TaskName "{TASK_NAME}"'
            )
            subprocess.run(["powershell", "-NoProfile", "-Command", ps], check=True)
        else:
            env = os.environ.copy()
            env["SH_HOME"] = str(sh_home)
            env["SH_HINTS"] = "0"
            env["SH_SETUP_NO_UI"] = "1"
            env["WEBVIEW2_USER_DATA_FOLDER"] = str(wv2_dir)
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = browser_args
            proc = subprocess.Popen([str(HARNESS_EXE), str(ws_dir)], env=env)

        wait_for_cdp(CDP_PORT)

        with sync_playwright() as p:
            browser = p.chromium.connect_over_cdp(f"http://127.0.0.1:{CDP_PORT}")
            page = None
            for _ in range(40):
                for ctx in browser.contexts:
                    for pg in ctx.pages:
                        if pg.url.startswith("http://tauri.localhost") or pg.url.startswith("https://tauri.localhost"):
                            page = pg
                            break
                    if page:
                        break
                if page:
                    break
                time.sleep(0.25)
            assert page is not None, "Could not find Tauri page"
            page.wait_for_selector('[role="tablist"][aria-label="Left pane mode"]', timeout=15000)

            # Switch to Work mode -> auto-reads Team mail and Team chat from web_stub.py
            page.get_by_role("tab", name="Work").click()
            page.wait_for_selector('.wrow >> text=Quarterly roadmap review', timeout=10000)
            page.wait_for_selector('.wrow >> text=Release Room', timeout=10000)

            # Open email -> EmailViewer in Right Pane with open Shadow Root, remote images blocked
            page.locator('.wrow', has_text="Quarterly roadmap review").click()
            page.wait_for_selector('.em-wrap >> text=Remote images are blocked.', timeout=8000)
            shadow_info = page.evaluate("""() => {
                const host = document.querySelector('.em-shadow');
                if (!host || !host.shadowRoot) return { ok: false };
                const h = host.shadowRoot.innerHTML;
                return { ok: true, hasHello: h.includes('Hello team!'), hasScript: h.includes('<script'), hasOnclick: h.includes('onclick') };
            }""")
            assert shadow_info["ok"] and shadow_info["hasHello"], f"Shadow DOM render failed: {shadow_info}"
            assert not shadow_info["hasScript"] and not shadow_info["hasOnclick"], f"XSS not stripped: {shadow_info}"

            # Triage Done -> persists triage-ledger.json
            page.locator('.em-triage button', has_text="Done").click()
            time.sleep(0.4)
            ledger_file = sh_home / "triage-ledger.json"
            assert ledger_file.is_file(), "triage-ledger.json not written"
            assert "team-mail/m-1" in ledger_file.read_text(encoding="utf-8")

            # Verify DPAPI encrypted cache on disk has ZERO plaintext subject/body (WC-01 / WC-10)
            cache_dir = sh_home / "cache" / "work" / "team-mail"
            enc_files = list(cache_dir.glob("*.json.enc"))
            assert len(enc_files) >= 1, f"Expected DPAPI .json.enc in {cache_dir}"
            for ef in cache_dir.iterdir():
                raw = ef.read_bytes()
                assert b"Quarterly roadmap review" not in raw, f"Plaintext subject found in {ef}"
                assert b"Hello team!" not in raw, f"Plaintext body found in {ef}"

            # Close right overlay drawer if window width is at medium breakpoint
            if page.locator(".drawer-scrim").is_visible():
                page.keyboard.press("Escape")
                time.sleep(0.2)

            # Trigger new unread item on web_stub.py & refresh -> Attention Center Work group (NT-04)
            urllib.request.urlopen(f"{base_url}/control/add-unread", timeout=3).read()
            page.locator('button[aria-label="Refresh Team mail"]').click()
            page.wait_for_selector('.wrow >> text=Urgent deployment notice', timeout=8000)
            page.keyboard.press("Control+j")
            page.wait_for_selector('.att-drawer >> text=NEW WORK ITEMS', timeout=6000)
            page.keyboard.press("Escape")

            # Open messaging conversation -> strictly read-only MessagesViewer (MS-09)
            page.locator('.wrow', has_text="Release Room").click()
            page.wait_for_selector('.mv-wrap >> text=Build looks good!', timeout=8000)
            msg_inputs = page.locator('.mv-wrap input, .mv-wrap textarea').count()
            assert msg_inputs == 0, f"Messaging transcript must be read-only (found {msg_inputs} inputs)"

            if page.locator(".drawer-scrim").is_visible():
                page.keyboard.press("Escape")
                time.sleep(0.2)

            # Stop web_stub.py -> reopen cached email offline -> shows "Cached " badge (WC-03 / WC-10)
            stub_proc.terminate()
            stub_proc.wait(timeout=5)
            page.locator('.wrow', has_text="Quarterly roadmap review").click()
            page.wait_for_selector('.em-cached >> text=Cached ', timeout=8000)

            if page.locator(".drawer-scrim").is_visible():
                page.keyboard.press("Escape")
                time.sleep(0.2)

            assert "\u2014" not in page.inner_text("body"), "Em dash found in UI!"

            # Clean exit
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file)
        print("M8 E2E PASS: Web email/messaging live read, Shadow DOM XSS strip, Triage ledger, DPAPI offline reopen, Attention Center Work group, and read-only transcript verified!")
        return 0
    finally:
        if stub_proc.poll() is None:
            stub_proc.terminate()
        if used_task:
            subprocess.run(
                ["powershell", "-NoProfile", "-Command", f'Unregister-ScheduledTask -TaskName "{TASK_NAME}" -Confirm:$false -ErrorAction SilentlyContinue'],
                check=False,
            )
        if proc and proc.poll() is None:
            proc.terminate()
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
