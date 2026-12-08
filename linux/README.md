# Aeronix Browser for Linux (early test version)

It uses the same screens as the Windows browser. It is open source (see **Licence** below).

## Install (Ubuntu 24.04 or newer)

1. Download the `.deb` file from the Linux release on this project's **Releases** page.
2. In a terminal, from your Downloads folder: `sudo apt install ./aeronix-browser_0.2.1_amd64.deb`

## Or build it yourself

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
limit, typing sounds, pop-out video and memory use per tab.

## Licence

Copyright (C) 2026 Kurt Eronn Martin.

The Linux version is open source under the [GNU General Public License, version 3](LICENSE). That
covers the files that build it:

- everything in `linux/`
- in `crates/aeronix-browser/ui/`: `chrome.html`, `newtab.html`, `gaming.html`, `overlay.html`,
  `warning.html`, `arcade.html`, `common.css`, `widgets.js` and `widgets.css`
- `crates/aeronix-core/src/webcheck.rs`
- `assets/logo.png`

Everything else in this project, including the Windows and Android versions, is **not** open source.
The Rust libraries it uses keep their own licences.

## How tested it is

GitHub builds it on Ubuntu 24.04 and runs `aeronix-browser --self-test`. It has had only a little use
by hand, in a virtual machine. Downloads, menus and the sidebar apps' sign-in are not covered by the
test.
