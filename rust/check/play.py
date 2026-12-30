#!/usr/bin/env python3
"""Plays a version of the Rust game by itself and says what it saw.

    python rust/check/play.py 1.16.5 <horizon-client> <resources> <new folder>

It talks to the game through its control socket (docs/agent-control.md in the game's source). The pictures go to the
folder, and to the output as text between PICTURE lines, because a workflow's files are not always at hand.
"""
import base64
import io
import json
import os
import re
import socket
import subprocess
import sys
import time
from pathlib import Path

from PIL import Image

# The number of each version's servers. The newest is the game's own.
PROTOCOLS = {
    "26.4.1": None,
    "26.4": "778", "26.3": "777", "26.2": "776", "26.1.2": "775", "26.1.1": "775", "26.1": "775", "1.21.11": "774",
    "1.21.10": "773", "1.21.9": "773", "1.21.8": "772", "1.21.7": "772", "1.21.6": "771", "1.21.5": "770", "1.21.4":
    "769", "1.21.3": "768", "1.21.2": "768", "1.21.1": "767", "1.21": "767", "1.20.6": "766", "1.20.5": "766", "1.20.4":
    "765", "1.20.3": "765", "1.20.2": "764", "1.20.1": "763", "1.20": "763", "1.19.4": "762", "1.19.3": "761", "1.19.2":
    "760", "1.19.1": "760", "1.19": "759", "1.18.2": "758", "1.18.1": "757", "1.18": "757", "1.17.1": "756", "1.17":
    "755", "1.16.5": "754",
}


class Game:
    def __init__(self, program, resources, folder, version):
        self.folder = folder
        self.endpoint = folder / "control.json"
        environment = dict(os.environ)
        if PROTOCOLS[version]:
            environment["HORIZON_SERVER_PROTOCOL"] = PROTOCOLS[version]
        home = folder / "home"
        home.mkdir(parents=True)
        (home / "options.txt").write_text("onboardAccessibility:false\ntutorialStep:none\n")
        arguments = ["--resources", resources, "--game-dir", home, "--home", home, "--width", 1280, "--height", 720]
        arguments += ["--render-distance", int(os.environ.get("LUX_DISTANCE", 8)), "--developer-single-player", "--offscreen", "--control-socket", self.endpoint]
        self.log = open(folder / "output.txt", "w", encoding="utf-8", errors="replace")
        self.process = subprocess.Popen([program, *map(str, arguments)], cwd=home, env=environment, stdout=self.log, stderr=subprocess.STDOUT)
        until = time.time() + 180
        while not self.endpoint.is_file():
            if self.process.poll() is not None or time.time() > until:
                self.fail("the game did not open")
            time.sleep(0.2)
        time.sleep(0.5)
        said = json.loads(self.endpoint.read_text())
        self.socket = socket.create_connection(("127.0.0.1", said["port"]), timeout=180)
        self.lines = self.socket.makefile("rw", encoding="utf-8", newline="\n")
        self.lines.write(f"auth {said['token']}\n")

    def fail(self, why):
        self.said()
        raise SystemExit(f"FAIL {why}")

    def said(self):
        """What the game wrote, without the adapters it lists and with one line of each kind of complaint."""
        self.log.flush()
        kinds = {}
        for line in (self.folder / "output.txt").read_text(encoding="utf-8", errors="replace").splitlines():
            kind = " ".join(line.split()[:4])
            kinds[kind] = kinds.get(kind, 0) + 1
            if "Horizon renderer" not in line and kinds[kind] <= 40:
                print("   | " + line[:400])

    def __call__(self, line, quiet=False):
        self.lines.write(line + "\n")
        self.lines.flush()
        answer = self.lines.readline()
        if not answer:
            self.fail(f"the game closed at: {line}")
        answer = json.loads(answer)
        if not quiet:
            print(f"> {line}\n  {json.dumps(answer, ensure_ascii=False)[:700]}", flush=True)
        return answer

    def picture(self, name, wide=800):
        file = self.folder / f"{name}.png"
        answer = self(f"screenshot {file}", quiet=True)
        until, image = time.time() + 30, None
        while image is None and time.time() < until:
            try:
                image = Image.open(file).convert("RGB")
            except (OSError, SyntaxError):
                time.sleep(0.2)
        if image is None:
            print(f"NO PICTURE {name}: {json.dumps(answer)[:600]}", flush=True)
            return
        image.thumbnail((wide, wide))
        out = io.BytesIO()
        image.save(out, "JPEG", quality=70)
        text = base64.b64encode(out.getvalue()).decode()
        print(f"PICTURE {name} begins")
        for at in range(0, len(text), 3000):
            print("PIC " + text[at:at + 3000])
        print(f"PICTURE {name} ends", flush=True)

    def ready(self, limit=240):
        until, told = time.time() + limit * int(os.environ.get("LUX_PATIENCE", 1)), 0
        while time.time() < until:
            asked = time.time()
            status = self("status", quiet=True)
            if time.time() - told > 15:
                told = time.time()
                print(f"  waiting: {told - asked:.1f} s to answer, " + json.dumps({k: v for k, v in status.items() if isinstance(v, (int, float, str, bool))})[:900], flush=True)
            if status.get("error"):
                self.fail("the world did not open: " + str(status["error"])[:600])
            if status.get("player") and status.get("pending_chunks") == 0 and not status.get("terrain_loading"):
                return status
            time.sleep(0.5)
        print(json.dumps(status)[:1500])
        self.fail("the world did not finish loading")

    def command(self, text, wait=1.0):
        """What the game answers to a command."""
        before = self("chat-log 60", quiet=True).get("chat", [])
        self(f"command {text}", quiet=True)
        until, after = time.time() + 20, before
        while after == before and time.time() < until:
            time.sleep(0.3)
            after = self("chat-log 60", quiet=True).get("chat", [])
        # The newest line comes first.
        new = next((k for k in range(len(after) + 1) if after[k:] == before[:len(after) - k]), len(after))
        said = after[:new][::-1]
        print(f"/{text}\n  {' | '.join(said) or '(nothing)'}", flush=True)
        time.sleep(wait)
        return " | ".join(said)

    def go(self, x, y, z):
        self.command(f"tp @s {x} {y} {z}", 0.3)
        time.sleep(1)
        return self.ready()


