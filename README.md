# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`).

## Features

- **Season modes:** Vanilla seasons (as the game has them), Florida Overhaul (seasons one after another, and every season can rain), or Random seasons
- **Florida Overhaul weather:** rain and storms in the dry seasons too, least in winter, with a 48-hour pause after winter rain; set how much with *Dry season rain*
- **Season chances:** 8 seasons, each on, off or with its own chance from 10% to 100%, plus how long seasons last
- **Weather chances:** set how often it rains, storms, or is foggy or cloudy, from 0% to 100%; the rain chance can apply all year or only in the rainy seasons
- **Weather flow (*Eventful* by default):** the weather no longer jumps between unrelated kinds. Clouds gather, it gets overcast, showers turn into rain or a storm, and then the sky clears the same way, depending on the season and the time of day. *Eventful* always brings rain, a storm, fog or wind between two clear skies; *Natural* is like real Florida weather, with calm winters and afternoon storms in the rainy season. It has its own chances; *Override Weather flow* makes it use yours
- **Forecast in the phone:** the game's Weather app shows the weather this mod brings
- **Hurricanes:** off, rare (the default), or a daily chance up to 100%; a hurricane rolls in smoothly with the weather schedule, in that season's own light
- **Menu changes come in smoothly:** a new weather choice applies from the next weather, never with a jump
- **Unseen season changes:** a new season is drawn at 06:00 and only comes in the dark of the night (22:00 to 04:50), behind the black screen as you wake from a sleep through the night, or behind a loading screen, so you don't see the light jump
- **Shuffle:** a new season at once from the menu, with another day's weather
- **Restarts and loading:** choose when a new season is drawn (restart, every load, or only once its days are over; best with one save)
- **Rain length:** up to 3 times longer
- **Snow (experimental):** the game's own snow, which it has but never turns on: on the ground, grass, trees, roofs and parked cars all the snow season (Winter 1 and 2, or all year), and falling snow. Set how often a rain falls as snow, how often a dry weather brings snow, and in which weathers. White Christmas (24 to 26 December in real life) and snow in missions on or off
- **Snowfall:** light snow, heavy snow, sleet or a blizzard, by the weather or always the same. Set how much falls and how far around you, from 27 to 108 m
- **No snow under the sea (off by default):** the bottom of the sea near you stays free of snow
- **Tire tracks (experimental):** wheels press down the snow, and new snow covers it again. A burnout or hard wheelspin digs down to the ground. Turn *Tracks stay snowy* off (it is on by default) and tires that pass more than once clear the snow too. Set how far you see the tracks and how long yours and everyone else's stay
- **Footprints and marks:** people leave prints of their shoes, animals and bodies leave theirs, on cars too. Fires, explosions and slides clear the snow, and a low helicopter blows it away down to a thin layer
- **Snow on cars:** it gathers on cars while snow falls and comes off as they drive
- **Bubble around you:** tracks near you stay longer than elsewhere, until you leave if you like
- **Weather types:** the weathers of every season at any time (the default), or each season's own, as the game has them; never snow or hurricanes from it (tropical storms only where the season has them, or anywhere with hurricanes at a % chance); and the missions' own weathers in free roam too, each on or off
- **Weather preview:** pick a weather and see it right away, from the kinds of weather or from all 168 weather types by name
- **Day and night length:** 50% to 400%, set separately
- **Newer Dynamic Weather Fix built in:** the weather changes by itself again in free roam. This is a newer version of the fix than the one in the launchers and replaces it, so turn your launcher's **Dynamic Weather Fix OFF**
- **Improved Rain Fix built in:** your launcher's own Rain Fix can stay on or off, this one is improved: rain gets stronger and weaker in waves, and each weather keeps its own light. Based on the Rain Fix by KetcappDev and Enlil
- **Rain distance:** rain falls up to 90 m around you instead of 20 m
- **Rain visibility:** choose how well you see the rain, near and far, from as the game has it to a downpour
- **Rain speed:** choose how fast the rain falls, from 50% to 150%
- **Blood (off by default):** falling snow, rain or both turn red
- **Menu for keyboard and controller:** 5 colour themes, adjustable size, position and background, and a clock (in game, real time, or both)
- **16 languages:** English, French, German, Spanish, Portuguese (Brazil), Italian, Polish, Czech, Hungarian, Ukrainian, Russian, Turkish, Arabic, Chinese, Japanese and Korean

## Install

1. Install **ViceHook**: https://github.com/0x000NULL/vicehook
2. If your launcher has a **Dynamic Weather Fix** option, turn it **OFF**. This mod replaces it and does not run beside it. Its **Rain Fix** can stay on or off: this mod has its own, improved one.
3. Copy `DynamicWeatherSeasons.asi` into the `mods` folder, next to `ViceHook.dll`.
4. Start the game, load your save and press **F12**, or hold **R1** and press **D-pad Left**.

PlayStation controllers may not open the menu on every setup. The keyboard always works.

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini`, `.season` and `.log`. It does not write to your saves.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to the mod. To use another key or pad
combination, close the game and edit `menu_key` and `menu_pad`. The names are listed at the top of the file.

`sleep_delay_seconds` (default `3.94`) is how long after the clock jumps in a sleep the new season
and weather come in, to land on the dark moment as you wake. Change it if you see the change happen.

Tire tracks, snowfall, the bubble and rain distance have lighter settings for slower PCs. Footprints, marks,
snow on cars, helicopter wind and *No snow under the sea* need tire tracks on.

The first snowfall after you install a new version can stop the game for a few seconds while it builds a shader.

### Check for updates

Once at each start the mod asks GitHub if a newer version is out, and tells you with a short message and in the menu. It downloads nothing.
To turn it off: Menu settings, *Check for updates*.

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
- **VODKA** project: the table of game addresses in `src/hooks.rs`
- **ViceHook** and **MinHook** authors

This is a modified version of [larp-weather-fix](https://github.com/sov87/larp-weather-fix) by sov87 (GPL-3.0-or-later),
changed by lagman in December 2026: rebuilt as a ViceHook plugin, with season modes and chances, unseen season changes,
weather chances, Weather flow and time options, a weather preview, native snow with tracks and footprints, weathers from every season and the missions',
a built-in Rain Fix and an in-game menu in 16 languages.

GPL-3.0-or-later, see `LICENSE`. Other licences: `THIRD-PARTY.txt`.

Source code: https://github.com/kGierek/dynamic-weather-seasons. Each release's tag (for example `0.9.1`) holds the exact code that release was built from.

LibertyCity: https://libertycity.net/user/lagman-kgierek/
