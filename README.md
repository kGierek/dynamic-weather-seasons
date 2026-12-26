# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`).

## Features

- **Season modes:** Vanilla seasons (as the game has them), Florida Overhaul (the next season is mostly a neighbouring one, and every season can rain), or Random seasons
- **Florida Overhaul weather:** rain and storms in the dry seasons too, least in winter, with a 48-hour pause after winter rain (not with *Eventful*)
- **Season chances:** 8 seasons, each on, off or with its own chance from 10% to 100%, plus how long seasons last
- **Weathers of each season:** winter, spring, summer and autumn each have a list of weathers, and you switch every one of them on or off. At first a season has the weathers the game has then. Set *Weathers from* to *every season* and all of them can come in each: heavy rain, thunderstorms and even hurricanes in winter too
- **Weather chances (with *Weather flow* off, or *Override Weather flow* on):** set how often it rains, storms, or is foggy or cloudy, from 0% to 100%, and make rain last up to 3 times longer. The rain chance can apply all year or only in the rainy seasons; in the Florida Overhaul, *Dry season rain* sets the others
- **Weather flow (*Eventful* by default):** the weather no longer jumps between unrelated kinds, and goes by the season and the time of day. *Eventful* brings one thing at a time: from a clear sky clouds gather, then comes a shower, a rain or a thunderstorm, and it clears up again, sometimes with fog first; or there is fog or wind between two clear skies. Some rains are over in 5 minutes of your time and others last half an hour, with any day and night length, and one in three turns into another kind of rain before it clears up. *Natural* is like real Florida weather, with calm winters, and showers that build up into storms and calm down again on rainy season afternoons. It has its own chances
- **Forecast in the phone:** the game's Weather app shows the weather this mod brings
- **Hurricanes:** off, rare (the default), or a daily chance up to 100%; a hurricane rolls in smoothly with the weather schedule, in the seasons that have it on
- **Menu changes come in smoothly:** a new weather choice applies from the next weather, never with a jump
- **Unseen season changes:** a new season is drawn at 06:00 and only comes in the dark of the night (22:00 to 04:50), behind the black screen as you wake from a sleep through the night, or behind a loading screen, so you don't see the light jump
- **Wet roads:** roads get wet little by little in every rain and dry after it, also while you sleep or skip time. *Roads get wet in* and *Roads dry in* set how long (5 and 30 minutes of in-game time by default). Puddles take 2.5 times as long. With *Wetting by weather* a heavy rain is faster than a drizzle, and with *Drying by weather* roads dry fastest when it is Sunny. Clear and High pressure take 1.25 times as long, Scattered clouds and Clouds 1.5 times, any other weather and the night twice as long
- **Shuffle:** a new season at once from the menu, with another day's weather
- **Restarts and loading:** choose when a new season is drawn (restart, every load, or only once its days are over; best with one save)
- **Snow (experimental, off by default):** the game's own snow, which it has but never turns on: on the ground, grass, trees, roofs and parked cars all the *Snow season* (Winter 1 and 2, or all year), and falling snow. Set how often a rain falls as snow, how often a dry weather brings snow, and in which weathers. White Christmas (24 to 26 December in real life) and snow in missions on or off
- **Snowfall:** light snow, heavy snow, sleet or a blizzard, by the weather or always the same. Set how much falls, how fast, and how far around you, from 27 to 108 m. The menu names the snow and the weather that brings it, such as *heavy snow (Heavy rain)*
- **No snow under the sea (off by default):** the bottom of the sea near you stays free of snow
- **Tire tracks (experimental):** wheels press down the snow, and new snow covers it again. A burnout or hard wheelspin digs down to the ground. Turn *Tracks stay snowy* off (it is on by default) and tires that pass more than once clear the snow too. Set how far you see the tracks and how long yours and everyone else's stay
- **Footprints and marks:** people leave prints of their shoes, animals and bodies leave theirs, on cars too. Fires, explosions and slides clear the snow, and a low helicopter blows it away down to a thin layer
- **Snow on cars:** it gathers on cars while snow falls and comes off as they drive
- **Bubble around you:** tracks near you stay longer than elsewhere, until you leave if you like
- **Mission weathers:** with *Weather flow* off, the missions' own weathers can come in free roam too, each on or off
- **Weather preview:** pick a weather and see it right away, from the kinds of weather or from all 168 weather types by name
- **Day and night length:** 50% to 400%, set separately
- **Newer Dynamic Weather Fix built in:** the weather changes by itself again in free roam. It is newer than the one in your launcher, so turn your launcher's **Dynamic Weather Fix OFF**
- **Improved Rain Fix built in:** it is newer than the one in your launcher, so turn your launcher's **Rain Fix OFF**. Rain comes with a grey sky of its own and gets stronger and weaker in waves. A rain that falls as snow keeps the weather's own light, and gets clouds if the sky was clear. Based on the Rain Fix by KetcappDev and Enlil
- **Rain distance:** rain falls up to 90 m around you instead of 20 m
- **Rain visibility:** choose how well you see the rain, near and far, from as the game has it to a downpour
- **Rain speed:** choose how fast the rain falls, from 50% to 150%
- **Blood (off by default):** falling snow, rain or both turn red
- **Menu for keyboard and controller:** 5 colour themes, adjustable size, position and background, and a clock (in game, real time, or both)
- **16 languages:** English, French, German, Spanish, Portuguese (Brazil), Italian, Polish, Czech, Hungarian, Ukrainian, Russian, Turkish, Arabic, Chinese, Japanese and Korean

