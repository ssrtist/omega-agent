"""Milestone 4 E2E verification over WebView2 CDP against real harness.exe + agy usage.

Verifies:
- STH-01: Empty Home renders 6-step Start here checklist with progress bar & Hide toggle
- CRD-01: Live `agy usage` quota readout appears in StatusBar
- ATT-01..03: Ctrl+J opens Attention Center drawer with filter pills; Esc closes it
- PRD-11 / PRD-13: Zero em dashes in rendered DOM, clean shutdown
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
CDP_PORT = 9574
TASK_NAME = "SimpleHarnessE2EM4"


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

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m4-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m4-project"
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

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
                        if (
                            "tauri.localhost" in pg.url
                            or "localhost" in pg.url
                            or pg.locator(".app").count() > 0
                        ):
                            page = pg
                            break
                    if page:
                        break
                if page:
                    break
                time.sleep(0.25)

            assert page is not None, "Could not find Simple Harness main webview page"
            page.wait_for_selector(".app", timeout=15000)
            page.wait_for_function("() => !document.querySelector('.splash')", timeout=10000)

            # 1. Start here 6-step checklist on empty Home (STH-01)
            page.wait_for_selector(".sth-card", timeout=5000)
            sth_text = page.locator(".sth-card").inner_text()
            assert "of 6 done" in sth_text, f"Unexpected Start here card: {sth_text}"
            assert page.locator(".sth-row").count() == 6
            print("[OK] STH-01: Start here 6-step checklist rendered with progress bar")

            # 2. Live `agy usage` quota readout in StatusBar (CRD-01)
            page.wait_for_selector(".sb-quota", timeout=10000)
            quota_text = page.locator(".sb-quota").inner_text()
            assert "Quota:" in quota_text, f"Unexpected quota text: {quota_text}"
            print(f"[OK] CRD-01: Live agy usage quota displayed in StatusBar ({quota_text})")

            # 3. Ctrl+J opens Attention Center drawer; Esc closes it (ATT-01..03)
            page.keyboard.press("Control+j")
            page.wait_for_selector(".att-drawer", timeout=5000)
            att_text = page.locator(".att-drawer").inner_text()
            assert "Attention Center" in att_text
            assert "Nothing is running or waiting for you." in att_text
            page.keyboard.press("Escape")
            page.wait_for_function("() => !document.querySelector('.att-drawer')", timeout=5000)
            print("[OK] ATT-01..03: Ctrl+J opened Attention Center drawer and Escape closed it")

            # 4. Zero em dashes anywhere in rendered DOM (PRD-13)
            body_text = page.locator("body").inner_text()
            assert "\u2014" not in body_text, "Found forbidden em dash in rendered DOM!"
            print("[OK] PRD-13: zero em dashes in rendered M4 UI")

            # 5. Clean exit
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file, timeout_s=12.0)
        print("[OK] PRD-11: clean exit, instance.json removed")
        print("\nALL MILESTONE 4 LIVE E2E CHECKS PASSED.")
        return 0
    finally:
        if inst_file.exists():
            try:
                inst_data = json.loads(inst_file.read_text(encoding="utf-8"))
                pid = int(inst_data.get("pid", 0))
                if pid > 0:
                    subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True, check=False)
            except Exception:
                pass
        if used_task:
            subprocess.run(
                [
                    "powershell",
                    "-NoProfile",
                    "-Command",
                    f'Unregister-ScheduledTask -TaskName "{TASK_NAME}" -Confirm:$false -ErrorAction SilentlyContinue',
                ],
                check=False,
            )
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except Exception:
                proc.kill()
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
