#!/usr/bin/env bash
# PreToolUse (Edit|Write|NotebookEdit): block edits to secrets, certificates, lockfiles, a
# developer's own CMake presets, Cargo's credentials and .git internals.
# The same list in every repo: a lockfile is a lockfile whichever language the repo is in.
# Exit 2 = block (stderr goes back to Claude).

source "$(dirname "$0")/lib/hook-input.sh"
HOOK_INPUT=$(cat)
FILE_PATH=$(hook_field "$HOOK_INPUT" file_path)
[[ -z "$FILE_PATH" ]] && exit 0

NAME=$(basename "$FILE_PATH")
LOWER=$(printf '%s' "$NAME" | tr '[:upper:]' '[:lower:]')

block() {
  echo "Blocked: '$FILE_PATH' $1" >&2
  exit 2
}

case "$LOWER" in
  .env | .env.*) block "is an environment file. Environment files hold secrets; the user edits them manually." ;;
  *.pfx | *.p12 | *.pem | *.key | *.jks | *.keystore) block "is a key or certificate file. Never edit or create key material." ;;
  conan.lock) block "is Conan's lockfile. Regenerate it with 'conan lock create' (ask the user first: it can move dependencies to other versions); never edit it by hand." ;;
  cargo.lock) block "is Cargo's lockfile. Cargo maintains it; never edit it by hand. Change Cargo.toml and build, or ask the user before 'cargo update' (it moves dependencies to newer versions)." ;;
  package-lock.json | yarn.lock | pnpm-lock.yaml) block "is a lockfile. Run the package manager instead." ;;
  cmakeuserpresets.json) block "is a developer's own CMake presets file. It is personal and not committed; put shared presets in CMakePresets.json." ;;
esac

# Cargo's registry tokens: $CARGO_HOME/credentials.toml and the older credentials.
case "$FILE_PATH" in
  */.cargo/credentials | */.cargo/credentials.toml | .cargo/credentials | .cargo/credentials.toml)
    block "holds the user's registry token. The user runs 'cargo login' in their own terminal."
    ;;
esac

if [[ "$FILE_PATH" == */.git/* || "$FILE_PATH" == .git/* ]]; then
  block "is inside .git. Never edit git internals."
fi

exit 0
