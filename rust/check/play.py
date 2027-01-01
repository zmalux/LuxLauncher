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
    "755", "1.16.5": "754", "1.16.4": "754", "1.16.3": "753",
    "1.16.2": "751", "1.16.1": "736", "1.16": "735",
    "1.15.2": "578", "1.15.1": "575", "1.15": "573", "1.14.4": "498", "1.14.3": "490", "1.14.2": "485", "1.14.1": "480",
    "1.14": "477", "1.13.2": "404", "1.13.1": "401", "1.13": "393", "1.12.2": "340", "1.12.1": "338", "1.12": "335",
}


class Game:
    def __init__(self, program, resources, folder, version, rays=False, small=False, more=None):
        self.folder = folder
        self.endpoint = folder / "control.json"
        environment = dict(os.environ)
        if PROTOCOLS[version]:
            environment["HORIZON_SERVER_PROTOCOL"] = PROTOCOLS[version]
        home = folder / "home"
        home.mkdir(parents=True)
        (home / "options.txt").write_text("onboardAccessibility:false\ntutorialStep:none\n" + ("maxFps:260\nenableVsync:false\n" if small else ""))
        if small:
            (home / "horizon-extras.txt").write_text("luxDefaults:1\ndynamicLights:true\ndynamicFps:false\n")
        if rays:
            # On, as Auto leaves a graphics card made of software without them.
            (home / "horizon-graphics.txt").write_text("rayTracing:auto\ngraphicsApi:vulkan\n")
            (home / "horizon-extras.txt").write_text("luxDefaults:1\ndynamicLights:true\n")
            environment["LUX_SOFTWARE_RAYS"] = "1"
        environment.update(more or {})
        arguments = ["--resources", resources, "--game-dir", home, "--home", home, "--width", *((320, "--height", 180) if small else (854, "--height", 480) if rays else (1280, "--height", 720))]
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
            print(f"> {line}\n  {json.dumps(answer, ensure_ascii=False)[:5000 if line in ('stats', 'status') else 700]}", flush=True)
        return answer

    def press(self, words):
        """Clicks the first widget of the screen that says `words`; whether there is one."""
        def widgets(part):
            if isinstance(part, dict):
                if "id" in part:
                    yield part
                part = list(part.values())
            if isinstance(part, list):
                for item in part:
                    yield from widgets(item)

        found = next((w["id"] for w in widgets(self("ui", quiet=True)) if words in json.dumps(w)), None)
        if found is None:
            print(f"NOTHING SAYS {words}: {json.dumps(self('ui', quiet=True))[:3000]}", flush=True)
            return False
        self(f"click {found}")
        time.sleep(0.7)
        return True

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


# What shows mirrors, coloured light and blocks that glow, east of the first scene.
HALL = """
fill 80 160 0 104 160 16 smooth_quartz
fill 80 161 14 82 164 14 diamond_block
fill 83 161 14 86 164 14 obsidian
fill 87 161 14 88 164 14 gold_block
fill 89 161 14 92 164 14 honeycomb_block
fill 93 161 14 94 164 14 iron_block
setblock 95 161 14 diamond_ore
setblock 95 162 14 redstone_ore
setblock 95 163 14 gold_ore
setblock 95 164 14 emerald_ore
fill 96 161 14 96 164 14 lime_concrete
fill 97 161 14 97 164 14 magenta_concrete
fill 98 161 14 98 164 14 light_blue_concrete
fill 99 161 14 99 164 14 white_concrete
fill 96 161 3 96 164 4 red_stained_glass
fill 96 161 5 96 164 6 yellow_stained_glass
fill 96 161 7 96 164 8 lime_stained_glass
fill 96 161 9 96 164 10 blue_stained_glass
fill 82 161 8 84 163 8 glass
fill 82 161 11 83 162 11 oak_planks
""".strip().splitlines()


