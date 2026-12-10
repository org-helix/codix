#!/usr/bin/env bash
# Builds dist/codix-linux.deb (amd64) for Debian, Ubuntu and their derivatives.
# Run on Linux from the repository root, after build-appimage.sh (or `cargo build --release`):
# it packages target/release/codix as is, without compiling again.
set -euo pipefail
umask 022

bin=target/release/codix
[ -x "$bin" ] || { echo "$bin not found: run cargo build --release --locked first" >&2; exit 1; }

field() { sed -n "s/^$1 = \"\(.*\)\"$/\1/p" Cargo.toml | head -n1; }
version=$(field version)
homepage=$(field repository)
description=$(field description)

root=dist/deb
rm -rf "$root" dist/codix-linux.deb
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
  "$root/usr/share/icons/hicolor/256x256/apps" "$root/usr/share/icons/hicolor/scalable/apps" \
  "$root/usr/share/doc/codix"
install -m 755 "$bin" "$root/usr/bin/codix"
install -m 644 packaging/linux/codix.desktop "$root/usr/share/applications/"
install -m 644 assets/icon/codix.png "$root/usr/share/icons/hicolor/256x256/apps/"
install -m 644 assets/icon/codix.svg "$root/usr/share/icons/hicolor/scalable/apps/"
cat > "$root/usr/share/doc/codix/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: codix
Source: $homepage

Files: *
Copyright: Helix contributors
License: GPL-3.0-only
 On Debian systems, the full text of the GNU General Public License
 version 3 can be found in /usr/share/common-licenses/GPL-3.
EOF
chmod 644 "$root/usr/share/doc/codix/copyright"

# Linked libraries (libc, libgcc), when dpkg-shlibdeps is available. It wants a debian/control.
depends=
if command -v dpkg-shlibdeps >/dev/null; then
  work=$(mktemp -d)
  mkdir "$work/debian"
  printf 'Source: codix\n\nPackage: codix\nArchitecture: amd64\n' > "$work/debian/control"
  depends=$(cd "$work" && dpkg-shlibdeps -O "$OLDPWD/$root/usr/bin/codix" | sed -n 's/^shlibs:Depends=//p')
  rm -rf "$work"
fi
# Loaded with dlopen at run time (winit and glutin), so invisible to dpkg-shlibdeps.
depends="${depends:+$depends, }libxkbcommon0, libgl1 | libegl1, libwayland-client0, libx11-6, libxcursor1, libxrandr2, libxi6"

cat > "$root/DEBIAN/control" <<EOF
Package: codix
Version: $version
Architecture: amd64
Maintainer: Helix <https://github.com/org-helix>
Section: editors
Priority: optional
Homepage: $homepage
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Depends: $depends
Description: $description
EOF

dpkg-deb --build --root-owner-group "$root" dist/codix-linux.deb
echo "dist/codix-linux.deb"
