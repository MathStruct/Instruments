#!/usr/bin/env bash
# Publishes the demo renders (T-040 D2) to the orphan branch `listening`, force-pushed as a single
# commit: `demos/current/` gets the new renders from `target/demos/` (run `cargo xtask
# render-demos` first), the renders that were current move to `demos/previous/` for an A/B
# comparison, everything else on the branch (e.g. `t039/`) stays. Run it after the task's commit
# on `main` (with its line in demos/CHANGES.md) is made: the branch names that commit.
#
#   scripts/publish-demos.sh            # build the commit and force-push it
#   scripts/publish-demos.sh --dry-run  # build it and show the tree, push nothing
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
dry=0
[[ "${1:-}" == --dry-run ]] && dry=1

src=target/demos
[[ -f $src/listing.md ]] || { echo "no renders in $src: run cargo xtask render-demos" >&2; exit 1; }
if ! git diff --quiet HEAD -- demos crates models; then
  echo "demos/, crates/ or models/ have uncommitted changes: commit first, the renders name HEAD" >&2
  exit 1
fi
head=$(git rev-parse --short HEAD)

git fetch -q origin listening 2>/dev/null || true
base=$(git rev-parse -q --verify origin/listening || git rev-parse -q --verify listening || true)
wt=$(mktemp -d)
trap 'git worktree remove --force "$wt" >/dev/null 2>&1 || rm -rf "$wt"' EXIT
if [[ -n $base ]]; then
  git worktree add -q --detach "$wt" "$base"
else
  git worktree add -q --detach "$wt" HEAD
  git -C "$wt" rm -q -r .
fi

(
  cd "$wt"
  mkdir -p demos
  rm -rf demos/previous
  [[ -d demos/current ]] && mv demos/current demos/previous
  mkdir demos/current
  cp "$OLDPWD/$src"/ogg/*.ogg "$OLDPWD/$src/listing.md" demos/current/
  cp -R "$OLDPWD/$src/ogg/room" demos/current/room
  {
    echo "# Demo renders"
    echo
    echo "The current piano playing the demo set of \`demos/\` on \`main\` (T-040): rendered offline with the plugin's engine and model, Ogg Vorbis q 6. Rendered from \`main\` at \`$head\` on $(date -u +%F)."
    echo
    echo "## Current"
    echo
    sed -e 's/^## /### /' -e 's/](\([^)]*\.ogg\))/](current\/\1)/' demos/current/listing.md
    echo
    echo "What changed in the sound (the latest lines of \`demos/CHANGES.md\`):"
    echo
    grep '^| [0-9]' "$OLDPWD/demos/CHANGES.md" | tail -3 | sed 's/^| //; s/ |$//; s/ | / — /g; s/^/- /'
    echo
    echo "## Previous"
    echo
    if [[ -f demos/previous/listing.md ]]; then
      echo "The renders before this refresh, for an A/B comparison:"
      echo
      sed -e 's/^## /### /' -e 's/](\([^)]*\.ogg\))/](previous\/\1)/' demos/previous/listing.md
    else
      echo "None yet: this is the first refresh."
    fi
    echo
    echo "Sources and licences of the pieces: \`demos/README.md\` on \`main\`."
  } > demos/README.md
  if [[ -f README.md ]] && ! grep -q 'demos/README.md' README.md; then
    sed -i '0,/^## /s//## demos\/ — demo renders of the current piano\n\nSee [demos\/README.md](demos\/README.md): a few pieces rendered with the current piano, refreshed by every task that changes the sound (T-040).\n\n## /' README.md
  fi
  git add -A
  tree=$(git write-tree)
  commit=$(git commit-tree "$tree" -m "Listening files: demo renders of main at $head")
  if [[ $dry == 1 ]]; then
    git ls-tree -r --name-only "$commit"
    echo "--- demos/README.md"; cat demos/README.md
  else
    cd "$OLDPWD"
    git push -q --force origin "$commit:refs/heads/listening"
    git branch -q -f listening "$commit"
    echo "pushed listening = $commit (main $head)"
  fi
)