def busy(process, seconds=10):
    """How much of a processor core each of the game's threads used, by name."""
    import ctypes
    from ctypes import wintypes

    class Entry(ctypes.Structure):
        _fields_ = [(name, wintypes.DWORD) for name in ("size", "usage", "id", "owner")] + [("base", wintypes.LONG), ("delta", wintypes.LONG), ("flags", wintypes.DWORD)]

    windows = ctypes.WinDLL("kernel32")
    windows.CreateToolhelp32Snapshot.restype = windows.OpenThread.restype = wintypes.HANDLE
    windows.OpenThread.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    windows.CloseHandle.argtypes = windows.LocalFree.argtypes = [ctypes.c_void_p]
    windows.GetThreadDescription.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_void_p)]
    windows.GetThreadTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    windows.Thread32First.argtypes = windows.Thread32Next.argtypes = [wintypes.HANDLE, ctypes.POINTER(Entry)]

    def times():
        found, entry = {}, Entry()
        entry.size = ctypes.sizeof(Entry)
        snapshot = windows.CreateToolhelp32Snapshot(4, 0)
        more = windows.Thread32First(snapshot, ctypes.byref(entry))
        while more:
            thread = windows.OpenThread(0x0800, False, entry.id) if entry.owner == process.pid else None
            if thread:
                name, parts = ctypes.c_void_p(), [wintypes.FILETIME() for _ in range(4)]
                windows.GetThreadDescription(thread, ctypes.byref(name))
                if windows.GetThreadTimes(thread, *map(ctypes.byref, parts)):
                    used = sum(part.dwHighDateTime << 32 | part.dwLowDateTime for part in parts[2:]) / 1e7
                    found[entry.id] = ctypes.wstring_at(name.value) if name.value else "", used
                windows.LocalFree(name)
                windows.CloseHandle(thread)
            more = windows.Thread32Next(snapshot, ctypes.byref(entry))
        windows.CloseHandle(snapshot)
        return found

    before, begun = times(), time.time()
    time.sleep(seconds)
    after, took, sums = times(), time.time() - begun, {}
    for thread, (name, used) in after.items():
        name = re.sub(r"[-# ]*\d+$", "", name) or "(no name)"
        sums[name] = sums.get(name, 0) + used - before.get(thread, ("", 0))[1]
    print("busy, in % of a core:", ", ".join(f"{name} {100 * used / took:.1f}" for name, used in sorted(sums.items(), key=lambda one: -one[1]) if used > 0.002 * took))


def materials(x, z, old):
    """A dark room whose far wall has what blocks are made of, and what casts shadows before it."""
    walls = "oak_planks cobblestone bricks stone_bricks iron_block gold_block polished_andesite mossy_cobblestone deepslate_bricks copper_block netherite_block diamond_ore iron_ore gold_ore dirt sandstone".split()
    if old:
        walls = [{"deepslate_bricks": "polished_blackstone_bricks", "copper_block": "bookshelf"}.get(w, w) for w in walls]
    yield f"fill {x} 160 {z} {x + 9} 165 {z + 9} spruce_planks hollow"
    for k, block in enumerate(walls):
        a, b = x + 1 + k % 8, 161 + k // 8 * 2
        yield f"fill {a} {b} {z + 9} {a} {b + 1} {z + 9} {block}"
    yield f"setblock {x + 3} 161 {z + 6} oak_fence"
    yield f"setblock {x + 6} 161 {z + 7} cobblestone_wall"


def held(game, x, z, version, brief):
    """What shines in the hand, with ray tracing on: beside the wall of materials, and outside."""
    old = tuple(map(int, version.split("."))) < (1, 17)
    for line in materials(x + 60, z, old):
        game.command(line, 0)
    game("time 18000", quiet=True)
    game.go(x + 65, 161, z + 2)
    game.command("gamemode creative")
    game("look 0 4")
    for item in ("torch",) if brief else ("torch", "soul_torch", "air"):
        game.command((f"replaceitem entity @s weapon.mainhand {item}" if old else f"item replace entity @s weapon.mainhand with {item}"))
        time.sleep(20)
        game.picture(f"held-{item}-rays", 1100)
    if brief:
        return
    game.command("replaceitem entity @s weapon.mainhand torch" if old else "item replace entity @s weapon.mainhand with torch")
    game.go(x + 1, 161, z - 9)
    game("look 10 12")
    game("key f1 tap", quiet=True)
    time.sleep(20)
    game.picture("held-outside-rays", 1100)
    game("key f1 tap", quiet=True)
    # The same wall by day, with the sun on it from the side.
    game.command("gamemode spectator")
    game.command(f"fill {x + 60} 161 {z} {x + 69} 165 {z + 8} air")
    game("time 4500", quiet=True)
    game.go(x + 65, 162, z + 4)
    game("look 8 4")
    time.sleep(20)
    game.picture("materials-rays", 1100)
    game("time 9500", quiet=True)
    game.go(x + 66, 163, z + 6)
    game("look 20 18")
    time.sleep(20)
    game.picture("materials-near-rays", 1100)
    ores = "coal_ore iron_ore gold_ore diamond_ore emerald_ore redstone_ore lapis_ore nether_quartz_ore".split()
    for k, ore in enumerate(ores):
        game.command(f"fill {x + 61 + k} 161 {z + 9} {x + 61 + k} 164 {z + 9} {ore}", 0)
    game("time 5500", quiet=True)
    game.go(x + 65, 161, z + 5)
    game("look 0 -4")
    time.sleep(20)
    game.picture("ores-rays", 1100)


