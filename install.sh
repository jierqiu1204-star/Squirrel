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
            asset=774310132
            sha=9cbe3bfb5017b071d95b08ea91b96ec0e8fcc7c1e43b6099c18b18c6643daea4 ;;
        Darwin/x86_64)
            asset=774358099
            sha=ad2debab5877d0011ceaf1fe68bc87bdfb73c0350ab1a9c897075ba0e89d60eb ;;
        Linux/aarch64|Linux/arm64)
            asset=774358101
            sha=b1d3bb7f438b46c82322ee854fb6ca825c7451e12bf2fb90c96c277bc4991794 ;;
        Linux/x86_64)
            asset=774358082
            sha=4519e9dd38c21bb921b5728020fc27288b8d65dcbd22bdf9ab6397ace48425af ;;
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
