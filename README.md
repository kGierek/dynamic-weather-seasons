# Dynamic Weather & Seasons

Dynamic weather and changing seasons for GTA VI free roam, with an in-game menu.
A ViceHook plugin (`.asi`).

## Quick start

**With no setting touched:** the weather changes by itself in free roam, and a new season comes every 2 in-game days. Any season can have rain. There is no snow until you turn it on.

**Open the menu:** press **F12**, or hold **R1** and press **D-pad Right**. The arrow keys move and change, Enter opens, Backspace goes back. Below the options you read what the selected one does, and the keys or buttons of what you play with.

**Its sections:** *Seasons*, *Weather*, *Time*, *Snow* and *Settings*, at the top. **Q** and **E** go to the one before and after, on a controller **L1** and **R1** (on some controllers only with ViceHook 0.31 or newer).

**Get snow:** in the menu, set *Snow* to *every season*. The ground turns white right away.

With *winter only* snow lies only in Winter 1 and Winter 2. The top of the page *Snow* tells you why there is no snow now.

**In the menu:** a row with an arrow opens a page. A dimmed row with "-" does nothing with what else is chosen. Select it, and the line at the bottom says what to change.

**Keep the game's own seasons, with changing weather:** set *Season mode* to *vanilla seasons*. That is all.
- The story changes the season, as in the game. The mod adds no season of its own.
- Sun, clouds, rain, fog and storms still come and go by themselves. You do not have to open the menu again.
- *Season length* and the other options for seasons show "-": they are only for the other two season modes.
- *Weather flow* sets how the weather changes. Set it to *off* for the game's own schedule.

## Something does not work

**F12 does nothing**
- Another mod or your launcher may use F12. Open the menu with the controller: hold R1, press D-pad Right.
- Then look for `DynamicWeatherSeasons.log` next to `ViceHook.dll`. If it is not there, see the next point.

