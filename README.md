# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`) for game build **1.0.2.1**. Offline story mode only.

## Install

Made for every layer that runs ViceHook: **VODKA, larp, VIctory, darner** and their forks. So far it has been tested in game on VODKA 0.7.6 only; reports from other layers are welcome.

1. Install **ViceHook**: https://github.com/0x000NULL/vicehook
2. If your launcher has a **Dynamic Weather Fix** option, turn it **OFF**. This mod replaces it and does not run beside it. A Rain Fix can stay on or off.
3. Copy `DynamicWeatherSeasons.asi` into your layer's mods folder, next to `ViceHook.dll`.
4. Start the game, load your save and press **F12**, or hold **R1** and press **D-pad Left**.

| Layer | Usual mods folder |
|---|---|
| VODKA | `%LOCALAPPDATA%\VODKA\mods` |
| larp | `%LOCALAPPDATA%\larp\mods`, or `mods` in the larp folder |
| VIctory and its forks | `%LOCALAPPDATA%\victory\mods` |
| darner | `%LOCALAPPDATA%\darner\mods` |

PlayStation controllers may not open the menu on every layer. The keyboard always works.

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini` and `.log`. It does not write to your saves.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to the mod. To use another key or pad
combination, close the game and edit `menu_key` and `menu_pad`. The names are listed at the top of the file.

## Reporting bugs

Open an issue and attach `DynamicWeatherSeasons.log` and `DynamicWeatherSeasons.ini` from the `mods` folder.
Copy the log **before starting the game again**: each start overwrites it.

## Credits

- **lagman** (kGierek): seasons, menu, this mod
- **sov87**: larp-weather-fix, which the weather code is based on
- **SixEyedVixen**: review fixes to the weather code
- **Enlil** and **KetcappDev**: Rain Fix
- **ViceHook** and **MinHook** authors

GPL-3.0-or-later. Other licences: `THIRD-PARTY.txt`.
