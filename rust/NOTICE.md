# LuxLauncher's Minecraft in Rust

This is a modified version of [Horizon](https://github.com/horizon-rust/horizon), the Minecraft: Java Edition 26.4.1 written in Rust by the Horizon contributors. It is not the official Horizon, and the Horizon project neither made nor supports it. Report its bugs at https://github.com/zmalux/LuxLauncher/issues.

Modified in December 2026, from Horizon's commit [`32847fd`](https://github.com/horizon-rust/horizon/tree/32847fd831fbc510add5a2596e3350a8df2d0790):

- It joins servers from 1.16.5 to 1.20.1. Horizon joins from 1.20.2 on.
- It plays the versions from Java Edition 1.16.5 to 26.4 with each one's own world, structures, items, recipes and textures, and the rules that were ported. `lux-prepare` makes its resources from the player's own copy of that version.
- The opening, the scenery behind the title screen and the names in the texts are LuxLauncher's.
- It is built without Horizon's extras, so it talks to none of Horizon's services.

## Licence

Horizon is under the GNU LGPL 3.0 or later, with earlier parts under the MIT licence, and so are these changes: see `LICENSE`, `LICENSES/` and `THIRD_PARTY_NOTICES.md`. The complete source of each build is published beside it, at https://github.com/zmalux/LuxLauncher/releases.

The packet ids of 1.16.5 to 1.20.1 come from [minecraft-data](https://github.com/PrismarineJS/minecraft-data) (MIT) and the order of their registries from [ViaVersion's mappings](https://github.com/ViaVersion/Mappings). The biome layers of the worlds before 1.18 are ported from [cubiomes](https://github.com/Cubitect/cubiomes) (MIT, Copyright (c) 2020 Cubitect).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft. It contains none of Minecraft's files: they are prepared from the player's own copy.