def own_shadow(game):
    """The player's shadow on the ground, seen from the player's eyes with the sun behind."""
    game.command("gamemode creative")
    game("time 3000", quiet=True)
    game("look 90 45")
    time.sleep(20)
    game.picture("own-shadow-rays", 1100)
    game.command("gamemode spectator")


def shade(game, x, z):
    """Shade by day, the thin dark line around the block that is looked at, and the player's own shadow."""
    game.go(x + 107.5, 161, z + 33.5)
    for line in f"fill {x + 82} 160 {z + 30} {x + 113} 160 {z + 52} grass_block", f"fill {x + 112} 161 {z + 30} {x + 113} 168 {z + 52} dirt", f"fill {x + 105} 161 {z + 36} {x + 105} 161 {z + 38} grass_block", f"fill {x + 90} 161 {z + 50} {x + 104} 163 {z + 52} dirt":
        game.command(line, 0)
    game.go(x + 107.5, 161, z + 33.5)
    game.command("gamemode creative")
    game("time 2500", quiet=True)
    game("look 34 17")
    game("key f1 tap", quiet=True)
    time.sleep(20)
    game.picture("shade-rays", 1100)
    game("key f1 tap", quiet=True)
    game.go(x + 97.5, 161, z + 40.5)
    own_shadow(game)


def rays_time(program, resources, folder, version):
    """Where the processor's part of a frame goes with rays and 12 chunks, as it is and with frames handed to the
    graphics card by a thread of their own."""
    os.environ["LUX_DISTANCE"] = "12"
    for name, more in ("usual", {}), ("submit-thread", {"HORIZON_SUBMIT_THREAD": "1"}):
        folder.mkdir(parents=True, exist_ok=True)
        game = Game(program, resources, folder / name, version, rays=True, small=True, more=more)
        game.title()
        game("open Time 20210115 creative")
        game.ready()
        game("time 3000", quiet=True)
        game("look 45 5")
        for kind in "plain", "rays":
            if kind == "rays":
                game("options graphics")
                time.sleep(2)
                if not game.press("Ray Tracing"):
                    game.fail("there is no switch for ray tracing")
                for _ in range(3):
                    if game("status", quiet=True).get("screen") != "playing":
                        game("key escape tap", quiet=True)
                        time.sleep(1)
                time.sleep(90)
            game("stats reset", quiet=True)
            game("profile client start --seconds 20 --wall")
            time.sleep(24)
            game("stats")
            newest = max((folder / name / "home" / "reports").glob("*.hzperf"), key=lambda f: f.stat().st_mtime)
            text = base64.b64encode(newest.read_bytes()).decode()
            print(f"PICTURE {name}-{kind}.hzperf begins")
            for at in range(0, len(text), 3000):
                print("PIC " + text[at:at + 3000])
            print(f"PICTURE {name}-{kind}.hzperf ends", flush=True)
        game("quit")
        print("exit code", game.process.wait(60))
        game.said()


