#!/usr/bin/env bash
# Compila todo Kaze (compositor + shell) y lo arranca.
# Uso: ./kaze.sh
set -e
cd "$(dirname "$0")"
cargo build
exec ./target/debug/kaze-compositor "$@"
