#!/bin/sh
# EVRİM'i açar: derlenmişse programı, değilse önce derler.
cd "$(dirname "$0")" || exit 1
[ -x target/release/evrim ] && exec target/release/evrim "$@"
command -v cargo >/dev/null 2>&1 || PATH="$HOME/.cargo/bin:$PATH"
if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust kurulu değil. https://rustup.rs adresinden kurup yeniden deneyin." >&2
    exit 1
fi
echo "EVRİM derleniyor; ilk derleme uzun sürer."
exec cargo run --release -- "$@"