## Install

1. Install **ViceHook**: https://github.com/0x000NULL/vicehook. If you use **VISE**, skip this step: it brings its own.
2. Your launcher's **Dynamic Weather Fix** and **Rain Fix** should be **OFF**, if it has them. This mod has newer versions of both built in and should override them by default.
3. Copy `DynamicWeatherSeasons.asi` into the `mods` folder, next to `ViceHook.dll`. With **VISE** it goes into the `plugins` folder instead. Keep only one copy.
4. Start the game, load your save and press **F12**, or hold **R1** and press **D-pad Left**.

PlayStation controllers may not open the menu on every setup. The keyboard always works.

With VISE, use version 0.9.9 or newer. Older ones keep frame generation off while this mod is installed.

**Darner:** with snow on, start the game twice after you install this mod or Darner makes its shaders anew. Darner reads its
shaders only as it starts, so the first start prepares those of the snow and the second one has all of it. The mod adds
them to Darner's own `render.pack`; none of Darner's are changed.

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini`, `.season`, `.beds`, `.parked` and `.log`. It does not write to your saves.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to `ViceHook.dll`: in `mods`, or with VISE in the folder above
`plugins`. To use another key or pad combination, close the game and edit `menu_key` and `menu_pad`. The names are
listed at the top of the file.

`sleep_delay_seconds` (default `3.94`) is how long after the clock jumps in a sleep the new season
and weather come in, to land on the dark moment as you wake. Change it if you see the change happen.

Tire tracks, snowfall, the bubble and rain distance have lighter settings for slower PCs. Footprints, marks,
snow on cars, helicopter wind and *No snow under the sea* need tire tracks on.

The first snowfall after you install a new version can stop the game for a few seconds while it builds a shader.

### Memory and performance

- Without snow the mod takes a few MB of memory and, on my PC, 0.03 to 0.06 ms of each frame.
- With snow it takes about 60 MB with the default settings and about 180 MB with everything on the highest.
- Most of that is *Tire tracks*: about 30 MB on low, 50 MB on normal (the default), 80 MB on high and 160 MB on ultra. If your PC is short of memory, choose a lower one.
- On the graphics card the pictures of the tracks usually take another 15 to 50 MB, and 50 to 120 MB with everything on the highest.
- In a simulation the memory did not grow, neither over hours of driving in the snow nor after hundreds of loads.

### Check for updates

Once at each start the mod asks GitHub if a newer version is out, and tells you with a short message and in the menu. It downloads nothing.
To turn it off: Menu settings, *Check for updates*.

## Translations

The menu follows the language of Windows; change it in Menu settings. Each language is one text file in
`src/lang`. Corrections are welcome as an issue or a pull request.

## Reporting bugs

Open an issue and attach `DynamicWeatherSeasons.log` and `DynamicWeatherSeasons.ini`, both next to `ViceHook.dll`.
Copy the log **before starting the game again**: each start overwrites it.

The mod does not start? Wait a minute, then look for the log next to `DynamicWeatherSeasons.asi` too. It says what is missing.

## Credits

- **lagman** (kGierek): seasons, menu, this mod
- **sov87**: larp-weather-fix, which the weather code is based on
- **maxdoorman**: weather fix work in LarpCity (PR #3715)
- **SixEyedVixen**: review fixes to the weather code
- **Enlil** and **KetcappDev**: Rain Fix
- **VODKA** project: the table of game addresses in `src/hooks.rs`
- **ViceHook** and **MinHook** authors
- **Darner** project: its shader converter, which makes the snow's shaders for Darner (in `vendor`; its own credits are in `vendor/darner-shader/NOTICE.md`)
- **RMK**, author of [Weather Probability Rebalance](https://www.nexusmods.com/cyberpunk2077/mods/3196) for Cyberpunk 2077: thank you for the inspiration and your great mods!

This is a modified version of [larp-weather-fix](https://github.com/sov87/larp-weather-fix) by sov87 (GPL-3.0-or-later),
changed by lagman in December 2026: rebuilt as a ViceHook plugin, with season modes and chances, unseen season changes,
weather chances, Weather flow and time options, a weather preview, native snow with tracks and footprints, weathers from every season and the missions',
a built-in Rain Fix and an in-game menu in 16 languages.

GPL-3.0-or-later, see `LICENSE`. Other licences: `THIRD-PARTY.txt`.

Source code: https://github.com/kGierek/dynamic-weather-seasons. Each release's tag (for example `v0.9.3`) holds the exact code that release was built from.

LibertyCity: https://libertycity.net/user/lagman-kgierek/
