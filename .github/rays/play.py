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
import shutil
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
    def __init__(self, program, resources, folder, version, rays=False):
        self.folder = folder
        self.endpoint = folder / "control.json"
        environment = dict(os.environ)
        if PROTOCOLS[version]:
            environment["HORIZON_SERVER_PROTOCOL"] = PROTOCOLS[version]
        home = folder / "home"
        home.mkdir(parents=True)
        (home / "options.txt").write_text("onboardAccessibility:false\ntutorialStep:none\n")
        if rays:
            # On, as Auto leaves a graphics card made of software without them.
            api = "graphicsApi:vulkan\n" if rays == "vulkan" else ""
            (home / "horizon-graphics.txt").write_text("rayTracing:on\n" + api)
            if os.environ.get("LUX_PACK"):
                shutil.copytree(os.environ["LUX_PACK"], home / "shaderpacks" / "Lux Look")
        arguments = ["--resources", resources, "--game-dir", home, "--home", home, "--width", *((854, "--height", 480) if rays == "vulkan" else (1280, "--height", 720))]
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
        self.lines.flush()
        self.lines.readline()

    def title(self):
        until = time.time() + 120
        while self("status", quiet=True).get("screen") not in ("title", "Title") and time.time() < until:
            time.sleep(0.3)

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
        until, image = time.time() + 30 * int(os.environ.get("LUX_PATIENCE", 1)), None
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


SCENE = """
fill -16 160 -16 16 160 16 grass_block
fill -6 158 -4 6 160 8 stone_bricks
fill -5 159 -3 5 160 7 water
fill -8 161 10 -4 166 10 red_concrete
fill 4 161 10 8 164 10 white_concrete
fill -2 165 9 2 167 13 oak_leaves[persistent=true]
fill 0 161 11 0 165 11 oak_log
fill -9 161 -2 -9 164 -2 stone_bricks
fill 9 161 2 9 164 2 stone_bricks
fill 8 161 5 8 162 5 oak_planks
setblock -7 161 -5 torch
setblock 7 161 3 lantern
setblock 7 161 -5 soul_lantern
summon iron_golem 3 161 -7 {NoAI:1b}
""".strip().splitlines()


def rays(program, resources, folder, version, kind=True):
    """The game's own shader pack over a pool, by day and by night, and the same without it."""
    game = Game(program, resources, folder, version, rays=kind)
    game.title()
    game("open Rays 20210115 creative")
    game.ready()
    game.command("gamerule doDaylightCycle false" if tuple(map(int, version.split("."))) < (1, 21, 11) else "gamerule advance_time false")
    game.command("gamemode spectator")
    # Where nothing freezes.
    old = tuple(map(int, version.split("."))) < (1, 19)
    where = re.search(r"\[(-?\d+), (?:~|-?\d+), (-?\d+)", game.command("locatebiome minecraft:desert" if old else "locate biome minecraft:desert", 3))
    x, z = map(int, where.groups()) if where else (0, 0)
    game.go(x, 165, z - 13)
    for line in SCENE:
        words = line.split()
        at = {"fill": (1, 3, 4, 6), "setblock": (1, 3), "summon": (2, 4)}[words[0]]
        for k, place in enumerate(at):
            words[place] = str(int(words[place]) + (z if k % 2 else x))
        game.command(" ".join(words), 0)
    where = game.command("locate village" if old else "locate structure #minecraft:village")
    village = re.search(r"\[?(-?\d+), ~, (-?\d+)", where)
    game("key f1 tap")
    game("look 0 22")

    def views(kind):
        for name, hour, look in ("day", 1700, "0 22"), ("sunset", 12300, "80 -4"), ("night", 18000, "0 22"), ("sky", 3000, "-60 -28"):
            if kind == "plain" and name in ("sunset", "sky"):
                continue
            game(f"time {hour}", quiet=True)
            game(f"look {look}", quiet=True)
            time.sleep(6 if kind == "plain" else 25)
            game.picture(f"{name}-{kind}", 1100)
        game("stats reset", quiet=True)
        time.sleep(4)
        game("stats")

    views("plain")
    game("options shader-packs")
    time.sleep(2)
    screen = game("ui", quiet=True)
    print(json.dumps(screen, ensure_ascii=False)[:6000])
    game.picture("shaders", 1000)

    def widgets(part):
        if isinstance(part, dict):
            if "id" in part:
                yield part
            part = list(part.values())
        if isinstance(part, list):
            for item in part:
                yield from widgets(item)

    pack = next((w["id"] for w in widgets(screen) if "Lux Look" in json.dumps(w)), None)
    if pack is None:
        game.fail("the pack is not in the list")
    game(f"click {pack}")
    time.sleep(8)
    game.picture("picked", 1000)
    for _ in range(3):
        if game("status", quiet=True).get("screen") != "playing":
            game("key escape tap", quiet=True)
            time.sleep(1)
    game("screen")
    time.sleep(10)
    views("rays")
    # The water from beside it, and a room with a window and a torch.
    game("time 1700", quiet=True)
    game.go(x - 3, 161, z - 6)
    game("look -12 7")
    time.sleep(20)
    game.picture("water-rays", 1100)
    for line in f"fill {x + 40} 160 {z} {x + 50} 166 {z + 10} stone_bricks hollow", f"fill {x + 40} 162 {z + 3} {x + 40} 164 {z + 7} glass", f"fill {x + 41} 160 {z + 1} {x + 49} 160 {z + 9} oak_planks", f"setblock {x + 48} 161 {z + 8} torch", f"setblock {x + 48} 161 {z + 2} gold_block", f"setblock {x + 46} 161 {z + 6} red_wool":
        game.command(line, 0)
    game.go(x + 42, 161, z + 2)
    game("time 10000", quiet=True)
    game("look -50 8")
    time.sleep(20)
    game.picture("room-rays", 1100)
    game("weather rain", quiet=True)
    game.command("weather rain")
    game.go(x, 165, z - 13)
    game("look 0 22")
    time.sleep(20)
    game.picture("rain-rays", 1100)
    game.command("weather clear")
    if village and kind == "vulkan":
        game("time 400", quiet=True)
        game.go(int(village[1]) - 20, 78, int(village[2]) - 20)
        game("look -45 15")
        time.sleep(20)
        game.picture("village-rays", 1100)
    game("quit")
    print("exit code", game.process.wait(60))
    game.said()


def main():
    version, program, resources, folder = sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), Path(sys.argv[4]).resolve()
    if "rays" in sys.argv[5:]:
        return rays(program, resources, folder, version, "vulkan")
    start = time.time()
    game = Game(program, resources, folder, version)
    game("hello")
    game.title()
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
    if version in ("1.16.5", "1.21.4", "26.4.1"):
        rays(program, resources, folder.with_name(folder.name + "-rays"), version)
    print(f"PASS {version} plays")


if __name__ == "__main__":
    main()
