# Release notes

What changes for the users of each release, in their words. One section per release, newest first,
under a heading `## x.y.z (date)` (for example `## 0.2.0 (2026-12-01)`); `/solite-release` writes it
in the release commit, and `scripts/release.sh` takes the section whose heading is `## <version>`
alone or `## <version>` followed by a space and more text (`## 0.2.0` and `## 0.2.0 (date)`, never
`## 0.2.01`) as the text of the GitHub release and of `manifest.json`. A release with no section here is
refused before anything is built.

## 0.15.2 (2026-12-31)

Two people can log in at once, even right after a power cut.

- **A screen that has just logged in stays logged in**: when two screens logged in within the same few seconds, or while the box was getting the time after a power cut, one of them could be sent back to the login page.

## 0.15.1 (2026-12-31)

A box that carries on after a damaged file, and screens that stay logged in.

- **A screen stays logged in**: an answer lost on the network, or Solite open in two tabs, no longer sends you back to the login page.
- **A damaged file no longer keeps the home from starting**: when the file of the recipes, the modes or the settings cannot be read, the box sets it aside and starts with everything else. Settings > Resources names it. If the recipes' file is lost, set your recipes up again or restore a backup.
- **A save that fails is told**: Settings > Resources says which file the box can no longer write, and since when.
- **A backup is read whole before anything changes**: a backup file with an unreadable part is refused, and the home stays as it is.

## 0.15.0 (2026-12-30)

A year of curves on the box, equipments that say the truth, and a box that comes back right after a power cut.

- **A year of history**: the page of an equipment draws each of its measures (temperature, humidity, power, battery...) over 6 hours, 24 hours, 7 days, 30 days or a year. The box keeps the detail for 7 days, then the lowest, average and highest value of each day for a year, for up to 32 measures. The curves are kept across a restart; a power cut loses the last hour or so at most. They start at this update, and are not part of the backup file.
- **A silent sensor no longer reassures**: a smoke, leak, contact or motion sensor that has never reported shows a dash, no longer "OK" or "Closed", and so does a relay instead of "Off". The icon of a contact now matches its word.
- **Gates with two leaves**: the gate shows open as soon as one leaf is open, and closed only when both are.
- **A light on several modules is one light**: it shows on when one of them is on, and its button, its slider and its recipes drive them all.
- **A relay is no longer taken for a light**: a new relay or plug is proposed as a switch, and "Set up" lets you say that it drives a light, a heater or a water heater; a watering valve is proposed as a valve. "All lights on" cannot open a valve accepted as it is proposed. The equipments you already have do not change: check the type of a valve or a plug added as a light.
- **Two-output relays**: a heater, a water heater or a water valve can use one output of the relay. One made before that did not respond is repaired with "Change device" on its page.
- **The room's average counts every thermometer**: a sensor left out until now counts from this update, so **the temperature shown for a room can change**, and a recipe that follows it too. To leave out a probe in a freezer or in the soil: its equipment, Configuration, "What the sensor measures".
- **A room's Sensors tile tells the alert first**: smoke or a leak shows in red on the tile, before the temperature. A room's heating tile offers "on" and "off" only when a thermostat of the room can be switched, and a shutter with two motors counts once.
- **"Set up" and the equipment form agree**: a device set up right after pairing gets the same readings and commands as one added by hand; a water heater on one output of a two-output relay no longer shows the power of both.
- **Motion lights that follow you better**: this version prepares the box for the next update of the recipes "Motion Light" and "Motion Light (Dimmable)", offered separately in the recipe catalogue. With it, the recipe no longer takes its own switch-on or switch-off for somebody at the switch, and a sensor stuck on motion no longer switches the light on again after the maximum duration.
- **Menu**: the Discovery entry is gone; pairing is on the Devices page.
- **A new equipment shows what its device measures**: a plug, a light, a pump or a valve on a relay that meters shows its power and its energy; a shutter shows its battery, a thermostat its humidity and battery. The equipments you already have do not change: their page offers what is missing.
- **No energy total is ever erased for another**: the box counts the energy of 5 equipments, and one already counted always keeps its place. Lights, plugs and pumps leave two places free for the main meter and the production meter. To free a place, remove the `energy` reading of an equipment.
- **Orders no longer wait for a device that is silent**: an unplugged lamp costs its own order only, and a person's order goes first. When several devices are switched together, none is switched twice nor said failed by mistake. An order that did not get through is written in the log of the recipe that gave it; the box does not send it again later, since it could undo what somebody did at the wall switch.
- **After a power cut**: a box on a cable stays on its cable, even when the router starts after it, and finds its network again after a change of router. The schedules and the interface say so while the box does not know the time yet.
- **A home better kept**: the file system is written less often, and a cut during a start no longer puts the home's files at risk. Should they be lost, the box says so instead of showing a first install.
- **A page that shows the present**: after a phone's sleep or a lost network, the page connects again and reads the home again; an order that is refused is told; an equipment out of reach no longer offers commands.
- **A gate does not trust a dead sensor**: when the battery of its contact is flat, the gate reads unknown, no longer closed.
- **Security**: a slow client on the home's network can no longer hold up the box.
- **`solite.local` opens at once on a Mac**: the 5 second wait is gone.
- **The same names as Sowel**: the box now uses Sowel's names for on and off, and for a gate that is open. Nothing changes on screen. If your box is attached to a Sowel, update that Sowel to 1.109.0 or later first: an older one no longer counts the box's lights.
- **After this update, reload the pages left open** in a browser or on a phone: until then an old page can show a gate as unknown, or count the lights of a room wrong.

