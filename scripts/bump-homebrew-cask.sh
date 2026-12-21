#!/usr/bin/env bash
# Updates Casks/cooee.rb in jirathip-dev/homebrew-tap with forward-only
# ordering protection and push-race retry so older or out-of-order releases
# never downgrade the published Homebrew Cask.
#
# Usage:
#   scripts/bump-homebrew-cask.sh --tag TAG --sha COMMIT_SHA --dmg-sha SHA256 \
#     [--tap-url URL] [--source-repo-dir DIR] [--max-retries N]
set -euo pipefail

tag=""
sha=""
dmg_sha=""
tap_url=""
source_repo_dir="."
max_retries="3"

while (($#)); do
    case "$1" in
        --tag) tag="${2:?--tag needs a release tag}"; shift ;;
        --sha) sha="${2:?--sha needs a 40-char commit SHA}"; shift ;;
        --dmg-sha) dmg_sha="${2:?--dmg-sha needs a 64-char SHA256}"; shift ;;
        --tap-url) tap_url="${2:?--tap-url needs a git remote URL}"; shift ;;
        --source-repo-dir) source_repo_dir="${2:?--source-repo-dir needs a directory}"; shift ;;
        --max-retries) max_retries="${2:?--max-retries needs a positive integer}"; shift ;;
        -h | --help) sed -n '2,10p' "$0"; exit 0 ;;
        *) echo "bump-homebrew-cask.sh: unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

if [[ -z "$tag" || -z "$sha" || -z "$dmg_sha" ]]; then
    echo "bump-homebrew-cask.sh: --tag, --sha, and --dmg-sha are required" >&2
    exit 2
fi
if [[ ! "$sha" =~ ^[0-9a-fA-F]{40}$ ]]; then
    echo "bump-homebrew-cask.sh: --sha must be a 40-char hex commit SHA (got: $sha)" >&2
    exit 2
fi
sha=$(printf '%s' "$sha" | tr 'A-F' 'a-f')
if [[ ! "$dmg_sha" =~ ^[0-9a-fA-F]{64}$ ]]; then
    echo "bump-homebrew-cask.sh: --dmg-sha must be a 64-char hex SHA256 (got: $dmg_sha)" >&2
    exit 2
fi
dmg_sha=$(printf '%s' "$dmg_sha" | tr 'A-F' 'a-f')
if [[ ! "$max_retries" =~ ^[1-9][0-9]*$ ]]; then
    echo "bump-homebrew-cask.sh: --max-retries must be a positive integer (got: $max_retries)" >&2
    exit 2
fi

if [[ -z "$tap_url" ]]; then
    if [[ -z "${HOMEBREW_TAP_TOKEN:-}" ]]; then
        echo "HOMEBREW_TAP_TOKEN not set; skipping Homebrew Cask bump"
        exit 0
    fi
    tap_url="https://x-access-token:${HOMEBREW_TAP_TOKEN}@github.com/jirathip-dev/homebrew-tap.git"
fi

is_stable_semver_tag() {
    [[ "$1" =~ ^v?[0-9]+\.[0-9]+\.[0-9]+$ ]]
}

