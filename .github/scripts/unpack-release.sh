#!/usr/bin/env bash
set -euo pipefail

archive=${1:?usage: unpack-release.sh ARCHIVE NEW_DIRECTORY}
destination=${2:?missing extraction directory}
wanted=$(awk '{print tolower($1); exit}' "$archive.sha256")
if command -v sha256sum >/dev/null; then
  actual=$(sha256sum "$archive" | awk '{print $1}')
else
  actual=$(shasum -a 256 "$archive" | awk '{print $1}')
fi
if [ "$actual" != "$wanted" ]; then
  echo "$archive: checksum mismatch: $actual != $wanted" >&2
  exit 1
fi

mkdir "$destination"
case "$archive" in
  *.zip)
    executable=suspect.exe
    if command -v 7z >/dev/null; then
      7z x -y -o"$destination" "$archive" >/dev/null
    else
      unzip -q "$archive" -d "$destination"
    fi
    ;;
  *.tar.gz)
    executable=suspect
    tar -xzf "$archive" -C "$destination"
    ;;
  *) echo "unsupported archive: $archive" >&2; exit 1 ;;
esac

binary=$(find "$destination" -maxdepth 2 -type f -name "$executable")
if [ ! -s "$binary" ]; then
  echo "$archive: expected exactly one $executable at depth 1 or 2" >&2
  exit 1
fi
for file in LICENSE-APACHE LICENSE-MIT THIRD-PARTY-NOTICES.md README.md CHANGELOG.md; do
  if [ ! -s "$(dirname "$binary")/$file" ]; then
    echo "$archive: missing or empty $file beside $executable" >&2
    exit 1
  fi
done
printf '%s\n' "$binary"
