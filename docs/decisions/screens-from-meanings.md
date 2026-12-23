# Screens from meanings

## Context

Open Home shows things of any plugin, and in a browser a plugin can bring its own widget. The Cardputer has no browser, 240 by 135 pixels and no touch.

## Decision

One thing fills the screen, and the screen is drawn from the meanings, the schemas and the level that Open Home gives for each property and action. The code has no name, type or branch for a plugin or a kind of device. What the words of the SDK do not cover is shown as a plain reading or left out.

## Rejected

- **A screen for each plugin.** It would look better for the few plugins somebody wrote it for, and a new plugin would show nothing until the firmware of every device is updated.
- **Pictures drawn by the portal.** The device would only show them, but every key would wait for the network, and Open Home would have to know this screen.
- **A list with menus.** More fits on the screen, but the words get small, and a lamp takes more keys.

## Consequences

- A plugin that is made tomorrow works without a change here.
- When something is worth showing and has no meaning yet, the word is added to the SDK first, as was done for the sky and the days of the weather.
- A plugin that describes its things poorly looks poor here.
