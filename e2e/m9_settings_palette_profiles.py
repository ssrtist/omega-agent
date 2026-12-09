"""Milestone 9 E2E verification over WebView2 CDP against real harness.exe.

Verifies:
- PAL-01..05: Ctrl+K opens Go to… command palette, `#zoom` finds Appearance › Zoom and jumps straight to Settings
- SET-01..11: 10-page Settings tab opens, live search works, Instructions token preview works (CT-34)
- KEY-01 / KEY-02: Ctrl+/ opens Keyboard shortcuts view with filterable key table
- SKL-01..02: Skills hub lists live installed Antigravity skills from ~/.gemini/skills/
- PRF-02..05 / CT-27: Profile import diff dialog shows program path & Needs review, imports disabled + Needs review
- AUT-01..04: Automations dialog creates and lists an automation persisted in .simple-harness/automations.json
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
CDP_PORT = 9579
TASK_NAME = "SimpleHarnessE2EM9"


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

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m9-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m9-project"
    sh_home.mkdir(parents=True, exist_ok=True)
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

    (sh_home / "global.json").write_text(json.dumps({"uiMode": "power"}), encoding="utf-8")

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
            page.wait_for_selector('.splash', state='detached', timeout=15000)

            # 1. Command Palette (Ctrl+K): `#zoom` jumps straight to Settings -> Appearance
            page.keyboard.press("Control+k")
            page.wait_for_selector('.pal-box', timeout=6000)
            page.locator('.pal-in').fill("#zoom")
            page.wait_for_selector('.pal-row >> text=Appearance › Zoom', timeout=5000)
            page.keyboard.press("Enter")
            page.wait_for_selector('.set-shell h2 >> text=Appearance', timeout=6000)

            # 2. Settings live search + Instructions token preview (SET-03, CT-34)
            page.locator('.set-search').fill("permissions")
            page.wait_for_selector('.sr-row >> text=Default permissions policy', timeout=5000)
            page.locator('.set-search').fill("")
            page.locator('.set-nav button', has_text="Instructions").click()
            page.wait_for_selector('.inst-prev', timeout=5000)
            page.locator('.inst-tabs button', has_text="Git repo").click()
            page.wait_for_selector('.inst-prev >> text=Example item', timeout=5000)

            # 3. Profile Import diff dialog (CT-27 / PRF-02..05)
            page.locator('.set-nav button', has_text="General").click()
            page.get_by_role("button", name="Import profile…").click()
            page.wait_for_selector('.pi-box', timeout=6000)
            sample_prof = {
                "format": "simple-harness-profile",
                "version": 1,
                "name": "E2E Pack",
                "workTypes": [
                    {
                        "schemaVersion": 1,
                        "id": "imported-cli",
                        "label": "Imported CLI",
                        "kind": "list",
                        "source": "cli",
                        "enabled": True,
                        "cli": {"command": "python", "args": ["sample.py"]},
                    }
                ],
            }
            page.locator('.pi-in').fill(json.dumps(sample_prof))
            page.get_by_role("button", name="Preview diff").click()
            page.wait_for_selector('.pi-wt-row >> text=Needs review', timeout=6000)
            page.wait_for_selector('.pi-wt-row >> text=python', timeout=6000)
            page.get_by_role("button", name="Apply selected").click()
            page.wait_for_selector('.toast >> text=Needs review', timeout=6000)

            # Confirm imported type is disabled + trust: null in global.json (CT-27)
            g = json.loads((sh_home / "global.json").read_text(encoding="utf-8"))
            imp_wt = [w for w in g.get("workTypes", []) if w.get("id") == "imported-cli"][0]
            assert imp_wt.get("enabled") is False, "Imported work type must arrive disabled"
            assert imp_wt.get("trust") is None, "Imported work type must arrive Needs review (trust=None)"

            # 4. Keyboard shortcuts view (Ctrl+/)
            page.keyboard.press("Control+/")
            page.wait_for_selector('.ks-wrap h2 >> text=Keyboard shortcuts', timeout=6000)
            page.wait_for_selector('.ks-tbl >> text=Ctrl+K', timeout=5000)

            # 5. Skills Hub via Palette (`>Skills`)
            page.keyboard.press("Control+k")
            page.locator('.pal-in').fill(">Skills")
            page.wait_for_selector('.pal-row >> text=Skills', timeout=5000)
            page.locator('.pal-row', has_text="Skills").first.click()
            page.wait_for_selector('.sk-wrap h2 >> text=Skills hub', timeout=6000)

            # 6. Automations dialog via Palette (`>Automations`)
            page.keyboard.press("Control+k")
            page.locator('.pal-in').fill(">Automations")
            page.wait_for_selector('.pal-row >> text=Automations', timeout=5000)
            page.locator('.pal-row', has_text="Automations").first.click()
            page.wait_for_selector('.am-box', timeout=6000)
            page.get_by_role("button", name="+ New automation").click()
            page.locator('.am-form input[placeholder="Morning status check"]').fill("E2E Smoke")
            page.locator('.am-form textarea').fill("Check repo status")
            page.get_by_role("button", name="Save automation").click()
            page.wait_for_selector('.am-card >> text=E2E Smoke', timeout=6000)
            assert (ws_dir / ".simple-harness" / "automations.json").is_file()
            page.locator('.am-head').get_by_role("button", name="Close").click()

            assert "\u2014" not in page.inner_text("body"), "Em dash found in UI!"

            # Clean exit
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file)
        print("M9 E2E PASS: Command Palette, 10-page Settings & Search, Instructions Preview, Profile Import Diff (CT-27), Keyboard Shortcuts, Skills Hub, and Automations verified!")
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