## 0.14.4 (2026-12-10)

See that the box hears its devices, and pair without leaving them.

- **Is the radio alive?** Settings > Resources shows when the box last heard one of its devices and how many messages it heard in the last hour; the line turns orange after an unusual silence (10 minutes with a plug or relay, 25 hours with battery sensors only).
- **Last seen**: the Devices list shows when each device was last heard, and it updates live.
- **Pairing from the Devices page**: "Allow pairing" opens a strip above your devices with the countdown and Stop; each device found comes first, marked "New", with "Set up" on its row. The Discovery entry of the menu leads there.
- **Security**: the serialization library is updated (its previous version was withdrawn).

## 0.14.3 (2026-12-08)

No false alarm after a start.

- **A calm start**: the box's first half hour after a start or an update no longer makes the Resources card read "Watch: responsiveness"; that half hour still shows on the 24 h line.

## 0.14.2 (2026-12-08)

A calmer Resources card.

- **No false alarm after an update**: the memory used while an update downloads no longer counts, so a normal update leaves the Resources card as it was.
- **Clearer colours**: the card's badge reads "Watch" in orange when its line says "Watch"; red is kept for a value in the red now, or for repeated crashes. The fast memory turns orange under 15 % free and red under 10 % free.

## 0.14.1 (2026-12-07)

One card for the box's resources.

- **Resources in one card**: Settings > Resources shows one card instead of two: the fast memory and the memory in % used, the responsiveness and the network over the last 24 hours or 30 days, then the recipes and the storage. The details of each day and of each recipe open on demand.
- **Security**: the JSON library is updated for two flaws published on 2026-12-07.

## 0.14.0 (2026-12-07)

The box on a cable, and its health over a month.

- **Ethernet**: plug a network cable before switching the box on and it uses it, no Wi-Fi needed, even for the first install. If the cable is pulled, the box restarts once on Wi-Fi.
- **`http://solite.local`**: the box answers at this short address as well as at its own `solite-xxxxxx.local`, so a first install needs no name to copy.
- **Health over time**: Settings > Resources shows four lines, the fast memory, the memory, the responsiveness and the network, over the last 24 hours or the last 30 days, with a one-line verdict ("Stable over the last 30 days" or what to watch); the details of each day open on demand.
- **A complete backup**: the backup file also keeps the installed recipes, the energy counters, the user accounts (on request) and the network settings (on request), so a box replaced or reflashed gets everything back.
- **Room for what comes next**: the firmware is about 250 KB smaller, and a box flashed from this release has application slots of 5 MB. A box updated from the interface keeps its 4 MB slots and works as before; this image fits them.
- **Steadier with many recipes**: the recipes' shared memory is set so the box keeps room for everything else, even in the worst case.

