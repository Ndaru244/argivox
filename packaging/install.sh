#!/bin/sh
set -eu
cd "$(dirname "$0")"
id=io.github.Ndaru244.Argivox
bin=$HOME/.local/bin/argivox
data=${XDG_DATA_HOME:-$HOME/.local/share}
launcher=$data/applications/$id.desktop
icon=$data/icons/hicolor/512x512/apps/$id.png
case "$data" in /*) ;; *) exit 1 ;; esac
case "$bin" in *[!a-zA-Z0-9/._\ -]*) echo "Unsupported home path" >&2; exit 1 ;; esac
launcher_content() {
    sed "s|^Exec=.*|Exec=\"$bin\"|" "$id.desktop"
}
case "${1:-install}" in
install)
    test "$(uname -m)" = x86_64
    libs=$(LC_ALL=C ldd ./argivox 2>&1) || { echo "$libs" >&2; exit 1; }
    case "$libs" in *"not found"*) echo "$libs" >&2; exit 1 ;; esac
    for file in "$bin" "$icon" "$launcher"; do
        if [ -e "$file" ] || [ -L "$file" ]; then
            echo "Already exists: $file. Uninstall the previous version first." >&2
            exit 1
        fi
    done
    install -Dm755 argivox "$bin"
    install -Dm644 "$id.png" "$icon"
    launcher_content | install -Dm644 /dev/stdin "$launcher"
    echo "Installed $bin"
    ;;
uninstall)
    cmp argivox "$bin"
    cmp "$id.png" "$icon"
    launcher_content | cmp - "$launcher"
    rm -- "$bin" "$launcher" "$icon"
    ;;
*) exit 2 ;;
esac
