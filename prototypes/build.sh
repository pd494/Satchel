#!/bin/sh
set -e
cd "$(dirname "$0")"
rm -rf dist
cp -R site dist
[ -e node_modules ] || ln -s ../page/node_modules node_modules
node_modules/.bin/vite build --config board.vite.config.mjs --logLevel warn