## 0.13.0 (2026-12-06)

The box joins Sowel, and runs on its own.

- **Attached to Sowel**: the box's rooms and equipments show in Sowel, which orders them and lists the box's recipes; the box stays editable while attached, and keeps working on its own when Sowel is away. The link card shows the box's IP address first, Copy buttons, the time left on the code, and whether Sowel is connected.
- **Updates seen on their own**: the box checks every hour for a new version and for newer recipes, so Solite and Sowel show them without anyone opening the Store (Settings > Version turns it off).
- **Wi-Fi with no computer**: a box with no network, or whose network is not found, opens its own Wi-Fi hotspot for 10 minutes after power-on; pick the home network from a phone. The box is then found at `http://solite-xxxxxx.local`.
- **Users**: an administrator and standard users, as in Sowel, with a Users page and My account; the language picker in My account.
- **A dashboard as Sowel's**, with equipment and zone tiles; a room's recipes, modes and commands on its page.
- **Energy**: meters and their hour, day, month and year counters, kept across a restart and a power cut; energy meters, appliances, awnings, doors, gates, pool pumps and covers, water heaters, heaters, water valves and the vmc as Sowel's.
- **More devices work out of the box**: 18 devices of Sonoff, Aqara, Schneider Electric and Legrand, and every output of a two-output relay.
- **Steadier**: readings and recipe state survive a power cut, saves no longer pause the radio, a stuck part of the box restarts it with its reason, the safe mode is shown on every page to administrators, and more room for recipes in memory.
- **A smaller firmware**, leaving room for what comes next.

## 0.12.0 (2026-11-29)

The room's page as Sowel's.

- **Two columns**, as in Sowel: a room's equipments on the left, its recipes on the right.
- **Every equipment works from its row**: switch and dim a light, switch a plug and see its power, open, stop, close or position a shutter, step a thermostat's setpoint. A click anywhere else on the row opens the equipment.
- **The rooms' tree folds and unfolds**, the room you are in always open.
- **The fast memory's bar** of Settings is green while the box keeps a comfortable margin above its 64 KB floor.
- **Settings' tabs** no longer touch the edge of the page.

## 0.11.0 (2026-11-29)

Settings as Sowel's.

- **Two tabs**, General (the home, the link with Sowel) and System (resources, health, updates, restart and reset), as in Sowel.
- **The version beside the title**, with a check button that says "Up to date" when nothing newer exists; a new version shows in red and installs after a confirmation.
- **A full-screen notice during an update or a restart**, which reloads the page once the box is back; a pill in the top bar and a red dot on Settings when an update is available.
- **The resources at a glance**: four bars in %, green, orange or red, and their detail one click away, with a bar per recipe.
- **The backup has its own page**, in the Administration block of the menu.

## 0.10.0 (2026-11-29)

24 hours of history.

- **The last 24 hours of a sensor**: an equipment's page draws the curve of its temperature,
  humidity, light, power... (a point every half hour, up to 8 curves on the box), as in Sowel.
  The curves start again after a restart.

## 0.9.0 (2026-11-29)

Recipes remember.

- **After a restart or an update**, each recipe keeps what it had noted (its state) and its last
  log lines; the box writes them at most every ten minutes, to spare its memory.
- **Fixes**: two tests of the host program no longer fail when the computer is busy.

## 0.8.0 (2026-11-29)

Monitoring.

- **The box's health**: Sowel's `/health` answers whether the box is up; a Supervisor card in
  Settings shows its restarts and its safe mode.
- **Updates tell their progress**: an available update, its progress and an error are announced
  live, as in Sowel, and shown on the Firmware update card.

## 0.7.0 (2026-11-29)

