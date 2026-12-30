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
    # Ensure a group with GID $PGID exists. Reuse an existing group that
    # already owns the GID; otherwise update the dedicated `syncforge` group
    # to the new GID or create it when free, so container restarts with a
    # changed PGID succeed under `set -eu` instead of failing on a name
    # collision.
    group_name="$(getent group "$PGID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$group_name" ]; then
        if getent group syncforge >/dev/null 2>&1; then
            groupmod -g "$PGID" syncforge
        else
            groupadd -g "$PGID" syncforge
        fi
        group_name="syncforge"
    fi

    # Reuse an existing user with UID $PUID as-is: mutating its primary group
    # (usermod -g) could disturb unrelated host account configuration. Only
    # create or update the dedicated `syncforge` account when the UID is
    # free, so container restarts with a changed PUID succeed under `set -eu`
    # instead of failing on a name collision. gosu drops to the numeric
    # PUID:PGID pair regardless of group membership.
    user_name="$(getent passwd "$PUID" 2>/dev/null | cut -d: -f1)"
    if [ -z "$user_name" ]; then
        if getent passwd syncforge >/dev/null 2>&1; then
            usermod -u "$PUID" -g "$group_name" syncforge
        else
            useradd -u "$PUID" -g "$group_name" -M -s /usr/sbin/nologin syncforge
        fi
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