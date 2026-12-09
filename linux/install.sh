#!/bin/sh
# Builds Thoren Browser and installs it on this computer.
set -e
here=$(cd "$(dirname "$0")" && pwd)

cargo build --release --locked --manifest-path "$here/Cargo.toml"
sudo install -Dm755 "$here/target/release/thoren-browser" /usr/local/bin/thoren-browser
sudo install -Dm644 "$here/../assets/logo.png" /usr/local/share/pixmaps/thoren-browser.png
sudo install -Dm644 "$here/thoren-browser.desktop" /usr/local/share/applications/thoren-browser.desktop

# Ubuntu lets only named programs set up the sandbox that web pages run in. This names Thoren,
# and leaves that protection on for everything else.
if [ -f /etc/apparmor.d/abi/4.0 ]; then
    sudo install -m644 "$here/apparmor-profile" /etc/apparmor.d/thoren-browser
    sudo apparmor_parser -r /etc/apparmor.d/thoren-browser
fi

echo "Installed. Open Thoren Browser from your apps, or run: thoren-browser"