def rays(program, resources, folder, version):
    """The game with its ray tracing switched on while it runs, and the same place without it."""
    game = Game(program, resources, folder, version, rays=True)
    game.title()
    # Another version of the pack than the game has, to look at before a build.
    newer = Path(__file__).parent / "pack"
    if newer.is_dir():
        shutil.copytree(newer, folder / "home" / "shaderpacks" / "LuxLauncher Ray Tracing", dirs_exist_ok=True)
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
    for line in HALL:
        words = line.split()
        for k, place in enumerate((1, 3, 4, 6) if words[0] == "fill" else (1, 3)):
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

    # Some of the pictures, to be quick: only what is new, or only whether there is light.
    quick = os.environ.get("LUX_QUICK") in ("1", "2")
    brief = os.environ.get("LUX_QUICK") == "2"
    if not quick:
        views("plain")
    game("options graphics")
    time.sleep(2)
    game.picture("rays-off", 1000)
    if not game.press("Ray Tracing"):
        game.fail("there is no switch for ray tracing")
    time.sleep(8)
    game.picture("rays-on", 1000)
    for _ in range(3):
        if game("status", quiet=True).get("screen") != "playing":
            game("key escape tap", quiet=True)
            time.sleep(1)
    game("screen")
    time.sleep(10)
    if "only shade" in (Path(__file__).parent / "rays.txt").read_text(encoding="utf-8"):
        shade(game, x, z)
        game("quit")
        return print("exit code", game.process.wait(60))
    held(game, x, z, version, brief)
    # What is nearly black keeps its colour at night, when it reflects the sky.
    for k, block in enumerate(("gold_ore", "coal_ore", "obsidian", "obsidian", "coal_block", "black_concrete")):
        game.command(f"setblock {x + 30 + k} 170 {z} {block}", 0)
    game("time 18000", quiet=True)
    game.go(x + 33, 172, z - 2)
    game("look 0 50")
    time.sleep(20)
    game.picture("dark-rays", 1100)
    if quick:
        game("stats reset", quiet=True)
        time.sleep(4)
        game("stats")
    else:
        views("rays")
    if brief:
        game.command("gamemode spectator")
        game("time 1700", quiet=True)
        game.go(x - 3, 161, z - 6)
        game("look -12 7")
        time.sleep(20)
        game.picture("water-rays", 1100)
        own_shadow(game)
        game("quit")
        print("exit code", game.process.wait(60))
        return game.said()
    # The clouds, and the path of light that a low sun leaves on water.
    for name, hour, look in ("clouds", 3000, "-60 -32"), ("clouds-dusk", 12300, "80 -14"):
        game(f"time {hour}", quiet=True)
        game(f"look {look}", quiet=True)
        time.sleep(20)
        game.picture(f"{name}-rays", 1100)
    game.command(f"fill {x - 14} 159 {z - 16} {x + 16} 160 {z + 16} water", 0)
    game.go(x - 14, 162, z)
    game("time 600", quiet=True)
    game("look -92 9")
    time.sleep(20)
    game.picture("sun-on-water-rays", 1100)
    # Mirrors, light through coloured glass, and what glows at night.
    game.go(x + 88, 163, z - 1)
    game("look 0 14")
    for name, hour in ("hall", 2500), ("hall-night", 18000):
        game(f"time {hour}", quiet=True)
        time.sleep(20)
        game.picture(f"{name}-rays", 1100)
    # With what F1 hid.
    game("key f1 tap", quiet=True)
    game("key f3 tap", quiet=True)
    time.sleep(2)
    game.picture("f3-rays", 1100)
    game("key f3 tap", quiet=True)
    game("key f1 tap", quiet=True)
    shade(game, x, z)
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
    if village:
        game("time 400", quiet=True)
        game.go(int(village[1]) - 20, 78, int(village[2]) - 20)
        game("look -45 15")
        time.sleep(20)
        game.picture("village-rays", 1100)
    game("quit")
    print("exit code", game.process.wait(60))
    game.said()


def fps(program, resources, folder, version):
    """Where a frame's time goes with 12 chunks and no limit, in a small picture so that the graphics card made of
    software takes the least of it."""
    game = Game(program, resources, folder, version, small=True)
    game.title()
    game("open Fps 20210115 creative")
    game.ready()
    game("time 3000", quiet=True)
    game.command("gamemode spectator")
    for name, where, look in ("ground", None, "45 5"), ("high", 140, "45 20"):
        if where:
            game.command(f"tp @s ~ {where} ~")
            game.ready()
        game(f"look {look}")
        time.sleep(8)
        game("stats reset", quiet=True)
        game("profile client start --seconds 8 --wall")
        time.sleep(10)
        game("stats")
        game("status")
        newest = max((folder / "home" / "reports").glob("*.hzperf"), key=lambda f: f.stat().st_mtime)
        text = base64.b64encode(newest.read_bytes()).decode()
        print(f"PICTURE {name}.hzperf begins")
        for at in range(0, len(text), 3000):
            print("PIC " + text[at:at + 3000])
        print(f"PICTURE {name}.hzperf ends", flush=True)
    game("quit")
    print("exit code", game.process.wait(60))
    game.said()


