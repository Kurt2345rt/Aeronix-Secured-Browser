#!/bin/sh
# Makes the file people download and install: linux/target/aeronix-browser_<version>_<arch>.deb
set -e
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)
arch=$(dpkg --print-architecture)
root="$here/target/package"

cargo build --release --locked --manifest-path "$here/Cargo.toml"

rm -rf "$root"
install -Dm755 "$here/target/release/aeronix-browser" "$root/usr/bin/aeronix-browser"
install -Dm644 "$here/../assets/logo.png" "$root/usr/share/pixmaps/aeronix-browser.png"
install -Dm644 "$here/aeronix-browser.desktop" "$root/usr/share/applications/aeronix-browser.desktop"
install -Dm644 "$here/LICENSE" "$root/usr/share/doc/aeronix-browser/copyright"
mkdir -p "$root/usr/share/aeronix-browser" "$root/DEBIAN"
sed 's#/usr/local/bin/#/usr/bin/#' "$here/apparmor-profile" > "$root/usr/share/aeronix-browser/apparmor-profile"

cat > "$root/DEBIAN/control" <<END
Package: aeronix-browser
Version: $version
Section: web
Priority: optional
Architecture: $arch
Depends: libc6 (>= 2.39), libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0 (>= 2.40)
Maintainer: Kurt Eronn Martin <165423245+Kurt2345rt@users.noreply.github.com>
Homepage: https://github.com/Kurt2345rt/Aeronix-Secured-Browser
Description: Aeronix Browser (early test version)
 A browser with ad and tracker blocking, warnings for dangerous addresses and a gaming mode.
END

# Ubuntu lets only named programs set up the sandbox that web pages run in. Installing names
# Aeronix and leaves that protection on for everything else; removing takes the name away again.
cat > "$root/DEBIAN/postinst" <<'END'
#!/bin/sh
set -e
if [ "$1" = configure ] && [ -f /etc/apparmor.d/abi/4.0 ]; then
    install -m644 /usr/share/aeronix-browser/apparmor-profile /etc/apparmor.d/aeronix-browser
    apparmor_parser -r /etc/apparmor.d/aeronix-browser || true
fi
END
cat > "$root/DEBIAN/postrm" <<'END'
#!/bin/sh
set -e
if [ "$1" = remove ] && [ -f /etc/apparmor.d/aeronix-browser ]; then
    apparmor_parser -R /etc/apparmor.d/aeronix-browser 2>/dev/null || true
    rm -f /etc/apparmor.d/aeronix-browser
fi
END
chmod 755 "$root/DEBIAN/postinst" "$root/DEBIAN/postrm"

dpkg-deb --root-owner-group --build "$root" "$here/target/aeronix-browser_${version}_${arch}.deb"
