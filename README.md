# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`) for game build **1.0.2.1**. Offline story mode only.

## Install

1. You need **VODKA** (tested on 0.7.6) and **ViceHook** (https://github.com/0x000NULL/vicehook; tested in game with 0.3.3).
2. In VODKA's launcher, turn **Dynamic Weather Fix OFF**. This mod replaces it and does not run beside it. VODKA's Rain Fix can stay on or off.
3. Copy `DynamicWeatherSeasons.asi` into the folder that holds `ViceHook.dll`, usually `%LOCALAPPDATA%\VODKA\mods`.
4. Start the game, load your save and press **F12**, or hold **R1** and press **D-pad Left**.

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini` and `.log`. It does not write to your saves.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to the mod. To use another key or pad
combination, close the game and edit `menu_key` and `menu_pad`. The names are listed at the top of the file.

## Reporting bugs

Open an issue and attach `DynamicWeatherSeasons.log` and `DynamicWeatherSeasons.ini` from the `mods` folder.
Copy the log **before starting the game again**: each start overwrites it.

## Building

On Linux with the `x86_64-pc-windows-gnu` Rust target and mingw-w64:

```
RUSTFLAGS="-Clink-arg=-static" cargo build --release --target x86_64-pc-windows-gnu
```

Rename the resulting `DynamicWeatherSeasons.dll` to `DynamicWeatherSeasons.asi`.

## Credits

- **lagman** (kGierek): seasons, menu, this mod
- **sov87**: larp-weather-fix, which the weather code is based on
- **SixEyedVixen**: review fixes to the weather code
- **Enlil** and **KetcappDev**: Rain Fix
- **ViceHook** and **MinHook** authors

GPL-3.0-or-later. Other licences: `THIRD-PARTY.txt`.