The box can be attached to a Sowel.

- **Attach to Sowel**: Settings shows a pairing code; Sowel exchanges it once for its own access.
  While attached, the box's pages read only (Sowel manages it); Detach in Settings ends the link at
  once. Sowel's side of the link comes with a coming Sowel version.

## 0.6.0 (2026-11-29)

The box proposes.

- **Set up a new device in a few clicks**: after pairing, a Set up button on the device proposes
  its equipment, lets you pick its room (or make one), then proposes the recipes that fit the
  room (light on motion, a button for the lights, the thermostat on presence), added in one
  click: the box installs the recipe from its catalogue if needed.
- **Fixes**: two update tests no longer depend on the box's own version.

## 0.5.0 (2026-11-29)

Modes, and a recipe form like Sowel's.

- **Modes**: day, night, away, or your own, as in Sowel. Modes may share a group: turning one
  on turns the others of its group off (Home, Away, Holidays). One tap switches a group's mode on
  the Modes page; the modes are in the backup.
- **The recipe form** groups its settings as in Sowel, and an equipment from any room can be
  picked (to watch the gate from the garage).

## 0.4.0 (2026-11-29)

Twice as many recipes, and the same API as Sowel.

- **Up to 8 recipes at once** (4 before): the recipes share one script engine, each in its own
  space; a recipe that misbehaves (too much memory, a loop) stops alone, the others keep running.
- **The same API as Sowel**: the recipes are under Sowel's `/plugins` (list, store, install,
  update, removal), the backup under `/backup`, with Sowel's answers; a tool made for Sowel works
  with the box. Removing a recipe keeps its automations, as in Sowel: reinstalling it starts them
  again.
- **The Resources card** shows the script engine's memory and when the recipe catalogue was last
  read.

## 0.3.2 (2026-11-28)

The schedule recipe no longer squeezes the box's memory.

- **`schedule-on-off` installs with room to spare**: loading a recipe with many settings used to
  take most of the box's fast internal memory for a moment; the recipe's description is now read
  and served as text, and the box keeps over three quarters of that memory free.
- Nothing changes in what the recipes show or do.

## 0.3.1 (2026-11-28)

More memory to spare with four recipes installed.

- **Four recipes, with room left**: the box keeps much more of its fast internal memory free
  while recipes are installed, updated or removed (the small blocks of memory now go to the
  larger memory where they fit), so that Wi-Fi and the radio never run short.
- **The recipe catalogue** is read once into a compact form, and its texts in every language are
  served whole, as Sowel's (groups and choices included).
- **The box's log** gives the memory free at each step of a recipe's install, update or
  removal, failed steps included.

## 0.3.0 (2026-11-28)

Five more of Sowel's recipes, and room for larger ones.

- **New recipes from the catalogue**, Sowel's own (same settings and texts):
  - `motion-light-dimmable`: dimmable lights on motion, a brightness per time slot;
  - `schedule-on-off`: on and off at set times or at sunrise and sunset, up to 3 windows a day;
  - `state-trigger-light`: lights on for a set time when an equipment changes state (the gate
    opens at night);
  - `presence-thermostat`: a thermostat at comfort when someone is in the room, lower when it is
    empty, with night mode and preheating (its mode switch on the card comes later);
  - `state-watch`: an alarm when something stays in a state too long (a door left open).
- **Larger recipes, more of them**: a recipe may be 32 KB; up to 4 different recipes are
  installed, each used up to 4 times (16 in all). The box refuses an install it has no memory for.
- **Recipes know the home's local time and weekday**, from its time zone.
- **The recipe form** takes text settings, a data of an equipment to watch, and hides the settings
  that do not apply, as Sowel's; number settings are sent as numbers.
- **Fixes**: a radio that closes at once is reported as closed on macOS too.

## 0.2.1 (2026-11-28)

Recipes become scripts you install without a new firmware, and the box recognises many more kinds
of devices. (0.2.0 was tagged but never published: its build failed; 0.2.1 is the same release.)

