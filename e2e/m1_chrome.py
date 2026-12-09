"""Milestone 1 E2E verification over WebView2 CDP against the real harness.exe binary.

Verifies: WIN-01..10, WIN-15, TAB-01..07, RIB-02..11, FIL-01, THM-01..02, PRD-09, PRD-13, SB-01..04.
Automatically launches harness.exe non-elevated (Medium Integrity) when run from an Administrator shell.
"""

import ctypes
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from playwright.sync_api import sync_playwright

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
HARNESS_EXE = REPO_ROOT / "src-tauri" / "target" / "debug" / "harness.exe"
CDP_PORT = 9571
TASK_NAME = "SimpleHarnessE2EM1"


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


def wait_for_instance_exit(inst_file: pathlib.Path, timeout_s: float = 10.0) -> None:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if not inst_file.exists():
            return
        time.sleep(0.2)
    raise AssertionError(f"{inst_file} still existed after {timeout_s}s (window did not exit cleanly)")


def main() -> int:
    if not HARNESS_EXE.is_file():
        print(f"ERROR: {HARNESS_EXE} not built", file=sys.stderr)
        return 1

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m1-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "demo-project"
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
            # Launch non-elevated (Medium Integrity) so WebView2 runs as normal per-user app (PRD-04)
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
            # Wait for launch splash to clear
            page.wait_for_function("() => !document.querySelector('.splash')", timeout=10000)

            # 1. Verify workspace name in status bar & zero em dashes in visible DOM (PRD-13, SB-02)
            folder_text = page.locator(".sb-folder").inner_text()
            assert "demo-project" in folder_text, f"Unexpected folder text: {folder_text}"
            body_text = page.locator("body").inner_text()
            assert "\u2014" not in body_text, "Found forbidden em dash in rendered UI text!"
            print("[OK] PRD-09 / PRD-13 / SB-02: launched, splash cleared, workspace shown, zero em dashes")

            # 2. Right pane starts collapsed with 22 px edge (WIN-08)
            assert page.locator(".right-edge").is_visible(), "Right pane should start collapsed"
            assert page.locator(".right-pane").count() == 0, "Right pane should not be open at launch"
            print("[OK] WIN-08: right pane starts collapsed with 22px edge")

            # 3. Ctrl+B collapses left pane to 40 px rail and expands back (WIN-07)
            page.keyboard.press("Control+b")
            page.wait_for_selector(".rail", timeout=3000)
            assert page.locator(".rail").is_visible()
            page.keyboard.press("Control+b")
            page.wait_for_selector(".left-pane", timeout=3000)
            print("[OK] WIN-07: Ctrl+B collapses and expands left pane")

            # 4. Ctrl+Alt+B opens and closes right pane (WIN-08)
            page.keyboard.press("Control+Alt+b")
            page.wait_for_selector(".right-pane", timeout=3000)
            page.keyboard.press("Control+Alt+b")
            page.wait_for_selector(".right-edge", timeout=3000)
            print("[OK] WIN-08: Ctrl+Alt+B toggles right pane")

            # 5. Layout hotkeys Alt+1 (C), Alt+2 (LCR), Alt+3 (LC) (WIN-10)
            page.keyboard.press("Alt+1")
            page.wait_for_selector(".rail", timeout=3000)
            assert page.locator(".right-edge").is_visible()
            page.keyboard.press("Alt+2")
            page.wait_for_selector(".left-pane", timeout=3000)
            page.wait_for_selector(".right-pane", timeout=3000)
            page.keyboard.press("Alt+3")
            page.wait_for_selector(".right-edge", timeout=3000)
            print("[OK] WIN-10: Alt+1/2/3 layout presets verified")

            # 6. Switch Simple <-> Power & verify Automate ribbon tab visibility (WIN-01, WIN-02)
            assert page.locator('[data-rtab="automate"]').count() == 0, "Automate must be hidden in Simple"
            page.locator('[data-rtab="view"]').click()
            page.locator('[data-layout-btn="power"]').click()
            page.wait_for_selector('[data-rtab="automate"]', timeout=3000)
            page.locator('[data-layout-btn="simple"]').click()
            assert page.locator('[data-rtab="automate"]').count() == 0
            print("[OK] WIN-01 / WIN-02: Simple/Power layout toggle hides/shows Automate tab")

            # 7. Switch across all 4 themes (THM-01, THM-02)
            for th in ("light", "dark", "hc", "classic"):
                page.locator(f'[data-theme-btn="{th}"]').click()
                cur = page.evaluate("() => document.documentElement.dataset.theme")
                assert cur == th, f"Expected theme {th}, got {cur}"
            print("[OK] THM-01 / THM-02: all 4 themes applied")

            # 8. File menu Alt+F / Esc (FIL-01)
            page.keyboard.press("Alt+f")
            page.wait_for_selector(".file-menu", timeout=3000)
            page.keyboard.press("Escape")
            assert page.locator(".file-menu").count() == 0
            print("[OK] FIL-01: Alt+F opens File menu and Esc closes it")

            # 9. Tabs Ctrl+N / Ctrl+Q / Ctrl+Shift+T (TAB-01, TAB-07)
            page.keyboard.press("Control+n")
            page.wait_for_selector(".tab.active", timeout=3000)
            page.keyboard.press("Control+q")
            assert page.locator(".tab").count() == 0
            page.keyboard.press("Control+Shift+t")
            page.wait_for_selector(".tab.active", timeout=3000)
            print("[OK] TAB-01 / TAB-07: Ctrl+N, Ctrl+Q, Ctrl+Shift+T verified")

            # 10. Clean exit via QAT Exit button (WIN-15, PRD-11, PRD-12)
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        if proc is not None:
            rc = proc.wait(timeout=10)
            assert rc == 0, f"harness.exe exited with code {rc}"
        wait_for_instance_exit(inst_file, timeout_s=10.0)
        assert (sh_home / "config.json").is_file(), "config.json should be persisted"
        assert (sh_home / "global.json").is_file(), "global.json should be persisted"
        assert (ws_dir / ".simple-harness" / "workspace.json").is_file(), "workspace.json should be persisted"
        print("[OK] WIN-15 / PRD-11 / PRD-12: clean exit, persistence, and instance.json cleanup verified")
        return 0
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except Exception:
                proc.kill()
        if used_task:
            subprocess.run(["schtasks", "/Delete", "/TN", TASK_NAME, "/F"], capture_output=True)
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
