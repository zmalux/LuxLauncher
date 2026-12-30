"""Writes THIRD-PARTY.txt: the libraries inside the launcher and their licences. Run it after changing Cargo.lock."""
import hashlib
import json
import pathlib
import subprocess

here = pathlib.Path(__file__).parent
TARGET = "x86_64-pc-windows-msvc"
data = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET], cwd=here))
# Only what goes in the program, not what builds it.
tree = subprocess.check_output(["cargo", "tree", "--locked", "--target", TARGET, "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}"], cwd=here, text=True)
inside = {tuple(x.split()[:2]) for x in tree.splitlines()[1:] if x}

texts, lines = {}, []
for package in sorted((x for x in data["packages"] if (x["name"], "v" + x["version"]) in inside and x["source"]), key=lambda x: (x["name"], x["version"])):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [x for x in sorted(folder.rglob("*")) if x.is_file() and len(x.relative_to(folder).parts) <= 2 and x.suffix != ".rs"
             and (x.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")) or x.parent.name == "LICENSES")]
    numbers = []
    for file in files:
        # Slint is used under its royalty-free licence.
        if file.name.startswith(("GPL-3", "LicenseRef-Slint-Software")):
            continue
        text = "\n".join(x.rstrip() for x in file.read_text("utf-8", "replace").strip().splitlines())
        key = hashlib.sha256(" ".join(text.split()).encode()).digest()
        numbers.append(texts.setdefault(key, (len(texts) + 1, text))[0])
    lines.append(f'{package["name"]} {package["version"]}, {package["license"] or "see the text"}, {package["repository"] or "https://crates.io/crates/" + package["name"]}'
                 + (f' [{", ".join(map(str, sorted(set(numbers))))}]' if numbers else ""))

out = "The LuxLauncher contains the libraries below. The numbers point to the texts of their licences, after the list.\n"
out += "Rust's own library is under the MIT and Apache 2.0 licences, https://www.rust-lang.org/policies/licenses.\n\n" + "\n".join(lines)
for number, text in texts.values():
    out += f"\n\n{'=' * 40} [{number}] {'=' * 40}\n\n{text}"
(here.parent / "THIRD-PARTY.txt").write_text(out + "\n", "utf-8", newline="\n")
print(len(lines), "libraries,", len(texts), "texts")
