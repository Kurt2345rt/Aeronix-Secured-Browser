# Aeronix Browser for Linux (early test version)

## Install (Ubuntu 24.04 or similar)

1. Install Rust from <https://rustup.rs>.
2. Install the libraries:

       sudo apt install build-essential libgtk-3-dev libwebkit2gtk-4.1-dev

3. From the top folder of this project:

       sh linux/install.sh

## What it does

- Warns about fake and look-alike addresses.
- Blocks the built-in list of ad and tracker networks.
- Changes `http` addresses to `https`.
- Removes tracking parts from links you click.
- Blocks popups you did not click, and refuses camera, microphone and location requests.
- Blocks other companies' cookies.
- Runs web pages in a sandbox.
- Private windows that keep nothing.
- Tabs and downloads.

## Not there yet

Saved passwords, bookmarks, history, settings, downloaded ad and phishing lists, and a ready-made
package.

## How tested it is

GitHub builds it on Ubuntu 24.04 and runs `aeronix-browser --self-test`. Nobody has used it by hand
on a real Linux desktop yet, and downloads are not covered by the test.
