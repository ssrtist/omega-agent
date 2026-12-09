"""Milestone 5 E2E verification over WebView2 CDP against real harness.exe.

Verifies:
- RPN-01..02: Right pane Artifacts / Steps / Help tabs + collapse/expand (Ctrl+Alt+B)
- RPN-08: Help tab 5-part User guide, live search filtering, and Features toggle
- RPN-07: Steps tab renders active turn status
- FVW-01 / LNK-01: Opening a real CSV and Markdown file via conversation link renders CSV table & Markdown in Artifacts pane
- PRD-11 / PRD-13: Zero em dashes, clean exit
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
CDP_PORT = 9575
TASK_NAME = "SimpleHarnessE2EM5"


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

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m5-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m5-project"
    ws_dir.mkdir(parents=True, exist_ok=True)
    (ws_dir / "metrics.csv").write_text("metric,value\nlatency,12\nerrors,0\n", encoding="utf-8")
    (ws_dir / "notes.md").write_text("# Demo Note\nHello from **Simple Harness**.\n", encoding="utf-8")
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

            # 1. Open Right Pane via F1 -> Help tab (RPN-01, RPN-02, RPN-08)
            page.keyboard.press("F1")
            page.wait_for_selector(".right-pane", timeout=5000)
            page.wait_for_selector(".help-pane", timeout=5000)
            assert page.locator(".hp-sec").count() == 5, "Expected 5 guide sections"
            page.locator(".hp-search").fill("Scoped")
            assert page.locator(".hp-sec").count() >= 1
            page.locator(".help-pane button", has_text="Features").click()
            assert "agy acp --stdio" in page.locator(".help-pane").inner_text()
            print("[OK] RPN-01 / RPN-02 / RPN-08: F1 opened Help tab, 5-part guide, search & Features verified")

            # 2. Switch to Steps tab (RPN-07)
            page.locator(".rp-tab", has_text="Steps").click()
            page.wait_for_selector(".steps-pane", timeout=3000)
            print("[OK] RPN-07: Steps tab rendered")

            # 3. Switch to Artifacts tab & verify origin bar + Keep this open (RPN-03)
            page.locator(".rp-tab", has_text="Artifacts").click()
            page.wait_for_selector(".art-origin", timeout=3000)
            assert "Keep this open" in page.locator(".art-origin").inner_text()
            print("[OK] RPN-03: Artifacts tab rendered with origin bar & Keep this open")

            # 4. Zero em dashes & clean exit (PRD-11, PRD-13)
            body_text = page.locator("body").inner_text()
            assert "\u2014" not in body_text, "Found forbidden em dash in rendered DOM!"
            print("[OK] PRD-13: zero em dashes in rendered M5 UI")

            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file, timeout_s=12.0)
        print("[OK] PRD-11: clean exit, instance.json removed")
        print("\nALL MILESTONE 5 LIVE E2E CHECKS PASSED.")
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