compare_semver_tags() {
    local a="${1#v}" b="${2#v}"
    local a1 a2 a3 b1 b2 b3
    IFS='.' read -r a1 a2 a3 <<< "$a"
    IFS='.' read -r b1 b2 b3 <<< "$b"
    for pair in "$a1:$b1" "$a2:$b2" "$a3:$b3"; do
        local left="${pair%%:*}" right="${pair##*:}"
        if ((10#$left > 10#$right)); then
            printf '1'
            return 0
        elif ((10#$left < 10#$right)); then
            printf '%s' '-1'
            return 0
        fi
    done
    printf '0'
}

resolve_commit_for_tag() {
    local t="$1" resolved=""
    if [[ "$t" =~ ^build-([0-9a-fA-F]{7,40})$ ]]; then
        resolved=$(git -C "$source_repo_dir" rev-parse --verify -q "${BASH_REMATCH[1]}^{commit}" 2>/dev/null || true)
    else
        resolved=$(git -C "$source_repo_dir" rev-parse --verify -q "refs/tags/${t}^{commit}" 2>/dev/null || true)
    fi
    printf '%s' "$resolved"
}

should_update_cask() {
    local cask_file="$1"
    if [[ ! -f "$cask_file" ]]; then
        return 0
    fi

    local cur_ver cur_url cur_commit cur_tag
    cur_ver=$(sed -n 's/^[[:space:]]*version "\([^"]*\)".*/\1/p' "$cask_file" | head -n 1)
    cur_url=$(sed -n 's/^[[:space:]]*url "\([^"]*\)".*/\1/p' "$cask_file" | head -n 1)
    cur_commit=$(sed -n 's/^[[:space:]]*# commit: \([0-9a-fA-F]\{40\}\)[[:space:]]*$/\1/p' "$cask_file" | head -n 1 | tr 'A-F' 'a-f')

    if [[ -z "$cur_ver" ]]; then
        echo "bump-homebrew-cask.sh: existing Casks/cooee.rb has unreadable version; refusing blind overwrite" >&2
        return 1
    fi

    if [[ "$cur_url" == *'/v#{version}/'* ]]; then
        cur_tag="v${cur_ver}"
    else
        cur_tag="$cur_ver"
    fi

    if [[ "$cur_tag" == "$tag" ]]; then
        echo "Cask already tracks ${tag}; allowing idempotent update"
        return 0
    fi

    if is_stable_semver_tag "$cur_tag" && is_stable_semver_tag "$tag"; then
        local cmp
        cmp=$(compare_semver_tags "$tag" "$cur_tag")
        if [[ "$cmp" == "1" ]]; then
            echo "Allowing forward semver bump: ${cur_tag} -> ${tag}"
            return 0
        fi
        echo "Skipping Homebrew Cask bump: candidate ${tag} is not newer than published ${cur_tag}"
        return 1
    fi

    local cur_sha=""
    if [[ -n "$cur_commit" ]]; then
        cur_sha=$(git -C "$source_repo_dir" rev-parse --verify -q "${cur_commit}^{commit}" 2>/dev/null || true)
    fi
    if [[ -z "$cur_sha" ]]; then
        cur_sha=$(resolve_commit_for_tag "$cur_tag")
    fi

    if [[ -z "$cur_sha" ]]; then
        echo "Skipping Homebrew Cask bump: cannot prove ${tag} (${sha}) is newer than existing ${cur_tag}"
        return 1
    fi

    if [[ "$cur_sha" == "$sha" ]]; then
        if is_stable_semver_tag "$tag" && ! is_stable_semver_tag "$cur_tag"; then
            echo "Allowing promotion on same commit ${sha}: ${cur_tag} -> ${tag}"
            return 0
        fi
        echo "Skipping Homebrew Cask bump: published ${cur_tag} already targets commit ${sha}"
        return 1
    fi

    if git -C "$source_repo_dir" merge-base --is-ancestor "$cur_sha" "$sha" 2>/dev/null; then
        echo "Allowing forward commit bump: ${cur_tag} (${cur_sha}) -> ${tag} (${sha})"
        return 0
    fi

    echo "Skipping Homebrew Cask bump: candidate ${tag} (${sha}) is not a descendant of published ${cur_tag} (${cur_sha})"
    return 1
}

write_cask() {
    local cask_file="$1"
    local cask_version tag_expr
    case "$tag" in
        v*)
            cask_version="${tag#v}"
            tag_expr='v#{version}'
            ;;
        *)
            cask_version="$tag"
            tag_expr='#{version}'
            ;;
    esac

    mkdir -p "$(dirname "$cask_file")"
    cat > "$cask_file" <<EOF
cask "cooee" do
  arch arm: "aarch64"

  # commit: ${sha}
  version "${cask_version}"
  sha256 "${dmg_sha}"

  url "https://github.com/jirathip-dev/cooee/releases/download/${tag_expr}/Cooee-${tag_expr}-#{arch}.dmg"
  name "Cooee"
  desc "Native macOS GPUI desktop client for Cooee with 3D procedural birds"
  homepage "https://github.com/jirathip-dev/cooee"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "Cooee.app"

  zap trash: [
    "~/Library/Application Support/cooee-desktop",
  ]
end
EOF
}

tap_dir=$(mktemp -d)
trap 'rm -rf "${tap_dir:?}"' EXIT

git clone --depth 1 "$tap_url" "$tap_dir"
git -C "$tap_dir" config user.name "${GIT_AUTHOR_NAME:-Guy}"
git -C "$tap_dir" config user.email "${GIT_AUTHOR_EMAIL:-115384744+jirathip-k@users.noreply.github.com}"

cask_file="$tap_dir/Casks/cooee.rb"

for ((attempt = 1; attempt <= max_retries; attempt++)); do
    if ! should_update_cask "$cask_file"; then
        exit 0
    fi

    write_cask "$cask_file"

    if [[ -z "$(git -C "$tap_dir" status --porcelain Casks/cooee.rb)" ]]; then
        echo "Casks/cooee.rb already up to date for ${tag}"
        exit 0
    fi

    git -C "$tap_dir" add Casks/cooee.rb
    git -C "$tap_dir" commit -m "cooee: bump to ${tag}"

    if git -C "$tap_dir" push origin HEAD; then
        echo "Updated Homebrew Cask to ${tag} (${sha})"
        exit 0
    fi

    if ((attempt == max_retries)); then
        echo "bump-homebrew-cask.sh: failed to push Homebrew Cask after ${max_retries} attempts" >&2
        exit 1
    fi

    echo "Push rejected (attempt ${attempt}/${max_retries}); refreshing tap HEAD and re-verifying forward ordering..." >&2
    git -C "$tap_dir" fetch --depth 1 origin HEAD
    git -C "$tap_dir" reset --hard FETCH_HEAD
done
