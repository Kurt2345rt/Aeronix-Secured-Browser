#!/bin/sh
# Builds Aeronix Browser and installs it on this computer.
set -e
here=$(cd "$(dirname "$0")" && pwd)

cargo build --release --locked --manifest-path "$here/Cargo.toml"
sudo install -Dm755 "$here/target/release/aeronix-browser" /usr/local/bin/aeronix-browser
sudo install -Dm644 "$here/../assets/logo.png" /usr/local/share/pixmaps/aeronix-browser.png
sudo install -Dm644 "$here/aeronix-browser.desktop" /usr/local/share/applications/aeronix-browser.desktop

# Ubuntu lets only named programs set up the sandbox that web pages run in. This names Aeronix,
# and leaves that protection on for everything else.
if [ -f /etc/apparmor.d/abi/4.0 ]; then
    sudo install -m644 "$here/apparmor-profile" /etc/apparmor.d/aeronix-browser
    sudo apparmor_parser -r /etc/apparmor.d/aeronix-browser
fi

echo "Installed. Open Aeronix Browser from your apps, or run: aeronix-browser"