- **Recipes from a catalogue.** A recipe is now a JavaScript script, Sowel's own, signed with the
  recipe key: the Plugins page of Administration lists the catalogue
  (`mchacher/solite-recipes`), installs, updates and removes a recipe, or takes a signed file. No
  recipe is built in any more: `motion-light` (Sowel's 1.1.2, same settings and texts) is
  installed from the catalogue. An instance whose recipe is missing says "Recipe not installed".
- **More devices, recognised from the Zigbee standard** (no list of models):
  - metering plugs: power (W), energy (kWh) and current (A);
  - buttons and remotes: their `action` (on, off, toggle, brightness moves, scene recalls), each
    press reaching the recipes;
  - shutters: their position and the open, close, stop and go-to-position orders;
  - thermostats and radiator valves: the measured temperature, the heating setpoint and setting
    it (5 to 30 °C).
- **A Restart button** in the interface; an update now checks that the PSRAM is there before it
  keeps the new image.
- **Steadier on the box**: the scripts' stack moved out of the internal RAM, so two recipes of
  eight instances each fit and installs are no longer refused after a few of them; tighter bounds
  for the largest homes; a request whose body never comes holds the server 2 s instead of 5; a
  quiet mains device is asked before it is called offline.
- **Interface**: the Administration block sits at the bottom left, as in Sowel.

## 0.2.0 (2026-11-28)

Recipes become scripts you install without a new firmware, and the box recognises many more kinds
of devices.

- **Recipes from a catalogue.** A recipe is now a JavaScript script, Sowel's own, signed with the
  recipe key: the Plugins page of Administration lists the catalogue
  (`mchacher/solite-recipes`), installs, updates and removes a recipe, or takes a signed file. No
  recipe is built in any more: `motion-light` (Sowel's 1.1.2, same settings and texts) is
  installed from the catalogue. An instance whose recipe is missing says "Recipe not installed".
- **More devices, recognised from the Zigbee standard** (no list of models):
  - metering plugs: power (W), energy (kWh) and current (A);
  - buttons and remotes: their `action` (on, off, toggle, brightness moves, scene recalls), each
    press reaching the recipes;
  - shutters: their position and the open, close, stop and go-to-position orders;
  - thermostats and radiator valves: the measured temperature, the heating setpoint and setting
    it (5 to 30 °C).
- **A Restart button** in the interface; an update now checks that the PSRAM is there before it
  keeps the new image.
- **Steadier on the box**: the scripts' stack moved out of the internal RAM, so two recipes of
  eight instances each fit and installs are no longer refused after a few of them; tighter bounds
  for the largest homes; a request whose body never comes holds the server 2 s instead of 5; a
  quiet mains device is asked before it is called offline.
- **Interface**: the Administration block sits at the bottom left, as in Sowel.

## 0.1.1 (2026-11-26)

A small release that proves the update path: a box running 0.1.0 checks GitHub, downloads this one
and installs it by itself. Nothing else changes.

## 0.1.0 (2026-11-26)

The first release: Solite runs by itself in a Sonoff Dongle Max, with no server, no Docker and no
cloud.

- It forms its own Zigbee network through the Dongle Max's radio, pairs sensors and relays, and
  keeps them across a restart.
- It organises the home in zones and equipments, with Sowel's names and JSON, and runs the
  `motion-light` recipe: motion switches the light on, then off after the delay.
- It serves Sowel's interface and API (live events included) from the box itself, with Sowel's top
  bar: the home's name, the sun times and the connection.
- It asks for a password at the first start, protects every route with it, and can be reset to
  factory settings.
- It backs the whole box up to one encrypted file and restores it.
- It restarts itself when its engine stops, and falls back to a safe mode if it keeps failing.
- It updates itself from a signed release: it checks for a newer version, downloads it, installs it
  in the spare slot and goes back to the old one if the new one does not start.

Known limits: the Wi-Fi is set from the serial console (`scripts/box.sh wifi`), the access point for
a first set-up and Ethernet are not there yet, and the box serves HTTP, not HTTPS.

