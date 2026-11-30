#!/bin/sh
# Usage: ./new-project.sh cli|workbench|commodity|library|device|handler|boopsi|datatype|rom <name>
set -eu
cd "$(dirname "$0")"

if [ "$#" -ne 2 ]; then
    echo "usage: ./new-project.sh cli|workbench|commodity|library|device|handler|boopsi|datatype|rom <name>" >&2
    exit 2
fi

case "$1" in
    cli) original=cli-stub ;;
    workbench) original=first-app ;;
    commodity) original=commodity-stub ;;
    library) original=library-stub ;;
    device) original=device-stub ;;
    handler) original=handler-stub ;;
    boopsi) original=boopsi-stub ;;
    datatype) original=datatype-stub ;;
    rom) original=rom-stub ;;
    *) echo "unknown project type: $1" >&2; exit 2 ;;
esac
source="crates/projects/$original"

name=$2
case "$name" in
    ''|[!a-z]*|*[!a-z0-9-]*) echo "invalid package name: $name" >&2; exit 2 ;;
esac

project="crates/projects/$name"
if [ -e "$project" ] || [ -L "$project" ]; then
    echo "project already exists: $project" >&2
    exit 2
fi

mkdir -p "$project/src"
if [ -f "$source/src/main.rs" ]; then
    sed "s/$original/$name/g" "$source/src/main.rs" > "$project/src/main.rs"
else
    sed "s/$original/$name/g" "$source/src/lib.rs" > "$project/src/lib.rs"
fi
sed "s/^name = \"$original\"$/name = \"$name\"/" "$source/Cargo.toml" > "$project/Cargo.toml"
sed "s/{{PROJECT_NAME}}/$name/g" "$source/README.md" > "$project/README.md"
if [ -f "$source/descriptor.toml" ]; then
    sed "s/{{PROJECT_NAME}}/$name/g" "$source/descriptor.toml" > "$project/descriptor.toml"
fi

echo "Created $project"
