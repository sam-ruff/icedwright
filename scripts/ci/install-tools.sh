#!/usr/bin/env bash
# Installs prebuilt CI tools listed in scripts/ci/tools.toml, each checked against its SHA-256,
# into Cargo's bin directory: `install-tools.sh cargo-nextest cargo-hack`.
set -euo pipefail

tools_file="$(dirname "$0")/tools.toml"
bin_dir="${CARGO_HOME:-$HOME/.cargo}/bin"

field() {
  awk -v section="[$1]" -v key="$2" '
    $0 == section { inside = 1; next }
    /^\[/ { inside = 0 }
    inside && $1 == key { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }
  ' "$tools_file"
}

if [ "$#" -eq 0 ]; then
  echo "usage: install-tools.sh <tool>..." >&2
  exit 1
fi

mkdir -p "$bin_dir"
for tool in "$@"; do
  url="$(field "$tool" linux-url)"
  sha="$(field "$tool" linux-sha256)"
  if [ -z "$url" ] || [ -z "$sha" ]; then
    echo "$tool is not listed in $tools_file" >&2
    exit 1
  fi
  work="$(mktemp -d)"
  archive="$work/$(basename "$url")"
  curl --fail --silent --show-error --location --retry 3 --output "$archive" "$url"
  echo "$sha  $archive" | sha256sum --check --quiet
  tar -xzf "$archive" -C "$work"
  binary="$(find "$work" -type f -name "$tool" | head -n 1)"
  if [ -z "$binary" ]; then
    echo "$archive holds no $tool binary" >&2
    exit 1
  fi
  install -m 0755 "$binary" "$bin_dir/$tool"
  rm -rf "$work"
  echo "installed $tool $(field "$tool" version)"
done