def main():
    version, program, resources, folder = sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), Path(sys.argv[4]).resolve()
    if "fps" in sys.argv[5:]:
        return fps(program, resources, folder, version)
    if "rays" in sys.argv[5:]:
        if (Path(__file__).parent / "rays.txt").read_text(encoding="utf-8").startswith("Time"):
            return rays_time(program, resources, folder, version)
        return rays(program, resources, folder, version)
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
    for tab in "World", "More":
        if game.press(tab):
            game.picture(f"create-{tab.lower()}")
    game("click cancel")
    time.sleep(0.5)
    game("options main")
    time.sleep(0.7)
    game.picture("settings")
    for page in "graphics", "extras":
        game(f"options {page}")
        time.sleep(0.7)
        game("ui")
        if page == "graphics" and not game.press("Show FPS"):
            game.fail("there is no option to show the FPS")
        game.picture(page, 1000)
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
    # What a torch in the hand lights at night, without ray tracing.
    game("time 18000", quiet=True)
    game.command("replaceitem entity @s weapon.mainhand torch" if numbers < (1, 17) else "item replace entity @s weapon.mainhand with torch")
    time.sleep(2)
    game.picture("held")
    game("time 3000", quiet=True)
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
    if numbers < (1, 16) and not re.search(r"-?\d+, (?:~|\(y\?\)), ", where):
        # Its names had capitals.
        where_command = "locate Village"
        where = game.command(where_command)
    game.command(where_command)
    found = re.search(r"\[?(-?\d+), (?:~|\(y\?\)), (-?\d+)", where)
    if found:
        x, z = map(int, found.groups())
        # The same place, asked again from beside it.
        game.command(f"execute positioned {x} 100 {z} run " + where_command)
        game.command("execute positioned -176 100 64 run " + where_command)
        game.go(x, 100 if old else 170, z)
        game("look 45 35")
        time.sleep(3)
        game.picture("village")
        if numbers < (1, 14):
            # Its houses, from the north side, and those who live in them.
            game.go(x, 105, z - 45)
            game("look 0 35")
            time.sleep(2)
            game.picture("old_village")
            game.command("give @s white_banner 2")
            game.command("give @s bone_meal 3")
            for text in ["give @s bell", "loot give @s loot minecraft:blocks/stone", "give @s sign", "give @s stone_slab"]:
                game.command(text)
        game("entities 64")
    if numbers < (1, 13):
        # Commands as they were, with data values and no "give", "run" or "if".
        for text in ["give @s wool 3 14", "give @s 35 1 4", "give @s diamond_sword 1 0 {ench:[{id:16,lvl:5}]}", "give @s kelp", "effect @s speed 30 1",
                     "xp 5L", "difficulty 2", "setblock ~ ~3 ~ planks 2", "testforblock ~ ~3 ~ planks 2", "testfor @a[r=5,c=1]", "execute @s ~ ~ ~ setblock ~ ~5 ~ stone 1",
                     "summon Zombie ~ ~ ~", "summon phantom", "kill @e[type=Zombie]", "scoreboard objectives add hits dummy My hits", "scoreboard teams add red",
                     "scoreboard players tag @s add seen", "toggledownfall", "toggledownfall"]:
            game.command(text)
        game("open-inventory")
        time.sleep(1)
        game.picture("old_commands")
        game("close")
    snow = "snowy_tundra" if numbers < (1, 18) else "snowy_plains"
    for biome in ["badlands", "jungle", "ocean" if numbers < (1, 13) else "warm_ocean", snow, "dark_forest"]:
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
    busy(game.process)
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
    if game("status", quiet=True).get("dimension") != "minecraft:the_nether":
        game.fail("the Nether does not open")
    if numbers < (1, 16):
        for block in ["soul_sand", "gravel", "nether_quartz_ore", "basalt", "crimson_nylium", "nether_gold_ore", "ancient_debris"]:
            game(f"find-block {block} 48")
        game.command("locate Fortress")
        game.command("locate fortress")
        game.command("locate Bastion_Remnant")
        game("entities 96")
        game.command("summon zombified_piglin ~ ~ ~3")
        time.sleep(1)
        game.picture("pigman")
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