**There is no `DynamicWeatherSeasons.ini` or `.log`**
- The mod has not started. Check that `DynamicWeatherSeasons.asi` is in the right folder: `mods`, next to `ViceHook.dll`, or `plugins` with VISE.
- Get the newest [ViceHook](https://github.com/0x000NULL/vicehook). An old one cannot run this mod. Keep only one `ViceHook.dll`.
- Wait a minute after the game has started, then look for the log next to `DynamicWeatherSeasons.asi` too. It says what is missing.

**There is no snow**
- Open *Snow* in the menu. The top of that page says why, and what to choose.
- Did you just install or update the mod? Start the game twice, see [Install](#install).

**The menu says "Not running" and names another weather fix**
- Something else already changes the same parts of the game. The menu names the file if it is known.
- In your launcher, turn off **Dynamic Weather Fix** and **Rain Fix**, then restart the game. This mod has both built in.
- If the file is another mod, take that mod out.

**The menu key does something else too**
- In the menu: *Settings*, *Menu key*, Enter, then press the key you want. It is saved at once.
- The controller works the same way, in *Menu on the pad*.
- The menu does not open at all? Close the game and change `menu_key` in `DynamicWeatherSeasons.ini`.

## Features

**Seasons**
- **Season modes:** the game's own seasons, Florida Overhaul (the default) or random seasons
- **Florida Overhaul:** the next season is mostly a neighbouring one, and every season can have rain. The dry seasons have less, winter the least
- **Season length:** 1 to 7 in-game days
- **Season chances:** in *Seasons*, *Season settings*, each of the 8 seasons on, off, or with a chance of its own
- **Unseen season changes:** a new season comes in the dark of the night, while you sleep or behind a loading screen
- **Shuffle:** a new season at once from the menu
- **Restarts and loading:** a season can go on through them, or a new one can come each time

**Weather**
- **Weather flow, *eventful* (the default):** between two clear skies there is always something: rain, a storm, fog or wind
- **Weather flow, *natural*:** like real Florida weather, with calm winters and stormy rainy season afternoons
- **Weather chances:** how often it rains, storms, or is foggy or cloudy. They count with *Weather flow* off, or with *Your own chances* on
- **Weathers of each season:** switch every kind of weather on or off for winter, spring, summer and autumn
- **Weathers from every season:** thunderstorms and even hurricanes in winter too
- **Hurricanes:** off, rare (the default), or a chance for each day
- **Mission weathers:** the missions' own weathers can come in free roam, with *Weather flow* off
- **Weather preview:** pick any of the 168 weather types, and it comes in within seconds
- **Rare weather (experimental):** 16 weathers the game does not have: a solar eclipse, northern lights, shooting stars, stars that slowly circle the North Star, silent lightning, a lightning storm, a green sky with hail, the eye of a hurricane, a blood moon, ghost fog, dust from the Sahara, wildfire smoke, a sun shower with a rainbow, three suns, thundersnow and a whiteout. You can start each from the menu, the last two only with snow turned on. Turn on *They come by themselves* (off by default), and now and then one comes in its season, at its own time of day and out of a weather it goes with: northern lights on a clear winter night, a rainbow as a shower goes. Rarely, sometimes or often, and in any season if you like
- **Forecast in the phone:** the game's Weather app shows the weather this mod brings
- **Smooth changes:** a new weather choice applies from the next weather on, without a jump
- **Time of day:** pick an hour with left and right, in steps of half an hour, then confirm it to set the clock. **Transition speed** sets how fast the clock runs there, so you can watch the sky and the weather change, or it jumps
- **Day and night length:** 50% to 400%, set separately

**Rain**
- **Dynamic Weather Fix built in:** the weather changes by itself again in free roam. Turn it **off** in your launcher: this one is newer
- **Rain Fix built in:** rain falls in every wet weather, and gets stronger and weaker. Turn it **off** in your launcher: this one is newer. Based on the Rain Fix by KetcappDev and Enlil
- **How rain looks:** how far you see it (up to 90 m), how well, and how fast it falls
- **Wet roads:** roads get wet and dry little by little, also while you sleep: as fast as the weather makes them, or always in the time you set
- **By the weather:** heavy rain wets roads faster than drizzle, and the sun dries them fastest
- **Blood (off by default):** falling snow, rain or both turn red

**Snow (experimental, off by default)**
- **The game's own snow:** on the ground, grass, trees, roofs and parked cars, for all of a snowy season
- **When:** in Winter 1 and 2, or in every season
- **How much:** one strength for the city and one for everywhere else, from 25% to 300%. The more, the whiter trees, slopes and at last walls get
- **Snowfall:** rain falls as snow while snow lies. You can let dry weathers bring snow too
- **Kinds of snow:** light snow, heavy snow, sleet or a blizzard, by the weather or always the same
- **How snowfall looks:** how much, how fast, and how far around you (27 to 108 m)
- **White Christmas (off by default):** snow from 24 to 26 December, by your PC's date
- **Tire tracks:** wheels press the snow down and throw it up, burnouts dig deeper, and new snow covers it all again
- **Clear roads:** with *Tracks stay snowy* off, tires that pass more than once clear the snow
- **Worn streets:** cars wear the snow down, on busy streets to the asphalt and on quiet ones less, and people leave trails of footprints on sidewalks. Lanes merge, turn and go over junctions as traffic does. A night with snow covers all of it, and in the morning it is worn down again. You see it from far off, too. You can have it packed only, or turn it off
- **Wet asphalt and slush:** where cars clear the asphalt it is dark and wet, and the snow beside it turns into gray slush. You can turn that off
- **Footprints and marks:** people, animals and bodies leave prints. Shots, blows, feet and things that fall throw up snow. Fires and explosions clear it
- **Dry under roofs:** no snow lies under roofs, awnings and bridges. You can turn that off
- **Slippery snow:** tires hold less on snow, and nearly as usual where traffic wore it down. Fresh snow slows you down but stops a slide, packed snow is slicker, and off-road tires hold better. The police slip as much as you do, and other drivers brake earlier and take bends more slowly. Light (the default), medium, icy or off
- **Snow handling:** soft (the default) has tires let go little by little and catch again gently, precise has them answer at once
- **Cars on summer tires:** winter surprises some drivers. A few cars still have summer tires and slide on snow, fewer each day. Not in missions or while the police are after you. Few (the default), many or off
- **Snow from wheels:** how much snow flies up behind them, up to 300% of the usual, or none. More than 100% shows on roads and where the snow is partly gone: deep fresh snow already flies up as much as it can
- **Helicopters:** a low one blows the snow away
- **Snow on cars:** it gathers while snow falls and blows off as they drive, less and less as it runs out
- **Hand prints on cars (off by default):** hands leave prints in the snow on cars you climb, each finger where it lay
- **Bubble around you:** tracks near you stay longer than elsewhere
- **No snow under the sea (off by default):** the bottom of the sea near you stays free of snow

**Menu**
- **Keyboard and controller,** with a key and a combination you choose. It shows the keys of the keyboard or the buttons of your controller: PlayStation, Xbox or Nintendo
- **Off by default:** pages with the extras that do nothing until you turn them on
- **Looks:** neon lights with a sign for the weather, or plain thin lines, and its size, position, background and clock
- **Slow motion:** while the menu is open the game goes on at 10% of its speed, or at the speed you set. One press turns that off and on from every page: Triangle (Y), or T on the keyboard. You can choose others. Rain and snow in the weather preview still fall at normal speed

## Install

1. Install **ViceHook**: https://github.com/0x000NULL/vicehook. If you use **VISE**, skip this step: it brings its own.
2. Your launcher's **Dynamic Weather Fix** and **Rain Fix** should be **OFF**, if it has them. This mod has newer versions of both built in and should override them by default.
3. Copy `DynamicWeatherSeasons.asi` into the `mods` folder, next to `ViceHook.dll`. With **VISE** it goes into the `plugins` folder instead. Keep only one copy.
4. Start the game, load your save and press **F12**, or hold **R1** and press **D-pad Right**. On the first start a message tells you this too.

PlayStation controllers may not open the menu on every setup. Use the keyboard there.

With VISE, use version 0.9.9 or newer.

**Important: start the game twice** after you install or update this mod. The first start prepares the snow and the skies, the second one has all of it.

Darner, Suspect Native and the native version of Tequila need this again whenever they prepare their shaders anew, so after most of their
updates. The mod adds its shaders to the launcher's own `render.pack`; none of the launcher's are changed.

To remove it, delete `DynamicWeatherSeasons.asi`, `.ini`, `.season`, `.beds`, `.parked`, `.rare` and the `.log` files. It does not write to your saves.
The menu's pictures are kept in the folder `DynamicWeatherSeasons` of Windows' temporary files (`%TEMP%`), a few MB at most.

## Settings

The menu saves to `DynamicWeatherSeasons.ini`, next to `ViceHook.dll`: in `mods`, or with VISE in the folder above
`plugins`. The menu key and the pad combination can be set in the menu, or in that file as `menu_key` and `menu_pad`
with the game closed. The names are listed at the top of the file.

`sleep_delay_seconds` (default `3.94`) is how long after the clock jumps in a sleep the new season
and weather come in, to land on the dark moment as you wake. Change it if you see the change happen.

Tire tracks, snowfall, the bubble and rain distance have lighter settings for slower PCs. *Worn streets*, *Dry under roofs*, *Cars on summer tires*, footprints, marks,
snow blown off cars, helicopter wind and *No snow under the sea* need tire tracks on. Without them all cars have the same snow, as much as fell.

The first snowfall after you install a new version can stop the game for a few seconds while it builds a shader.

### Memory and performance

- Without snow the mod takes a few MB of memory and, on my PC, 0.03 to 0.06 ms of each frame.
- With snow it takes about 95 MB with the default settings and about 270 MB with everything on the highest.
- Most of that is *Tire tracks*: about 40 MB on low, 65 MB on normal (the default), 100 MB on high and 200 MB on ultra. *Worn streets* take another 10 to 60 MB in a town, less with shorter tracks. If your PC is short of memory, choose a lower one.
- On the graphics card the pictures of the tracks usually take another 15 to 50 MB, and 50 to 120 MB with everything on the highest.
- In a simulation the memory did not grow, neither over hours of driving in the snow nor after hundreds of loads.

### Check for updates

Once at each start the mod asks GitHub if a newer version is out, and tells you with a short message and in the menu. It downloads nothing.
To turn it off: *Settings*, *Check for updates*.

## Translations

Choose *Settings*, *Language* to switch languages with Left and Right. The change takes effect immediately and is saved
to `DynamicWeatherSeasons.ini`. *Auto* follows the Windows display language and falls back to English.

For now, the choices are *Auto* and *English*. The translations of earlier versions are kept, one text file for
each language in `src/lang`, and come back once they are complete. Corrections are welcome as an issue or a pull request.

For contributors: keep the existing keys in order, then append translated lines from `AWAITING` in `src/lang.rs` in the
order listed there. Use `English = translation` and keep the same number of `{}` placeholders and `|` line breaks.
Run `cargo test --lib lang::tests` to check your table. Other languages can stay unfinished.

For maintainers: add a reviewed language code to `OFFERED` to expose it in Settings. The tests then require every key
for that language. Keep `auto` and `en` first. Saved preferences for unavailable languages are preserved.

## Reporting bugs

Open an issue and attach `DynamicWeatherSeasons.log` and `DynamicWeatherSeasons.ini`, both next to `ViceHook.dll`.
Each start begins a new log. Those of the last two starts stay beside it, as `DynamicWeatherSeasons.previous.log` and `.previous2.log`.

## Credits

- **lagman** (kGierek): seasons, menu, this mod
- **sov87**: larp-weather-fix, which the weather code is based on
- **maxdoorman**: weather fix work in LarpCity (PR #3715)
- **SixEyedVixen**: review fixes to the weather code
- **Enlil** and **KetcappDev**: Rain Fix
- **VODKA** project: the table of game addresses in `src/hooks.rs`
- **ViceHook** and **MinHook** authors
- **The Damion Project Authors:** the font Damion, for the titles of the menu
- **Darner** project: its shader converter, which makes the snow's shaders for Darner (in `vendor`; its own credits are in `vendor/darner-shader/NOTICE.md`)
- **RMK**, author of [Weather Probability Rebalance](https://www.nexusmods.com/cyberpunk2077/mods/3196) for Cyberpunk 2077: thank you for the inspiration and your great mods!

This is a modified version of [larp-weather-fix](https://github.com/sov87/larp-weather-fix) by sov87 (GPL-3.0-or-later),
changed by lagman in December 2026: rebuilt as a ViceHook plugin, with season modes and chances, unseen season changes,
weather chances, Weather flow and time options, a weather preview, native snow with tracks and footprints, weathers from every season and the missions',
a built-in Rain Fix and an in-game menu.

GPL-3.0-or-later, see `LICENSE`. Other licences: `THIRD-PARTY.txt`.

Source code: https://github.com/kGierek/dynamic-weather-seasons. Each release's tag (for example `0.9.5`) holds the exact code that release was built from.

LibertyCity: https://libertycity.net/user/lagman-kgierek/
