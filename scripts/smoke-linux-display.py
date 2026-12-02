#!/usr/bin/env python3
"""Exercise native X11 and nested Weston Wayland against an isolated Xvfb.

Run: xvfb-run -a \
    python scripts/smoke-linux-display.py --bin /path/to/koral --evidence /tmp/evidence

Requires Xvfb, Weston, xwd and Pillow. Does not touch a real desktop/profile.
Software-rendered compositor results are not hardware GPU benchmarks.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess as sp
import tempfile
import time

from PIL import Image


def wait_for(predicate, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.05)
    raise RuntimeError("timed out waiting for smoke predicate")


def capture(evidence, name, env, require_fixture=False):
    raw = sp.check_output(["xwd", "-root", "-silent"], env=env, timeout=5)
    # xwd can write either padded 24-bit BGR or 32-bit BGRX for a 24-bit ZPixmap.
    header = struct.unpack(">25I", raw[:100])
    size, version, fmt, depth, width, height, offset, order = header[:8]
    bits, stride = header[11:13]
    colors = header[19]
    if (version, fmt, depth, offset, order) != (7, 2, 24, 0, 0) or bits not in (24, 32):
        raise RuntimeError(f"unsupported XWD fixture format: {header}")
    if header[14:17] != (0xFF0000, 0xFF00, 0xFF):
        raise RuntimeError(f"unexpected XWD channel masks: {header}")
    image = Image.frombytes("RGB", (width, height), raw[size + colors * 12:],
                            "raw", "BGR" if bits == 24 else "BGRX", stride, 1)
    if all(lo == hi for lo, hi in image.getextrema()):
        raise RuntimeError("blank display capture")
    if require_fixture:
        # Distinct truecolor swatch drawn by the terminal itself; Weston
        # background and decorations alone cannot satisfy this assertion.
        pixels = sum(count for count, color in image.getcolors(width * height)
                     if all(abs(a - b) <= 12 for a, b in zip(color, (17, 197, 113))))
        if pixels < 200:
            raise RuntimeError(f"{name}: terminal color fixture not rendered ({pixels} pixels)")
    image.save(evidence / f"{name}.png")


def smoke(binary, evidence, backend):
    # Xvfb is started by the caller; Weston runs nested on its private X display.
    outer = os.environ.copy()
    if not outer.get("DISPLAY") or outer["DISPLAY"] in (":0", ":1", ":0.0", ":1.0"):
        raise RuntimeError("refusing a real or missing X display; use xvfb-run -a")
    with tempfile.TemporaryDirectory(prefix="koral-display-") as temp:
        profile = Path(temp)
        runtime = profile / "runtime"
        runtime.mkdir(mode=0o700)
        env = outer | {
            "HOME": str(profile / "home"), "XDG_CONFIG_HOME": str(profile / "config"),
            "XDG_CACHE_HOME": str(profile / "cache"), "XDG_STATE_HOME": str(profile / "state"),
            "XDG_RUNTIME_DIR": str(runtime), "KORAL_SHELL": "/usr/bin/bash",
            "LIBGL_ALWAYS_SOFTWARE": "1", "XDG_SESSION_TYPE": backend,
            "KORAL_FRAME_LOG": str(evidence / f"{backend}-frames.log"),
            "KORAL_FRAME_LOG_ALL": "1",
        }
        Path(env["HOME"]).mkdir()
        for key in ("WAYLAND_DISPLAY", "KORAL_SOCKET", "WINIT_UNIX_BACKEND",
                    "KORAL_SHELL_INTEGRATION"):
            env.pop(key, None)
        weston = None
        app = None
        result = None
        try:
            frame_log = evidence / f"{backend}-frames.log"
            frame_log.unlink(missing_ok=True)
            if backend == "wayland":
                socket = "wayland-koral-smoke"
                with (evidence / "weston-stderr.log").open("wb") as log:
                    weston = sp.Popen(
                        ["weston", "--backend=x11", "--renderer=pixman",
                         f"--socket={socket}", "--width=1280", "--height=800",
                         "--no-config", "--idle-time=0",
                         f"--log={evidence / 'weston.log'}"],
                        env=env, stdout=log, stderr=sp.STDOUT)
                    def weston_ready():
                        if weston.poll() is not None:
                            raise RuntimeError(f"Weston exited with {weston.returncode}")
                        return (runtime / socket).is_socket()

                    wait_for(weston_ready)
                env["WAYLAND_DISPLAY"] = socket
                env.pop("DISPLAY", None)  # Force Wayland; no X11 fallback.
            with (evidence / f"{backend}-app.log").open("wb") as log:
                app = sp.Popen([str(binary), "--class", f"koral-smoke-{backend}"],
                               cwd=env["HOME"], env=env, stdout=log, stderr=sp.STDOUT)
            socket = runtime / f"koral-{app.pid}.sock"
            env["KORAL_SOCKET"] = str(socket)

            def ctl(*args, check=True):
                return sp.run([str(binary), "ctl", "--socket", str(socket), *args],
                              env=env, capture_output=True, text=True, timeout=5, check=check)

            def ready():
                if app.poll() is not None:
                    raise RuntimeError(f"Koral exited with {app.returncode}")
                if not socket.is_socket():
                    return False
                response = ctl("list", "--json", check=False)
                if response.returncode == 0:
                    model = json.loads(response.stdout)
                    return model if model.get("tabs") else False
                return False

            wait_for(ready)
            # Give the integrated Bash prompt a chance to initialize.
            time.sleep(0.4)
            command = r"printf 'KORAL_LINUX_%s\n\033[48;2;17;197;113m%32s\033[0m\n' 'SMOKE_OK' ''"
            ctl("send-text", command + "\r")

            def completed():
                blocks = json.loads(ctl("list-blocks", "--json").stdout)["blocks"]
                (evidence / f"{backend}-last-blocks.json").write_text(json.dumps(blocks, indent=2) + "\n")
                for block in blocks:
                    if block.get("status") != 0:
                        continue
                    output = json.loads(ctl("get-block-output", "--block", str(block["id"]), "--json").stdout)
                    if "KORAL_LINUX_SMOKE_OK" in output["output"]:
                        if block.get("command") != command:
                            raise RuntimeError(f"incorrect shell command metadata: {block}")
                        return block
                return None

            block = wait_for(completed)
            output = json.loads(ctl("get-block-output", "--block", str(block["id"]), "--json").stdout)
            if "KORAL_LINUX_SMOKE_OK" not in output["output"]:
                raise RuntimeError(f"unexpected command output: {output}")
            time.sleep(0.3)
            capture(evidence, f"{backend}-terminal", outer, require_fixture=True)
            # Send an explicit continuation line over the real PTY. Metadata
            # alone is insufficient: output reuse must exclude the echoed
            # command and secondary prompt.
            multiline = "printf '%s\\n' 'KORAL_MULTI_ALPHA\nKORAL_MULTI_BETA'"
            ctl("send-text", multiline.replace("\n", "\r") + "\r")

            def find_block(command_text, finished):
                blocks = json.loads(ctl("list-blocks", "--json").stdout)["blocks"]
                (evidence / f"{backend}-last-blocks.json").write_text(json.dumps(blocks, indent=2) + "\n")
                return next((b for b in blocks if b.get("command") == command_text
                             and (b.get("status") is not None) == finished), None)

            multi = wait_for(lambda: find_block(multiline, True))
            multi_output = json.loads(ctl("get-block-output", "--block",
                                          str(multi["id"]), "--json").stdout)
            assert multi["status"] == 0 and multi_output["output"] == (
                "KORAL_MULTI_ALPHA\nKORAL_MULTI_BETA"), multi_output
            # D is emitted before the next prompt, not after Readline has
            # initialized. Wait for a new block before sending another line.
            wait_for(lambda: any(b["id"] > multi["id"] and b.get("command") is None
                                 for b in json.loads(ctl("list-blocks", "--json").stdout)["blocks"]))
            time.sleep(0.2)
            sleeping = "printf 'KORAL_INTERRUPT_READY\\n'; sleep 30"
            ctl("send-text", sleeping + "\r")
            running = wait_for(lambda: find_block(sleeping, False))
            wait_for(lambda: "KORAL_INTERRUPT_READY" in json.loads(ctl(
                "get-block-output", "--block", str(running["id"]), "--json").stdout)["output"])
            ctl("send-text", "\x03")
            interrupted = wait_for(lambda: find_block(sleeping, True))
            assert interrupted["status"] == 130, interrupted
            ctl("split", "right")
            split = json.loads(ctl("list", "--json").stdout)
            assert len(split["tabs"][0]["panes"]) == 2, split
            ctl("save-session", "linux-smoke")
            ctl("open-settings")
            settings = json.loads(ctl("list", "--json").stdout)
            assert settings["tabs"][-1]["kind"] == "settings", settings
            time.sleep(0.3)
            capture(evidence, f"{backend}-settings", outer)
            frames = [line for line in frame_log.read_text().splitlines() if line.startswith("frame ")]
            if len(frames) < 2:
                raise RuntimeError(f"{backend}: insufficient actual app frame evidence")
            result = {"backend": backend, "output": output, "split": split,
                      "multiline": multi_output, "interruptStatus": interrupted["status"],
                      "settings": settings, "frameSamples": len(frames),
                      "sha256": hashlib.sha256(binary.read_bytes()).hexdigest()}
            # Close through Koral's own control path, not SIGKILL.
            for _ in settings["tabs"]:
                ctl("close-tab")
            app.wait(timeout=5)
            if app.returncode != 0 or socket.exists():
                raise RuntimeError("Koral did not cleanly close its socket")
            result["shutdownVerified"] = True
        finally:
            if app is not None and app.poll() is None:
                app.terminate()
                try:
                    app.wait(timeout=2)
                except sp.TimeoutExpired:
                    app.kill()
                    app.wait()
            if weston is not None and weston.poll() is None:
                weston.terminate()
                try:
                    weston.wait(timeout=5)
                except sp.TimeoutExpired:
                    weston.kill()
                    weston.wait()
        return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", required=True, type=Path)
    parser.add_argument("--evidence", required=True, type=Path)
    args = parser.parse_args()
    binary = args.bin.resolve(strict=True)
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    result = evidence / "result.json"
    result.unlink(missing_ok=True)
    reports = [smoke(binary, evidence, backend) for backend in ("x11", "wayland")]
    result.write_text(json.dumps({"result": "PASS", "reports": reports}, indent=2) + "\n")
    print("PASS: X11 and Weston Wayland, actual Linux GUI/PTY/IPC and graceful exit")


if __name__ == "__main__":
    main()
