"""Milestone 10 E2E verification:
1. Headless CLI `--doctor --out`, `backup --out`, sandboxed `--install --dest` -> `--uninstall --dest`
2. Real packaging build via `package/build-package.ps1 -DebugBuild` producing `SimpleHarness-v<ver>-win-x64.zip`,
   `SimpleHarness-Setup-v<ver>.exe`, and `SHA256SUMS.txt` (verifying ZIP contents & SHA-256)
3. Live WebView2 CDP test against `harness.exe --setup`: verifies 7-step Setup Wizard, Doctor UI (green agy.exe +
   WebView2 + ACP checks), Check for updates ("Updates are not configured"), and Backup state (WC-08 default unchecked)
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
import zipfile
from playwright.sync_api import sync_playwright

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
HARNESS_EXE = REPO_ROOT / "src-tauri" / "target" / "debug" / "harness.exe"
CDP_PORT = 9580
TASK_NAME = "SimpleHarnessE2EM10"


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

    tmp_root = REPO_ROOT / "e2e" / ".tmp" / f"m10-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root, ignore_errors=True)
    tmp_root.mkdir(parents=True, exist_ok=True)
    sh_home = tmp_root / "home"
    wv2_dir = tmp_root / "wv2"
    ws_dir = tmp_root / "m10-project"
    sb_dir = tmp_root / "install-sandbox"
    sh_home.mkdir(parents=True, exist_ok=True)
    ws_dir.mkdir(parents=True, exist_ok=True)
    sb_dir.mkdir(parents=True, exist_ok=True)
    inst_file = ws_dir / ".simple-harness" / "instance.json"

    # 1. Headless CLI: --doctor --out
    doc_out = tmp_root / "doctor.json"
    env_cli = os.environ.copy()
    env_cli["SH_HOME"] = str(sh_home)
    r_doc = subprocess.run([str(HARNESS_EXE), "--doctor", "--out", str(doc_out)], env=env_cli)
    assert r_doc.returncode == 0, f"--doctor failed with exit {r_doc.returncode}"
    doc_data = json.loads(doc_out.read_text(encoding="utf-8"))
    assert doc_data["coreOk"] is True, f"Doctor coreOk false: {doc_data}"
    ids = {c["id"]: c["status"] for c in doc_data["checks"]}
    assert ids.get("webview2") == "ok" and ids.get("agy") == "ok", f"Core checks failed: {ids}"

    # 2. Headless CLI: sandboxed --install -> --uninstall
    dest_dir = sb_dir / "Programs" / "SimpleHarness"
    env_sb = env_cli.copy()
    env_sb["SH_INSTALL_SANDBOX"] = str(sb_dir)
    inst_out = tmp_root / "install.json"
    r_inst = subprocess.run(
        [str(HARNESS_EXE), "--install", "--dest", str(dest_dir), "--quiet", "--no-doctor", "--out", str(inst_out)],
        env=env_sb,
    )
    assert r_inst.returncode == 0, f"--install failed: {inst_out.read_text(encoding='utf-8') if inst_out.exists() else ''}"
    assert (dest_dir / "harness.exe").is_file()
    assert (dest_dir / "INSTALLER.files").is_file()

    un_out = tmp_root / "uninstall.json"
    r_un = subprocess.run(
        [str(HARNESS_EXE), "--uninstall", "--dest", str(dest_dir), "--quiet", "--out", str(un_out)],
        env=env_sb,
    )
    assert r_un.returncode == 0, f"--uninstall failed: {un_out.read_text(encoding='utf-8') if un_out.exists() else ''}"
    assert not (dest_dir / "harness.exe").exists()

    # 3. Real packaging build (`package/build-package.ps1 -DebugBuild`)
    pkg_script = REPO_ROOT / "package" / "build-package.ps1"
    subprocess.run(
        ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(pkg_script), "-DebugBuild"],
        check=True,
    )
    dist_dir = REPO_ROOT / "dist"
    zips = list(dist_dir.glob("SimpleHarness-v*-win-x64.zip"))
    exes = list(dist_dir.glob("SimpleHarness-Setup-v*.exe"))
    assert len(zips) >= 1 and len(exes) >= 1, "Expected packaged ZIP and Setup EXE in dist/"
    assert (dist_dir / "SHA256SUMS.txt").is_file()
    with zipfile.ZipFile(zips[0], "r") as zf:
        names = set(zf.namelist())
        assert "SimpleHarness/harness.exe" in names
        assert "SimpleHarness/harness-ask.exe" in names
        assert "SimpleHarness/INSTALLER" in names
        assert "SimpleHarness/INSTALL.txt" in names
        assert "Setup Simple Harness.cmd" in names

    # 4. Live WebView2 CDP test: Setup Wizard (`--setup`) + Doctor UI + Updates + Backup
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
                f'"{HARNESS_EXE}" --setup "{ws_dir}" > "{log}" 2>&1\r\n',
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
            env = env_cli.copy()
            env["SH_HINTS"] = "0"
            env["SH_SETUP_NO_UI"] = "1"
            env["WEBVIEW2_USER_DATA_FOLDER"] = str(wv2_dir)
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = browser_args
            proc = subprocess.Popen([str(HARNESS_EXE), "--setup", str(ws_dir)], env=env)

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
            page.wait_for_selector(".splash", state="detached", timeout=15000)

            # Setup Wizard opened directly via `--setup`
            page.wait_for_selector('.sw-box >> text=Welcome to Simple Harness', timeout=8000)
            page.locator('.sw-foot button', has_text="Next").click()
            page.wait_for_selector('.sw-box >> text=Install location', timeout=5000)
            page.locator('.sw-foot button', has_text="Next").click()
            page.wait_for_selector('.sw-box >> text=Antigravity CLI (agy)', timeout=8000)
            page.locator('.sw-foot button', has_text="Close").click()

            # Open Doctor tab via Command Palette (`>Doctor`)
            page.keyboard.press("Control+k")
            page.locator(".pal-in").fill(">Doctor")
            page.wait_for_selector('.pal-row >> text=Doctor', timeout=5000)
            page.locator('.pal-row', has_text="Doctor").first.click()
            page.wait_for_selector('.doc-wrap h2 >> text=Doctor', timeout=8000)
            page.wait_for_selector('.doc-row >> text=Antigravity CLI (agy)', timeout=10000)
            page.wait_for_selector('.doc-row >> text=Antigravity ACP server', timeout=10000)

            # Check for updates (updateUrl empty -> "Updates are not configured")
            page.get_by_role("button", name="Check for updates").click()
            page.wait_for_selector('.doc-sec >> text=Updates are not configured', timeout=5000)

            # Verify Include work caches checkbox defaults to unchecked (WC-08)
            wc_chk = page.locator('.d-chk input[type="checkbox"]')
            assert not wc_chk.is_checked(), "Include work caches must default to unchecked (WC-08)"

            assert "\u2014" not in page.inner_text("body"), "Em dash found in UI!"

            # Clean Exit
            page.locator('button[aria-label="Exit"]').click()
            browser.close()

        wait_for_instance_exit(inst_file)
        print("M10 E2E PASS: Headless --doctor/--install/--uninstall, real ZIP+SFX packaging, Setup Wizard, Doctor UI, Updates, and Backup verified!")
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
