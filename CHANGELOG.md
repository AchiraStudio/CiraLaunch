# Changelog

## 0.2.6

- Fixed: CiraLaunch could close by itself, often while a game was running, when an add-on script hit an error. Playtime was lost when it did.
- Playtime is now saved while you play, so a crash, power cut or forced shutdown loses 30 seconds at most.
- Added a log file (logs\\ciralaunch.log in the app data folder) to help track down problems.

## 0.2.5

- Fixed: Vodka games started from Vodka's own window are now detected, so playtime, sessions and achievement pop-ups work. Shader preparation is not counted.
- Fixed: for Vodka games started from CiraLaunch, Stop now closes the game, and an open Vodka window no longer keeps the session running.

## 0.2.4

- Fixed: achievement pop-ups now show the icon for achievements stored on your PC.

## 0.2.3

**Updating from 0.2.2:** download and run this installer once. Later versions install themselves.

- Automatic updates: new versions download in the background and install silently when you quit, or after 10 minutes idle in the tray. Never while a game is running. Turn it off under Settings > Updates.
- Add-on scripts: Lua scripts can supply achievements for games CiraLaunch cannot read itself (Settings > Add-ons).
- Vodka achievements: unlocks, progress and icons from the Achievements mod, using the data folder set in Vodka.
- Fixed: unlocked and total achievement counts now appear on Home and the library cards.

## 0.2.2

**ChiraLauncher is now CiraLaunch.** This is the first public release since 0.1.7.1, so it also includes everything listed under 0.2.0.

### Upgrading from ChiraLauncher
- CiraLaunch installs as a new app, next to ChiraLauncher. On first launch it copies your existing library and settings. Once you've checked them, uninstall ChiraLauncher.
- In-app updates are not switched on in this build. Download the next version from GitHub Releases.

### New
- **Now playing island.** A small pill at the top of the window shows the current song with its cover. Hover it for artist, album, seeking, shuffle and volume.
- **Smart music.** With shuffle on, launcher songs and your games' soundtracks take turns, and Home highlights the game whose song is playing.
- **Custom shortcut icons.** Use any image for a game's shortcuts; it is converted to .ico for you.
- **Better detection** of Unreal Engine games (including the WinGDK shipping exe), Microsoft Store titles, RUNE and other emulator files.
- Redesigned interface with an auto-hiding navigation bar, search (`Ctrl+K`), and new entrance animations.
- Game details and artwork from Steam, Xbox, IGDB, RAWG and SteamGridDB (the last three need your own API keys). Games without a Steam App ID are matched by name.
- Plainer wording and normal sentence-case text throughout.

### Fixed
- The right-click menu and the three-dots button did nothing.
- Session counts stayed at zero, and playtime was lost if you quit while a game was running.
- "Sync metadata" reported success without downloading anything.
- Button sounds failed to play on game pages.
- The folder scanner listed installers as games.
- Declining the administrator prompt now gives a clear message.
- Artwork was missing for newer Steam games.
- The tray menu and achievement overlay couldn't receive events.
- A desktop shortcut could start a game more than once.
- Creating shortcuts could overwrite a shortcut made by a game's installer.
- Unrelated programs with the same file name could be counted as a game.
- Adding a game failed silently on installs created since 0.1.3.

## 0.2.0

**A ground-up rebuild of the interface, plus in-app updates.**

### New
- **Brand new interface.** A calmer, faster design with a collapsible sidebar, a Home dashboard, grid and list library views, filters and sorting, and a redesigned game page.
- **Command palette.** Press `Ctrl+K` to jump to any game, page or action. `Ctrl+Enter` launches the selected game.
- **Collections.** Group games however you like and filter your library by collection.
- **In-app updates.** ChiraLauncher checks for new versions, shows the release notes and installs them for you. Manage it in Settings → Updates & about.
- **Now playing panel** in the sidebar with a live timer and a stop button.
- **Download speed limit** now actually limits download speed.
- **Close button behaviour.** Choose whether closing the window hides ChiraLauncher to the tray or quits it.
- Add a game by **Steam App ID** even when auto-detection can't find one.

### Faster
- The launcher starts with about half the JavaScript it used to, and pages load on demand.
- The library is virtualised, so it stays smooth with thousands of games.
- Background work is quieter: no always-on animations, no per-click database reads, and download polling backs off when idle or minimised.
- Folder scans and link resolving now work in parallel.
- Startup achievement scanning no longer competes with the rest of the app, and the database uses safer, faster settings.

### Fixed
- Removing shortcuts from the Edit dialog always failed.
- **Sync from Steam client** always errored.
- The first game you added never got desktop shortcuts.
- Launch splash windows were never closed, leaking one hidden window per shortcut launch.
- Typing a backtick opened the developer console.
- Right-click was blocked inside text fields.
- Steam descriptions are now sanitised before display.
- Removed settings that had no effect (upload limit, sequential download) and the notes field that never saved.

## 0.1.7

See the project README for the 0.1.7 release notes.
