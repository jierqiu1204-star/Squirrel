#!/bin/sh
set -eu

fail() {
    printf 'squ: %s\n' "$1" >&2
    exit 1
}

install_squ() {
    platform="$(uname -s)/$(uname -m)"
    case "$platform" in
        Darwin/arm64)
            asset=804044182
            sha=70f922452fcf5ea5f66144c25da7a7a50c56c2c36d37c71046ac7d36a7d456a5 ;;
        Darwin/x86_64)
            asset=804044166
            sha=118b32a2b6aecec66578a5153b878002d20404de9ca5c693bbc536b7e4bc82ba ;;
        Linux/aarch64|Linux/arm64)
            asset=804044187
            sha=4ebb8f869db6247eef97003fad8bec8a0872cbb3c732c812be94f44eda4f2378 ;;
        Linux/x86_64)
            asset=804044170
            sha=025adf5d77e546c61c5b19d3d79c4a7285e75989c56c0893fbadf4ab26bca110 ;;
        *) fail "Unsupported platform for the curl installer ($platform). See the installation options in the README." ;;
    esac

    dest=${SQUIRREL_INSTALL_DIR:-"$HOME/.local/bin"}
    mkdir -p "$dest"
    if [ -L "$dest/squ" ] || [ -d "$dest/squ" ]; then
        fail "$dest/squ is a link or directory. Choose another SQUIRREL_INSTALL_DIR."
    fi
    work=$(mktemp -d "$dest/.squ-install.XXXXXXXX")
    trap 'rm -rf "$work"' 0
    trap 'exit 1' HUP INT TERM

    token=${GH_TOKEN:-${GITHUB_TOKEN:-}}
    if [ -z "$token" ] && command -v gh >/dev/null 2>&1; then
        token=$(gh auth token --hostname github.com 2>/dev/null) || token=''
    fi
    if [ -n "$token" ]; then
        printf 'Authorization: Bearer %s\n' "$token"
    fi | curl -qfsSL --proto '=https' --proto-redir '=https' --retry 2 \
        -H @- -H 'Accept: application/octet-stream' -o "$work/archive" \
        "https://api.github.com/repos/jierqiu1204-star/Squirrel/releases/assets/$asset" \
        || fail "Download failed. Private releases need a GitHub account or GH_TOKEN with read access."

    if command -v sha256sum >/dev/null 2>&1; then
        digest=$(sha256sum < "$work/archive")
    else
        digest=$(shasum -a 256 < "$work/archive")
    fi
    [ "${digest%% *}" = "$sha" ] || fail "Archive SHA-256 does not match the release."
    tar -xzOf "$work/archive" squ > "$work/squ"
    chmod 755 "$work/squ"
    mv -f "$work/squ" "$dest/"
    printf 'Installed %s\n' "$dest/squ"
    case ":${PATH:-}:" in
        *":$dest:"*) ;;
        *) printf 'Add %s to your PATH to run squ from any directory.\n' "$dest" ;;
    esac
}

install_squ