def main():
    version, program, resources, folder = sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), Path(sys.argv[4]).resolve()
    start = time.time()
    game = Game(program, resources, folder, version)
    game("hello")
    until = time.time() + 120
    while game("status", quiet=True).get("screen") not in ("title", "Title") and time.time() < until:
        time.sleep(0.3)
    print(f"the title screen came after {time.time() - start:.1f} s")
    time.sleep(3)
    game("screen")
    game.picture("title")

    # The first world is asked for at once: there is none to list.
    game("click singleplayer")
    time.sleep(1.5)
    game("ui")
    game.picture("create")
    if tuple(map(int, version.split("."))) < (1, 19, 4):
        game("click more-world-options")
        time.sleep(0.7)
        game.picture("more")
        game("click more-world-options")
    game("click cancel")
    time.sleep(0.5)
    game("options main")
    time.sleep(0.7)
    game.picture("settings")
    game("options video-vanilla")
    time.sleep(0.7)
    game.picture("options")
    game("key escape tap")
    game("key escape tap")
    time.sleep(0.5)
    game("screen")

    begun = time.time()
    game("open Lux 20210115 creative")
    status = game.ready()
    print(f"the world was ready after {time.time() - begun:.1f} s, {status['chunks']} chunks")
    game("state")
    game("time 3000")
    numbers = tuple(map(int, version.split(".")))
    old = numbers < (1, 19)
    game.command("gamerule doDaylightCycle false" if numbers < (1, 21, 11) else "gamerule advance_time false")
    game.command("gamerule disableRaids")
    game.picture("world")
    game("key f3 tap")
    time.sleep(1.5)
    game.picture("f3", 1280)
    game("key f3 tap")
    game("open-inventory")
    time.sleep(1)
    game("ui")
    game.picture("inventory")
    game("close")

    for text in ["give @s copper_ingot", "give @s netherite_ingot", "setblock ~ ~3 ~ deepslate", "summon warden", "summon ravager ~20 ~ ~", "replaceitem entity @s hotbar.0 diamond 3", "fillbiome ~ ~ ~ ~ ~ ~ plains"]:
        game.command(text)
    # From above, and without falling.
    game.command("gamemode spectator")
    where_command = "locate village" if old else "locate structure #minecraft:village"
    where = game.command(where_command)
    game.command(where_command)
    found = re.search(r"\[?(-?\d+), ~, (-?\d+)", where)
    if found:
        x, z = map(int, found.groups())
        # The same place, asked again from beside it.
        game.command(f"execute positioned {x} 100 {z} run " + where_command)
        game.command("execute positioned -176 100 64 run " + where_command)
        game.go(x, 100 if old else 170, z)
        game("look 45 35")
        time.sleep(3)
        game.picture("village")
        game("entities 64")
    snow = "snowy_tundra" if numbers < (1, 18) else "snowy_plains"
    for biome in ["badlands", "jungle", "warm_ocean", snow, "dark_forest"]:
        where = game.command(f"locatebiome minecraft:{biome}" if old else f"locate biome minecraft:{biome}", 3)
        found = re.search(r"\[(-?\d+), (?:~|-?\d+), (-?\d+)", where)
        if found:
            x, z = map(int, found.groups())
            game.go(x, 120, z)
            game("look 30 30")
            time.sleep(2)
            game.picture(biome)
    game("find-block diamond_ore 48")
    game("find-block copper_ore 48")
    game("find-block deepslate 48")
    game("stats reset", quiet=True)
    time.sleep(5)
    game("stats")
    game("memory")
    game.command("gamemode creative")
    game.command("execute in minecraft:the_nether run tp @s 0 80 0", 3)
    game.ready()
    game.command("spreadplayers 0 0 0 40 under 100 false @s", 3)
    game.ready()
    game("look 30 10")
    time.sleep(2)
    game.picture("nether")
    game("key escape tap")
    time.sleep(0.7)
    game.picture("pause")
    game("save")
    game("quit")
    print("exit code", game.process.wait(60))
    game.said()
    print(f"PASS {version} plays")


if __name__ == "__main__":
    main()
