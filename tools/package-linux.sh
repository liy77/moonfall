#!/usr/bin/env bash
# Packs dist/MoonFall for other PCs: a .deb and a .tar.gz with an installer that needs no root.
#
#   tools/package-linux.sh <version> <output folder>
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
version=${1:?version}
mkdir -p "${2:?output folder}"
out=$(cd -- "$2" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

entry() {
    cat <<D
[Desktop Entry]
Type=Application
Name=MoonFall
GenericName=Assistant
Comment=Talk to your PC. Luna listens, looks at the screen and does it.
Comment[pt_BR]=Fale com o seu PC. A Luna ouve, olha a tela e faz.
Exec=$1
Icon=moonfall
Terminal=false
Categories=Utility;Accessibility;
Keywords=assistant;voice;AI;Luna;
StartupWMClass=moonfall
StartupNotify=false
D
}

deb="$work/deb"
install -Dm755 "$root/dist/MoonFall" "$deb/usr/bin/moonfall"
install -Dm644 "$root/ui/assets/appicon.png" "$deb/usr/share/icons/hicolor/512x512/apps/moonfall.png"
install -Dm644 "$root/LICENSE" "$deb/usr/share/doc/moonfall/copyright"
install -Dm644 "$root/THIRD_PARTY_LICENSES.txt" "$deb/usr/share/doc/moonfall/THIRD_PARTY_LICENSES.txt"
mkdir -p "$deb/usr/share/applications" "$deb/DEBIAN"
entry moonfall > "$deb/usr/share/applications/io.github.liy77.MoonFall.desktop"
# The libraries the program links, as the packages of this system name them.
mkdir -p "$work/shlibs/debian"
printf 'Source: moonfall\n' > "$work/shlibs/debian/control"
libraries=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$deb/usr/bin/moonfall" | sed 's/^shlibs:Depends=//')
cat > "$deb/DEBIAN/control" <<D
Package: moonfall
Version: $version
Architecture: amd64
Maintainer: liy77 <liy77@users.noreply.github.com>
Section: utils
Priority: optional
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $libraries, pulseaudio-utils, at-spi2-core, xclip
Recommends: gstreamer1.0-plugins-good, gstreamer1.0-libav, libsecret-1-0
Homepage: https://github.com/liy77/moonfall
Description: Voice assistant that uses your PC for you
 Talk to your PC. Luna listens, looks at the screen and does it.
D
dpkg-deb --root-owner-group --build "$deb" "$out/moonfall_${version}_amd64.deb"

name="MoonFall-$version-linux-x64"
tree="$work/$name"
install -Dm755 "$root/dist/MoonFall" "$tree/MoonFall"
install -m644 "$root/ui/assets/appicon.png" "$tree/moonfall.png"
install -m644 "$root/LICENSE" "$root/THIRD_PARTY_LICENSES.txt" "$tree/"
{
    cat <<'D'
#!/usr/bin/env bash
# Puts MoonFall in the applications menu of this user. ./install.sh --remove takes it out.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
bin="$HOME/.local/bin/moonfall"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icon="$data/icons/hicolor/512x512/apps/moonfall.png"
entry="$data/applications/io.github.liy77.MoonFall.desktop"
if [ "${1:-}" = --remove ]; then
    rm -f "$bin" "$icon" "$entry"
    echo "MoonFall removed. Your settings stay in $data/moonfall."
    exit
fi
install -Dm755 "$here/MoonFall" "$bin"
install -Dm644 "$here/moonfall.png" "$icon"
mkdir -p "$(dirname -- "$entry")"
cat > "$entry" <<ENTRY
D
    entry '"$bin"'
    cat <<'D'
ENTRY
missing=$(ldd "$bin" | awk '/not found/ { print $1 }' | sort -u | tr '\n' ' ')
[ -z "$missing" ] || echo "Your system still needs these libraries: $missing"
echo "Installed: MoonFall is in the applications menu."
D
} > "$tree/install.sh"
chmod +x "$tree/install.sh"
tar -C "$work" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
ls -l "$out"
