#!/usr/bin/env bash
# このマシンの OS 向けのインストーラーを、cargo-packager で作る。
#
#   scripts/build-installers.sh [formats]     # 例: deb,appimage（省略すると、OS の既定）
#
# 設定は frontend/Cargo.toml の [package.metadata.packager]。リリースビルドも、その中で行う
# （beforePackagingCommand）。出力は target/packager/ の下:
#   Linux: yui-frontend_<version>_amd64.deb、yui-frontend_<version>_x86_64.AppImage
#   macOS: .dmg    Windows: NSIS の setup .exe
# 各 OS のインストーラーは、その OS の上でしか作れない。3 つの OS を作るには、GitHub の
# 手動実行のワークフロー .github/workflows/release-installers.yml を使う（すべて作ると時間が
# かかるので、手動実行だけ）。署名と公証はしていない（README の "Installing" を参照）。
set -euo pipefail

cd "$(dirname "$0")/.."

if ! cargo packager --version > /dev/null 2>&1; then
    echo "build-installers: cargo-packager is not installed (cargo install cargo-packager --locked)" >&2
    exit 1
fi

formats="${1:-}"
args=(--release)
if [ -n "$formats" ]; then
    args+=(-f "$formats")
fi

echo "build-installers: packaging yui $(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1) (the first release build takes a few minutes)"

status=0
cargo packager "${args[@]}" || status=$?

if (( status != 0 )); then
    # Workaround: cargo-packager (observed in v0.11.8) extracts and caches AppRun-x86_64 with
    # mode 0744, which recent appimagetool (continuous runtime-x86_64) rejects because it requires
    # at least mode 0755. Since the first run already populates the cache and builds .deb, fix the
    # cached AppRun permissions and retry only the AppImage format when group or other lacks +x.
    # Removal condition: remove this entire retry block (and the Linux split in
    # .github/workflows/release-installers.yml) once cargo-packager ships AppRun-x86_64 with
    # >= 0755 permissions upstream.
    apprun="$HOME/.cache/.cargo-packager/AppImage/AppRun-x86_64"
    if [[ "$(uname -s)" != "Linux" ]] \
        || [[ -n "$formats" && ",$formats," != *,appimage,* && ",$formats," != *,all,* ]] \
        || [[ ! -f "$apprun" ]]; then
        exit "$status"
    fi

    perm="$(stat -c %a "$apprun")"
    if (( (8#$perm & 8#011) == 8#011 )); then
        exit "$status"
    fi

    echo "build-installers: AppImage packaging failed; setting chmod 755 on $apprun (was $perm, cargo-packager 0744 workaround) and retrying -f appimage"
    chmod 755 "$apprun"
    cargo packager --release -f appimage

    if [[ -z "$formats" || ",$formats," == *,deb,* || ",$formats," == *,all,* ]]; then
        has_deb=0
        for deb in target/packager/*.deb; do
            if [[ -f "$deb" ]]; then
                has_deb=1
                break
            fi
        done
        if (( has_deb == 0 )); then
            echo "build-installers: AppImage retry succeeded, but expected .deb package is missing under target/packager/" >&2
            exit 1
        fi
    fi
fi

echo "build-installers: done"
ls -l target/packager/ | awk 'NR > 1 && $NF !~ /^\./ {print "  " $5 " bytes  target/packager/" $NF}'
