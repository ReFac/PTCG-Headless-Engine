#!/bin/sh
# Compatibility entry point. All experts now use tournament registrations.
set -eu
exec "$(dirname "$0")/event-training.sh" "$@"
