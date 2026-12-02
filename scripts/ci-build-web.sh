#!/usr/bin/env bash
set -eu

image="mcr.microsoft.com/playwright:v${PLAYWRIGHT_VERSION}-noble@${IMAGE_DIGEST}"
(
  docker pull "$image"
  npm install --prefix "$RUNNER_TEMP/werdy-playwright" --ignore-scripts --no-audit --no-fund "playwright@$PLAYWRIGHT_VERSION"
) &
tools_pid=$!

status=0
dx build --platform web --release --base-path werdy || status=$?
wait "$tools_pid" || status=$?
if (( status != 0 )); then
  exit "$status"
fi
echo "PLAYWRIGHT_IMAGE=$image" >> "$GITHUB_ENV"
