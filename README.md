# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`) for game build **1.0.2.1**. Offline story mode only.

## Features

- **Season modes:** Vanilla seasons (as the game has them), Florida Overhaul (seasons one after another, and every season can rain), or Random seasons
- **Florida Overhaul weather:** rain and storms in the dry seasons too, least in winter, with a 48-hour pause after winter rain; set how much with *Dry season rain*
- **Season chances:** 8 seasons, each on, off or with its own chance from 10% to 100%, plus how long seasons last
- **Weather chances:** set how often it rains, storms, or is foggy or cloudy, from 0% to 100%; the rain chance can apply all year or only in the rainy seasons
- **Hurricanes:** off, rare (the default), or a daily chance up to 100%; a hurricane rolls in smoothly with the weather schedule, in that season's own light
- **Menu changes come in smoothly:** a new weather choice applies from the next weather, never with a jump
- **Unseen season changes:** a new season is drawn at 06:00 and only comes in the dark of the night (22:00 to 04:50), behind the black screen as you wake from a sleep through the night, or behind a loading screen, so you don't see the light jump
- **Shuffle:** a new season at once from the menu, with another day's weather
- **Restarts and loading:** choose when a new season is drawn (restart, every load, or only once its days are over; best with one save)
- **Rain length:** up to 3 times longer
- **Falling snow:** the game's own white flakes, in winter only or in every season; set how often it snows in dry weather and how often instead of rain, 0% to 100% each (instead of rain, no rain falls or sounds), and in which dry weathers, rains and mission weathers it can snow; a White Christmas (24 to 26 December) and snow in missions on or off
- **Weather types:** the weathers of every season at any time (the default), or each season's own, as the game has them; never snow or hurricanes from it (tropical storms only where the season has them, or anywhere with hurricanes at a % chance); and the missions' own weathers in free roam too, each on or off
- **Weather preview:** pick a weather and see it right away, from the kinds of weather or from all 168 weather types by name
- **Day and night length:** 50% to 400%, set separately
- **Rain Fix built in:** works with your launcher's own Rain Fix on or off
- **Menu for keyboard and controller:** 5 colour themes, adjustable size, position and background, and a clock (in game, real time, or both)
- **16 languages:** English, French, German, Spanish, Portuguese (Brazil), Italian, Polish, Czech, Hungarian, Ukrainian, Russian, Turkish, Arabic, Chinese, Japanese and Korean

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

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini`, `.season` and `.log`. It does not write to your saves.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to the mod. To use another key or pad
combination, close the game and edit `menu_key` and `menu_pad`. The names are listed at the top of the file.

`sleep_delay_seconds` (default `3.94`) is how long after the clock jumps in a sleep the new season
and weather come in, to land on the dark moment as you wake. Change it if you see the change happen.

## Translations

The menu follows the language of Windows; change it in Menu settings. Each language is one text file in
`src/lang`. Corrections are welcome as an issue or a pull request.

## Reporting bugs

Open an issue and attach `DynamicWeatherSeasons.log` and `DynamicWeatherSeasons.ini` from the `mods` folder.
Copy the log **before starting the game again**: each start overwrites it.

## Credits

- **lagman** (kGierek): seasons, menu, this mod
- **sov87**: larp-weather-fix, which the weather code is based on
- **maxdoorman**: weather fix work in LarpCity (PR #3715)
- **SixEyedVixen**: review fixes to the weather code
- **Enlil** and **KetcappDev**: Rain Fix
- **VODKA** project: the game addresses this mod uses
- **ViceHook** and **MinHook** authors

This is a modified version of [larp-weather-fix](https://github.com/sov87/larp-weather-fix) by sov87 (GPL-3.0-or-later),
changed by lagman in December 2026: rebuilt as a ViceHook plugin, with season modes and chances, unseen season changes,
weather chances and time options, a weather preview, falling snow, weathers from every season and the missions',
a built-in Rain Fix and an in-game menu in 16 languages.

GPL-3.0-or-later, see `LICENSE`. Other licences: `THIRD-PARTY.txt`.
