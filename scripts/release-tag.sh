#!/usr/bin/env sh

# Three normal version components, optionally followed by a numbered gate.
valid_release_tag() {
    case "$1" in
        *[!v0-9.]*) return 1 ;;
    esac
    printf '%s\n' "$1" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(\.[1-9][0-9]*)?$'
}
