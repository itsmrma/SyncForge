#!/bin/sh
# SyncForge container entrypoint.
#
# Runs as root by default: applies UMASK, aligns a user/group with PUID/PGID,
# makes the config directory writable for that user, then drops privileges
# with gosu and execs the headless syncforge-web server.
set -eu

PUID="${PUID:-1000}"
PGID="${PGID:-1000}"
UMASK="${UMASK:-022}"
CONFIG_DIR="${SYNCFORGE_CONFIG_DIR:-/config}"

umask "$UMASK"

mkdir -p "$CONFIG_DIR" /media/source /media/dest

if [ "$(id -u)" = "0" ]; then
    # Ensure a group with GID $PGID exists (create one when the GID is free).
    group_name="$(getent group "$PGID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$group_name" ]; then
        groupadd -g "$PGID" syncforge
        group_name="syncforge"
    fi

    # Reuse an existing user with UID $PUID as-is: mutating its primary group
    # (usermod -g) could disturb unrelated host account configuration. Only
    # create the dedicated `syncforge` account when the UID is free. gosu
    # drops to the numeric PUID:PGID pair regardless of group membership.
    user_name="$(getent passwd "$PUID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$user_name" ]; then
        useradd -u "$PUID" -g "$group_name" -M -s /usr/sbin/nologin syncforge
    fi

    chown -R "$PUID:$PGID" "$CONFIG_DIR"

    # Give the dropped-privilege process a writable HOME (ffsubsync and the
    # media tooling write cache/config there) inside the config volume.
    HOME="$CONFIG_DIR"
    export HOME

    exec gosu "$PUID:$PGID" /usr/local/bin/syncforge-web "$@"
fi

# Already running as a non-root user (e.g. `docker run --user`): no gosu hop.
# Fall back to a writable HOME when the container runtime did not set one.
if [ -z "${HOME:-}" ] || [ ! -w "${HOME:-}" ]; then
    HOME=/tmp
    export HOME
fi

exec /usr/local/bin/syncforge-web "$@"