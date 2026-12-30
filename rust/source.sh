#!/usr/bin/env bash
# Puts the source of LuxLauncher's Minecraft in Rust in a new folder: Horizon's, unchanged, and then our patches.
#   rust/source.sh FOLDER          FOLDER must be outside this repository
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:?usage: rust/source.sh FOLDER}
# Horizon at 32847fd (2026-12-27), as kept in our releases: Horizon deletes its own builds after a week.
url=https://github.com/zmalux/LuxLauncher/releases/download/horizon-26.4.1/horizon-source-32847fd.tar.gz
sha256=cf8757457e4c8d48034fd403cf84b91db0659edf32aa8cf54c1c8872a53db450

[[ ! -e $out ]] || { echo "$out already exists" >&2; exit 1; }
mkdir -p "$out"
cd "$out"
curl -fsSL --retry 5 -o ../horizon-source.tar.gz "$url"
echo "$sha256  ../horizon-source.tar.gz" | sha256sum -c -
tar -xzf ../horizon-source.tar.gz --strip-components=1
rm ../horizon-source.tar.gz
for patch in "$here"/patches/*.patch; do
  echo "$(basename "$patch")"
  git apply --whitespace=nowarn "$patch"
done
# LuxLauncher's name in the game's texts, in the 88 languages Horizon has.
python=$(command -v python3 || command -v python)
PYTHONUTF8=1 "$python" tools/lux/name_strings.py crates/horizon-client/assets/horizon/lang
cp "$here/NOTICE.md" LUXLAUNCHER.md
