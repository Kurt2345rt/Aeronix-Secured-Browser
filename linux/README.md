# Aeronix Browser for Linux (early test version)

It uses the same screens as the Windows browser.

## Install (Ubuntu 24.04 or similar)

1. Install Rust from <https://rustup.rs>.
2. Install the libraries:

       sudo apt install build-essential libgtk-3-dev libwebkit2gtk-4.1-dev

3. From the top folder of this project:

       sh linux/install.sh

## What it does

- Tab strip, toolbar, bookmarks bar and new tab page like Windows.
- Warns about fake and look-alike addresses.
- Blocks the built-in list of ad and tracker networks.
- Changes `http` addresses to `https`.
- Removes tracking parts from links you click.
- Blocks popups you did not click, and refuses camera, microphone and location requests.
- Blocks other companies' cookies and runs web pages in a sandbox.
- Private windows that keep nothing.
- Bookmarks, history, downloads and a few settings.

## Gaming mode (Ctrl+Shift+G)

- Sidebar with chat and media apps, and your own websites.
- CPU limit (needs systemd, as Ubuntu has) and memory limit.
- Background tabs sleep, and a tab limit.
- Mute, cache cleaner, themes, notes, screenshot and mini games.

## Not there yet

Compared with Windows: saved passwords, downloaded ad and phishing lists, the blocked-item counter,
the full settings page, tab groups, dragging a tab out into its own window, widgets, the network
limit, typing sounds, pop-out video, memory use per tab, and a ready-made package.

## How tested it is

GitHub builds it on Ubuntu 24.04 and runs `aeronix-browser --self-test`. Nobody has used it by hand
on a real Linux desktop yet. Downloads, menus and the sidebar apps' sign-in are not covered by the
test.
