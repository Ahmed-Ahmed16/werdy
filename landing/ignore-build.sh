#!/bin/sh
# Vercel runs this in landing/ before a build. Exit 0 skips the build, any other exit builds.
# Skip only when the previous deployed commit is known and none of the site files changed.
# A shallow clone can miss that commit, and then git diff dies with exit 128, so check it first.
[ -n "$VERCEL_GIT_PREVIOUS_SHA" ] || exit 1
git cat-file -e "$VERCEL_GIT_PREVIOUS_SHA^{commit}" 2>/dev/null || exit 1
git diff --quiet "$VERCEL_GIT_PREVIOUS_SHA" HEAD -- . ../docs/readme ../crates/werdy-app/assets ../crates/werdy-app/public/apple-touch-icon.png || exit 1
