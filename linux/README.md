# Aeronix Browser for Linux (early test version)

It uses the same screens as the Windows browser. It is open source (see **Licence** below).

## Install (Ubuntu 24.04 or newer)

1. Download the `.deb` file from the Linux release on this project's **Releases** page.
2. Open a terminal and run: `sudo apt install ~/Downloads/aeronix-browser_0.4.1_amd64.deb`

## Or build it yourself

1. Install Rust from <https://rustup.rs>.
2. Install the libraries:

       sudo apt install build-essential libgtk-3-dev libwebkit2gtk-4.1-dev

3. From the top folder of this project:

       sh linux/install.sh

## What it does

- Tab strip, toolbar, bookmarks bar, menus and new tab page like Windows.
- The side panel (Shields, downloads, bookmarks), the Settings page and the History page.
- Tab groups, suggestions under the address bar, find on page, print and four themes.
- Warns about fake and look-alike addresses.
- Blocks the built-in list of ad and tracker networks, and can be turned off for one site.
- Changes `http` addresses to `https`, and asks first if a site has no secure version.
- Removes tracking parts from links you click.
- Blocks popups you did not click, and refuses camera, microphone and location requests.
- Blocks other companies' cookies and runs web pages in a sandbox.
- Private windows that keep nothing.

## Gaming mode (Ctrl+Shift+G)

- Sidebar with chat and media apps, and your own websites.
- CPU limit (needs systemd, as Ubuntu has) and memory limit.
- Background tabs sleep, and a tab limit.
- Mute, cache cleaner, themes, notes, screenshot and mini games.

## Not there yet

Compared with Windows: saved passwords, downloaded ad and phishing lists, the blocked-item counter,
dragging a tab out into its own window, widgets, the network limit, typing sounds, pop-out video,
memory use per tab, vertical tabs, split view, focus mode, the reading list, the safety check,
translating and extensions.

## Licence

Copyright (C) 2026 Kurt Eronn Martin.

The Linux version is free software under the [GNU General Public License, version 3](LICENSE), like
the rest of this project. The names "Aeronix Antivirus" and "Aeronix Browser" and the logo are not
licensed: a changed version you share must use a different name and logo. See
[NOTICE.md](../NOTICE.md).

The Rust libraries it uses keep their own licences.

## How tested it is

GitHub builds it on Ubuntu 24.04 and runs `aeronix-browser --self-test`. It has had only a little use
by hand, in a virtual machine. Downloads, menus and the sidebar apps' sign-in are not covered by the
test.
