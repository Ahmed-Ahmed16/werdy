#!/usr/bin/env bash
# Exercise both sides of the parallel build without downloading browser tools.
set -eu
script=$(dirname "$0")/../ci-build-web.sh
export RUNNER_TEMP
RUNNER_TEMP=$(mktemp -d)
trap 'rm -rf "$RUNNER_TEMP"' EXIT
export PATH="$RUNNER_TEMP:$PATH" PLAYWRIGHT_VERSION=test IMAGE_DIGEST=sha256:test
export GITHUB_ENV="$RUNNER_TEMP/env"
for tool in dx docker npm; do
  cat > "$RUNNER_TEMP/$tool" <<'STUB'
#!/usr/bin/env bash
echo "${0##*/}" >> "$RUNNER_TEMP/calls"
[[ ${0##*/} != "$FAIL" ]]
STUB
  chmod +x "$RUNNER_TEMP/$tool"
done
for FAIL in none dx docker npm; do
  export FAIL
  : > "$GITHUB_ENV"
  : > "$RUNNER_TEMP/calls"
  if bash "$script"; then
    [[ $FAIL == none ]]
    grep -Fxq 'PLAYWRIGHT_IMAGE=mcr.microsoft.com/playwright:vtest-noble@sha256:test' "$GITHUB_ENV"
  else
    [[ $FAIL != none && ! -s $GITHUB_ENV ]]
  fi
  grep -Fxq dx "$RUNNER_TEMP/calls"
  grep -Fxq docker "$RUNNER_TEMP/calls"
  if [[ $FAIL == docker ]]; then
    ! grep -Fxq npm "$RUNNER_TEMP/calls" || exit 1
  else
    grep -Fxq npm "$RUNNER_TEMP/calls"
  fi
done
