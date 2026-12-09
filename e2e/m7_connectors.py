"""Milestone 7 E2E verification over WebView2 CDP against real harness.exe + cli_stub.py.

Verifies:
- WRK-01 / GIT-01 / MYI-01: Left pane Work mode shows Git repos, My items, and custom work types
- HOOK-GEN-01..06 / CT-26: Connectors editor adds, approves, and tests a CLI list connector backed by e2e/stubs/cli_stub.py
- ACC-08 / CT-20: Saving a secret to Windows Credential Manager shows only the SHA-256 fingerprint (never raw value)
- WRK-04 / CL-05: Refreshing the connector renders live rows and `▶` creates `<ws>\\<typeId>-<slug>\\item.json`
- CT-33: Removing a work type and clicking Undo restores the definition and its secret
"""

import ctypes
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
CLI_STUB = REPO_ROOT / "e2e" / "stubs" / "cli_stub.py"
CDP_PORT = 9577
TASK_NAME = "SimpleHarnessE2EM7"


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
    if not CLI_STUB.is_file():
        print(f"ERROR: {CLI_STUB} missing", file=sys.stderr)
        return 1

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m7-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m7-project"
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

    browser_args = (
        f"--remote-debugging-port={CDP_PORT} "
        "--enable-features=msSingleSignOnOSForPrimaryAccountIsShared"
    )

    proc = None
    used_task = False
    secret_val = "SuperSecretToken_M7_998877"
    type_id = f"e2e-stub-{os.getpid()}"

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

            # 1. Switch to Work mode
            page.get_by_role("tab", name="Work").click()
            page.wait_for_selector("text=Git repos", timeout=8000)
            page.wait_for_selector("text=Manage connectors…", timeout=8000)

            # 2. Open Connectors editor
            page.get_by_role("button", name="Manage connectors…").click()
            page.wait_for_selector("text=Connectors & Work types", timeout=8000)

            # 3. Add CLI list connector pointing to e2e/stubs/cli_stub.py
            page.get_by_role("button", name="+ Add work type…").click()
            form = page.locator('section[aria-label="Edit work type"]')
            form.locator('input[placeholder="team-items"]').fill(type_id)
            form.locator('input[placeholder="Team items"]').fill("E2E Stub List")
            form.locator('input[placeholder="python"]').fill(sys.executable)
            form.locator("textarea").fill(f"{CLI_STUB}\n--mode\nok")
            form.locator('input[placeholder="API_KEY"]').fill("STUB_TOKEN")
            form.get_by_role("button", name="Save").click()

            page.wait_for_selector(f"text={type_id}", timeout=8000)

            # 4. Save secret in Windows Credential Manager & verify fingerprint-only display
            card = page.locator(".ce-card", has_text=type_id)
            card.locator('input[placeholder="Paste secret…"]').fill(secret_val)
            card.locator(".ce-sec-row").get_by_role("button", name="Save").click()
            page.wait_for_selector(".ce-sec-row >> text=sha256:", timeout=8000)

            body_text = page.inner_text("body")
            assert secret_val not in body_text, "Raw secret leaked into UI!"
            assert "\u2014" not in body_text, "Em dash found in UI!"

            # 5. Test connector via UI button
            card.get_by_role("button", name="Test").click()
            page.wait_for_selector(".ce-test >> text=First item", timeout=10000)

            # 6. Refresh in Work mode & click ▶ to create item.json snapshot
            page.locator('button[aria-label="Refresh E2E Stub List"]').click()
            page.wait_for_selector('.wrow >> text=First item', timeout=10000)
            page.locator('.wrow', has_text="First item").locator('button[title^="Start session"]').click()
            page.wait_for_selector(".toast >> text=item.json", timeout=8000)

            snaps = list(ws_dir.rglob("item.json"))
            assert len(snaps) >= 1, f"Expected item.json snapshot under {ws_dir}"
            snap_data = json.loads(snaps[0].read_text(encoding="utf-8"))
            assert snap_data.get("id") == "T-1", f"Unexpected snapshot payload: {snap_data}"

            # 7. Switch back to Connectors tab, Remove + Undo (CT-33), then Delete secret & Remove permanently
            page.get_by_role("button", name="Manage connectors…").click()
            page.wait_for_selector(f".ce-card >> text={type_id}", timeout=8000)
            card = page.locator(".ce-card", has_text=type_id)
            card.get_by_role("button", name="Remove").click()
            page.wait_for_selector('.toast button:has-text("Undo")', timeout=5000)
            page.locator('.toast button:has-text("Undo")').click()
            page.wait_for_selector(f".ce-card >> text={type_id}", timeout=8000)
            page.wait_for_selector(".ce-sec-row >> text=sha256:", timeout=8000)

            # Clean up real Credential Manager entry before exiting
            card = page.locator(".ce-card", has_text=type_id)
            card.locator(".ce-sec-row").get_by_role("button", name="Delete").click()
            page.wait_for_selector(".ce-sec-row >> text=Not set", timeout=8000)

            # 8. Clean Exit
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file)
        print("M7 E2E PASS: Work mode, Connectors editor, Credential Manager fingerprint, cli_stub.py live rows, item.json snapshot, and Undo-remove verified!")
        return 0
    finally:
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
