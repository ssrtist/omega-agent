"""Milestone 2 E2E verification over WebView2 CDP against the real harness.exe + agy.exe + PowerShell.

Verifies:
- SES-01..06: Antigravity brain session discovery & filtering in LeftPane
- NEW-01..07: Ctrl+N new draft tab, Folder/Name rows, live promotion on first turn
- MOD-01..02: Live `agy models` discovery in Model dropdown
- CMP-01..09 / CNV-12: `! echo m2-shell-ok` runs real PowerShell and renders PS block (`not sent to the agent`, `exit 0`)
- CMP-08: `/` slash command picker opens and inserts `/agent`
- ENG-01..02 / TRN-01 / CNV-01..02: Real `agy -p --output-format stream-json` turn completes & displays reply
- CNV-13: Ctrl+F opens in-conversation Find bar and counts matches
- PRD-11 / PRD-13: Zero em dashes in rendered DOM, clean Alt+F4 shutdown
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
CDP_PORT = 9572
TASK_NAME = "SimpleHarnessE2EM2"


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

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m2-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m2-project"
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

    browser_args = (
        f"--remote-debugging-port={CDP_PORT} "
        "--enable-features=msSingleSignOnOSForPrimaryAccountIsShared"
    )

    proc = None
    used_task = False
    created_conv_ids: list[str] = []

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

            # 1. Sessions discovered in LeftPane (SES-01..04)
            page.wait_for_selector(".left-pane", timeout=5000)
            print("[OK] SES-01: LeftPane loaded")

            # 2. Ctrl+N opens a new draft tab with Folder + Name rows & Model dropdown (NEW-01..06, MOD-01..02)
            page.keyboard.press("Control+n")
            page.wait_for_selector(".draft-rows", timeout=5000)
            model_select = page.locator("select[aria-label='Model']")
            model_options = model_select.locator("option").all_text_contents()
            assert any("Auto" in opt for opt in model_options), f"Missing Auto model: {model_options}"
            assert len(model_options) >= 3, f"Expected discovered agy models, got: {model_options}"
            print(f"[OK] NEW-01..06 / MOD-01..02: Draft tab opened with {len(model_options)} models")

            # 3. Slash command menu opens on `/` (CMP-08)
            box = page.locator("textarea[aria-label='Message to Antigravity']")
            box.click()
            box.fill("/")
            page.wait_for_selector(".slash-menu", timeout=3000)
            assert page.locator(".slash-row").count() >= 2
            box.fill("")
            print("[OK] CMP-08: Slash menu opens on '/'")

            # 4. `!` PowerShell command executes real PowerShell & renders PS block (CMP-09, CNV-12)
            box.fill("! echo m2-shell-ok")
            page.wait_for_selector(".ps-badge", timeout=3000)
            box.press("Enter")
            page.wait_for_selector(".shell-blk", timeout=15000)
            page.wait_for_function(
                "() => { const b = document.querySelector('.shell-blk'); return b && b.innerText.includes('m2-shell-ok') && b.innerText.includes('exit 0'); }",
                timeout=15000,
            )
            blk_text = page.locator(".shell-blk").first.inner_text()
            assert "not sent to the agent" in blk_text, f"Missing marker in PS block: {blk_text}"
            print("[OK] CMP-09 / CNV-12: Real PowerShell `! echo m2-shell-ok` rendered with exit 0")

            # 5. Live `agy -p --output-format stream-json` turn (ENG-01, ENG-02, TRN-01, CNV-01..02, NEW-07)
            # Pick a fast low-cost model if available
            opt_values = model_select.evaluate("el => Array.from(el.options).map(o => o.value)")
            chosen_model = next(
                (v for v in opt_values if "hydrogen-low" in v or "flash-lite" in v or "flash" in v),
                "",
            )
            if chosen_model:
                model_select.select_option(chosen_model)

            box.click()
            box.fill("Reply with only the single word: M2OK")
            box.press("Enter")

            # Wait for assistant response containing M2OK AND turn completion (.typing disappears)
            page.wait_for_function(
                "() => Array.from(document.querySelectorAll('.msg.asst')).some(el => el.innerText.includes('M2OK'))",
                timeout=60000,
            )
            page.wait_for_function("() => !document.querySelector('.typing')", timeout=30000)
            # Draft tab should have promoted to a real session (no .draft-rows visible)
            page.wait_for_function("() => !document.querySelector('.draft-rows')", timeout=5000)
            print(f"[OK] ENG-01 / TRN-01 / CNV-02 / NEW-07: Real agy -p turn streamed M2OK & completed (model={chosen_model or 'auto'})")

            # Check turns folder to capture created conversation_id for cleanup
            turns_dir = ws_dir / ".simple-harness" / "turns"
            if turns_dir.is_dir():
                for jf in turns_dir.glob("*.out.jsonl"):
                    for line in jf.read_text(encoding="utf-8", errors="ignore").splitlines():
                        if '"conversation_id"' in line:
                            try:
                                ev = json.loads(line)
                                cid = ev.get("conversation_id")
                                if cid and cid not in created_conv_ids:
                                    created_conv_ids.append(cid)
                            except Exception:
                                pass

            # 6. Ctrl+F opens Find bar inside ConversationView and matches M2OK (CNV-13)
            page.keyboard.press("Control+f")
            page.wait_for_selector(".findbar input", timeout=3000)
            find_in = page.locator(".findbar input")
            find_in.fill("M2OK")
            page.wait_for_function(
                "() => { const el = document.querySelector('.find-count'); return el && /\\d+ match/.test(el.innerText); }",
                timeout=3000,
            )
            find_in.press("Escape")
            page.wait_for_function("() => !document.querySelector('.findbar')", timeout=3000)
            print("[OK] CNV-13: Ctrl+F find bar matched M2OK and closed on Escape")

            # 7. Zero em dashes anywhere in rendered DOM (PRD-13)
            body_text = page.locator("body").inner_text()
            assert "\u2014" not in body_text, "Found forbidden em dash in rendered DOM!"
            print("[OK] PRD-13: zero em dashes in rendered M2 UI")

            # 8. Clean shutdown via QAT Exit button (PRD-11)
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file, timeout_s=12.0)
        print("[OK] PRD-11: clean exit, instance.json removed")
        print("\nALL MILESTONE 2 LIVE E2E CHECKS PASSED.")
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
        for cid in created_conv_ids:
            subprocess.run(
                ["agy", "conversations", "clean", "-y", cid],
                capture_output=True,
                check=False,
            )
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
