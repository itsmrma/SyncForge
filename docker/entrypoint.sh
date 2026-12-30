#!/bin/sh
# SyncForge container entrypoint.
#
# Runs as root by default: applies UMASK, aligns a user/group with PUID/PGID,
# makes /config writable for that user, then drops privileges with gosu and
# execs the headless syncforge-web server.
set -eu

PUID="${PUID:-1000}"
PGID="${PGID:-1000}"
UMASK="${UMASK:-022}"

umask "$UMASK"

mkdir -p /config /media/source /media/dest

if [ "$(id -u)" = "0" ]; then
    # Ensure a group with GID $PGID exists (create one when the GID is free).
    group_name="$(getent group "$PGID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$group_name" ]; then
        groupadd -g "$PGID" syncforge
        group_name="syncforge"
    fi

    # Ensure a user with UID $PUID exists and belongs to that group.
    user_name="$(getent passwd "$PUID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$user_name" ]; then
        useradd -u "$PUID" -g "$group_name" -M -s /usr/sbin/nologin syncforge
    elif [ "$(id -gn "$user_name")" != "$group_name" ]; then
        usermod -g "$group_name" "$user_name"
    fi

    chown -R "$PUID:$PGID" /config

    exec gosu "$PUID:$PGID" /usr/local/bin/syncforge-web "$@"
fi

# Already running as a non-root user (e.g. `docker run --user`): no gosu hop.
exec /usr/local/bin/syncforge-web "$@"