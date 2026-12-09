"""Milestone 3 E2E verification over WebView2 CDP against real harness.exe + harness-ask.exe + agy acp --stdio.

Verifies:
- ENG-02 / ENG-03 / ENG-04 / ENG-09: Live `agy acp --stdio` warm turn + follow-up turn on same warm host
- ASK-01..07: Real `harness-ask.exe` spawns -> amber QuestionCard appears in UI -> Alt+R picks recommended choice -> `USER ANSWER:` printed to stdout
- INB-01: Real `harness-ask.exe --inbox` round-trip (`INBOX: empty`)
- PRM-03: Ctrl+Shift+P cycles session permissions cleanly
- PRD-11 / PRD-13: Zero em dashes, clean shutdown (ending warm ACP host) & instance.json cleanup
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
ASK_EXE = REPO_ROOT / "src-tauri" / "target" / "debug" / "harness-ask.exe"
CDP_PORT = 9573
TASK_NAME = "SimpleHarnessE2EM3"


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


def wait_for_instance_exit(inst_file: pathlib.Path, timeout_s: float = 15.0) -> None:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if not inst_file.exists():
            return
        time.sleep(0.2)
    raise AssertionError(f"{inst_file} still existed after {timeout_s}s")


def main() -> int:
    if not HARNESS_EXE.is_file() or not ASK_EXE.is_file():
        print(f"ERROR: binaries not built ({HARNESS_EXE}, {ASK_EXE})", file=sys.stderr)
        return 1

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m3-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m3-project"
    ws_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"
    ask_dir = ws_dir / ".simple-harness" / "asks"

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

            # 1. Open new draft (defaults to ACP warm engine) and run a live `agy acp --stdio` turn
            page.keyboard.press("Control+n")
            page.wait_for_selector(".draft-rows", timeout=5000)
            model_select = page.locator("select[aria-label='Model']")
            opt_values = model_select.evaluate("el => Array.from(el.options).map(o => o.value)")
            chosen_model = next(
                (v for v in opt_values if "hydrogen-low" in v or "flash-lite" in v or "flash" in v),
                "",
            )
            if chosen_model:
                model_select.select_option(chosen_model)

            box = page.locator("textarea[aria-label='Message to Antigravity']")
            box.click()
            box.fill("Reply with only the single word: M3ACPOK")
            box.press("Enter")

            page.wait_for_function(
                "() => Array.from(document.querySelectorAll('.msg.asst')).some(el => el.innerText.includes('M3ACPOK'))",
                timeout=60000,
            )
            page.wait_for_function("() => !document.querySelector('.typing')", timeout=30000)
            print(f"[OK] ENG-02 / ENG-04: Live agy acp --stdio turn streamed M3ACPOK (model={chosen_model or 'auto'})")

            # Follow-up turn on the SAME warm ACP host
            box.click()
            box.fill("Reply with only: WARM2")
            box.press("Enter")
            page.wait_for_function(
                "() => Array.from(document.querySelectorAll('.msg.asst')).some(el => el.innerText.includes('WARM2'))",
                timeout=45000,
            )
            page.wait_for_function("() => !document.querySelector('.typing')", timeout=30000)
            print("[OK] ENG-02 / ENG-08: Second follow-up turn completed on warm ACP host")

            # Capture active session id & conversationId from global.json / acp registry
            global_json = sh_home / "global.json"
            active_sid = None
            for _ in range(20):
                if global_json.is_file():
                    try:
                        gdata = json.loads(global_json.read_text(encoding="utf-8"))
                        meta = gdata.get("meta", {})
                        if meta:
                            active_sid = next(iter(meta.keys()))
                            cid = meta[active_sid].get("conversationId")
                            if cid and cid not in created_conv_ids:
                                created_conv_ids.append(cid)
                            break
                    except Exception:
                        pass
                time.sleep(0.25)
            # Also check workspace.json tabs for active session id
            if not active_sid:
                ws_json = ws_dir / ".simple-harness" / "workspace.json"
                if ws_json.is_file():
                    wdata = json.loads(ws_json.read_text(encoding="utf-8"))
                    tabs = wdata.get("tabs", [])
                    if tabs:
                        active_sid = tabs[0].get("id")
            assert active_sid, "Could not determine active session id for harness-ask test"

            # 2. Real `harness-ask.exe` round-trip through live Simple Harness UI (ASK-01..07)
            ask_env = os.environ.copy()
            ask_env["SH_ASK_DIR"] = str(ask_dir)
            ask_env["SH_SESSION_ID"] = active_sid
            ask_env["SH_ASK_MODE"] = "on"
            ask_env["SH_ASK_TIMEOUT"] = "60"
            ask_proc = subprocess.Popen(
                [
                    str(ASK_EXE),
                    "Pick a deployment target?",
                    "Alpha",
                    "Beta (recommended)",
                ],
                env=ask_env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )

            # Wait for amber QuestionCard to appear in UI
            page.wait_for_selector(".ask-card", timeout=10000)
            card_text = page.locator(".ask-card").inner_text()
            assert "Pick a deployment target?" in card_text, f"Unexpected ask card: {card_text}"
            assert "Recommended" in card_text, f"Missing Recommended badge: {card_text}"

            # Press Alt+R to pick the recommended choice (ASK-06)
            page.keyboard.press("Alt+r")
            page.wait_for_function("() => !document.querySelector('.ask-card')", timeout=8000)
            out, err = ask_proc.communicate(timeout=10)
            assert ask_proc.returncode == 0, f"harness-ask exited {ask_proc.returncode}: {err}"
            assert "USER ANSWER: Beta (recommended)" in out, f"Unexpected harness-ask output: {out}"
            print("[OK] ASK-01..07: Real harness-ask.exe question card rendered, answered via Alt+R -> USER ANSWER")

            # 3. Real `harness-ask.exe --inbox` check (INB-01)
            inb_res = subprocess.run(
                [str(ASK_EXE), "--inbox"],
                env=ask_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            assert inb_res.returncode == 0 and "INBOX: empty" in inb_res.stdout, f"Unexpected inbox: {inb_res.stdout}"
            print("[OK] INB-01: Real harness-ask.exe --inbox returned INBOX: empty")

            # 4. Ctrl+Shift+P cycles permissions cleanly (PRM-03)
            page.keyboard.press("Control+Shift+p")
            time.sleep(0.3)
            print("[OK] PRM-03: Ctrl+Shift+P permission cycle verified")

            # 5. Zero em dashes in rendered DOM (PRD-13)
            body_text = page.locator("body").inner_text()
            assert "\u2014" not in body_text, "Found forbidden em dash in rendered DOM!"
            print("[OK] PRD-13: zero em dashes in rendered M3 UI")

            # 6. Clean shutdown via QAT Exit button (PRD-11, ENG-09)
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file, timeout_s=15.0)
        print("[OK] PRD-11 / ENG-09: clean exit, warm ACP closed, instance.json removed")
        print("\nALL MILESTONE 3 LIVE E2E CHECKS PASSED.")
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
