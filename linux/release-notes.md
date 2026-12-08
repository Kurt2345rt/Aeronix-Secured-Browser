**Early test version.** It passes its own tests on an Ubuntu 24.04 test machine, but nobody has used it by hand on a real Linux computer yet.

## Fixed in 0.2.1

- In gaming mode the sidebar covered the whole window, so the page looked empty.
- Sidebar apps such as Messenger stretched over the whole window.

## Install (Ubuntu 24.04 or newer, 64-bit Intel or AMD)

1. Download the `.deb` file below.
2. Open a terminal in your Downloads folder and run:

       sudo apt install ./aeronix-browser_0.2.1_amd64.deb

3. Open **Aeronix Browser** from your apps.

To remove it: `sudo apt remove aeronix-browser`

## What it has

- The same screens as the Windows browser
- Ad and tracker blocking, warnings for fake and look-alike addresses, HTTPS upgrades
- Private windows
- Gaming mode: sidebar apps, CPU and memory limits, sleeping tabs, mini games

## Not there yet

Saved passwords, tab groups, the full settings page and more. See `linux/README.md`.

## Open source

The Linux version is open source under the GNU GPL version 3 (`linux/LICENSE` lists the terms, `linux/README.md` the files it covers). The Windows and Android versions are not open source.
