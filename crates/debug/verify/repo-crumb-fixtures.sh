#!/bin/sh
# Builds the fixture overlay repo-crumb.txt runs over (docs/0014 D8).
#
# The committed GitHub fixtures answer the module home view's PR search
# with no rows, and adding one would move the goldens that show the home
# view. This copies the tree to $1 and makes the search return beacon's
# PR 101 (the node the Open PRs lane lists, plus its repository).
#
# In the container (docs/0071), where /tmp is the container's own and the
# overlay is rebuilt per run; never on the host:
#   crates/debug/verify/repo-crumb-fixtures.sh /tmp/fixtures-crumb
#   export DASHBOARD_GITHUB_FIXTURE=/tmp/fixtures-crumb
set -eu
src="$(cd "$(dirname "$0")" && pwd)/fixtures/github"
dst="${1:?usage: $0 <destination-dir>}"
rm -rf "$dst"
cp -r "$src" "$dst"
cat > "$dst/graphql/AccountPullRequests.json" <<'JSON'
{"data":{"rateLimit":null,"search":{"issueCount":1,"nodes":[{"author":{"avatarUrl":"https://avatars.invalid/octo-dev","login":"octo-dev"},"databaseId":50101,"isDraft":false,"labels":{"nodes":[{"color":"d73a4a","name":"bug"},{"color":"1d76db","name":"area:parser"},{"color":"fbca04","name":"needs-review"}],"totalCount":3},"number":101,"reviewRequests":{"nodes":[{"requestedReviewer":{"__typename":"User","login":"reviewer-d"}},{"requestedReviewer":{"__typename":"User","login":"reviewer-e"}},{"requestedReviewer":{"__typename":"Team"}},{"requestedReviewer":{"__typename":"Bot"}}],"totalCount":4},"state":"OPEN","statusCheckRollup":{"state":"FAILURE"},"title":"Parser: accept trailing commas in manifest lists","updatedAt":"2026-10-23T11:00:00Z","url":"https://github.com/fixture-user/beacon/pull/101","repository":{"nameWithOwner":"fixture-user/beacon"}}],"pageInfo":{"endCursor":null,"hasNextPage":false}}}}
JSON
