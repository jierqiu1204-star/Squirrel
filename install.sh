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
            asset=808288872
            sha=7dd8981274cc1b5597a70edb8880aee95f8c95f068b80f681917c286d827af6b ;;
        Darwin/x86_64)
            asset=808288871
            sha=efec8aff251f374ac1e796d70ca5b932b8513c3fdf4729f07cf1191d1f383b5e ;;
        Linux/aarch64|Linux/arm64)
            asset=808288870
            sha=865dfd27cc165e6a60a9b5f0a8af0d8369cf19845459a4b9071a68172125463e ;;
        Linux/x86_64)
            asset=808288902
            sha=afe92faacba758a33ee6b6ee6d65b9c18c9919113f240522d1e35787bee9808c ;;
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
