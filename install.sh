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
            asset=808943944
            sha=3d73df204ced12024964432bf018351bc847ea14fee6b78fa843fde6f2ce252f ;;
        Darwin/x86_64)
            asset=808943945
            sha=0db49acaf87516c7a33d2329b09247ac7c8c7ec8afa7d06765128e9973e3657f ;;
        Linux/aarch64|Linux/arm64)
            asset=808943913
            sha=20aa92314535a5e5ed399fdd038ce565ff9c654e79569322fd9820f5a3f7f5e4 ;;
        Linux/x86_64)
            asset=808943927
            sha=78c42e5b8f56ad17fe774ac1b472e33aaa762875aac4987f0b5287a69c89e103 ;;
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
        || fail "Could not download the release archive."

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
