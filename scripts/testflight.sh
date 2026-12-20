#!/usr/bin/env bash
# Builds and exports the iOS Cooee archive using App Store Connect cloud signing,
# uploading to TestFlight only when TESTFLIGHT_UPLOAD=true.
set -euo pipefail

pbx="apple/Cooee.xcodeproj/project.pbxproj"
if [ ! -f "$pbx" ]; then
  echo "error: $pbx not found — the iOS Xcode project has not been generated yet (tracked in cooee#9)." >&2
  echo "Once apple/Cooee.xcodeproj is added in #9, rerun this workflow to build and export the iOS TestFlight archive." >&2
  exit 1
fi

: "${ASC_KEY_ID:?}" "${ASC_ISSUER_ID:?}" "${ASC_KEY_P8:?}"
upload=${TESTFLIGHT_UPLOAD:-false}
case "$upload" in
  true | false) ;;
  *) echo "error: TESTFLIGHT_UPLOAD must be true or false (got: $upload)" >&2; exit 2 ;;
esac

tmp=$(mktemp -d)
export ASC_KEY_PATH="$tmp/AuthKey.p8"
LOG="$tmp/xcodebuild.log"
touch "$LOG"
kc=""
default_kc=""
prev_kcs=()

explain() {
  if grep -qiE 'cloud signing permission|no signing certificate|not have permission' "$LOG"; then
    echo "error: The App Store Connect API key cannot cloud-sign. Give the key the Admin role (App Store Connect -> Users and Access -> Integrations -> Team Keys)." >&2
  fi
  if grep -qiE 'No profiles for|app ?group|application-groups' "$LOG"; then
    echo "error: Signing could not use the App Group. Ensure App Groups are created and enabled for the app and extension bundle identifiers in Certificates, Identifiers & Profiles." >&2
  fi
}

cleanup() {
  local status=$?
  [ "$status" = 0 ] || explain || true
  if [ -n "$kc" ] && [ -f "$kc" ]; then
    security delete-keychain "$kc" 2>/dev/null || true
  fi
  if [ -n "$default_kc" ]; then
    security default-keychain -d user -s "$default_kc" 2>/dev/null || true
  fi
  if [ "${#prev_kcs[@]}" -gt 0 ]; then
    security list-keychains -d user -s "${prev_kcs[@]}" 2>/dev/null || true
  fi
  rm -rf "${tmp:?}"
  exit "$status"
}
trap cleanup EXIT

if [ -n "${GITHUB_ACTIONS:-}" ]; then
  default_kc=$(security default-keychain -d user | tr -d '" ')
  while IFS= read -r line; do
    line=$(printf '%s' "$line" | tr -d '" ')
    [ -n "$line" ] && prev_kcs+=("$line")
  done < <(security list-keychains -d user)
  kc="$tmp/build.keychain-db"
  kcpw=$(openssl rand -hex 16)
  security create-keychain -p "$kcpw" "$kc"
  security set-keychain-settings -lut 3600 "$kc"
  security unlock-keychain -p "$kcpw" "$kc"
  security list-keychains -d user -s "$kc" "${prev_kcs[@]}"
  security default-keychain -d user -s "$kc"
fi

(umask 077 && printf '%s' "$ASC_KEY_P8" | base64 --decode > "$ASC_KEY_PATH")
token=$(swift scripts/asc-token.swift)
api() {
  curl -gsS --fail-with-body \
    -H "Authorization: Bearer $token" \
    -H 'Content-Type: application/json' \
    "https://api.appstoreconnect.apple.com/v1/$1" "${@:2}"
}

bundle=$(sed -n 's/.*PRODUCT_BUNDLE_IDENTIFIER = \(.*\);/\1/p' "$pbx" | tr -d '"' | head -1)
version=$(sed -n 's/.*MARKETING_VERSION = \(.*\);/\1/p' "$pbx" | tr -d '"' | head -1)
if [ -z "$bundle" ] || [ -z "$version" ]; then
  echo "error: could not read PRODUCT_BUNDLE_IDENTIFIER and MARKETING_VERSION from $pbx" >&2
  exit 1
fi

seed_from() {
  jq -r --arg b "$bundle" '[.data] | flatten | map(select(.attributes.identifier == $b))[0].attributes.seedId // empty'
}

team=$(api "bundleIds?filter[identifier]=$bundle&fields[bundleIds]=identifier,seedId" | seed_from)
if [ -z "$team" ]; then
  body=$(jq -n --arg b "$bundle" '{data: {type: "bundleIds", attributes: {identifier: $b, name: "cooee", platform: "IOS"}}}')
  team=$(api bundleIds -X POST -d "$body" | seed_from)
  echo "registered bundle id $bundle"
fi

while IFS= read -r id; do
  [ -n "$id" ] || continue
  rid=$(api "bundleIds?filter[identifier]=$id&fields[bundleIds]=identifier" | jq -r --arg b "$id" '.data | map(select(.attributes.identifier == $b))[0].id // empty')
  if [ -z "$rid" ]; then
    body=$(jq -n --arg b "$id" '{data: {type: "bundleIds", attributes: {identifier: $b, name: ($b | gsub("\\."; " ")), platform: "IOS"}}}')
    rid=$(api bundleIds -X POST -d "$body" | jq -r '.data.id')
    echo "registered bundle id $id"
  fi
  if ! api "bundleIds/$rid/bundleIdCapabilities" | jq -e '.data | any(.attributes.capabilityType == "APP_GROUPS")' > /dev/null; then
    body=$(jq -n --arg r "$rid" '{data: {type: "bundleIdCapabilities", attributes: {capabilityType: "APP_GROUPS"}, relationships: {bundleId: {data: {type: "bundleIds", id: $r}}}}}')
    api bundleIdCapabilities -X POST -d "$body" > /dev/null
    echo "enabled App Groups on $id"
  fi
done < <(sed -n 's/.*PRODUCT_BUNDLE_IDENTIFIER = \(.*\);/\1/p' "$pbx" | tr -d '"' | grep -F "$bundle" | sort -u)

app=$(api "apps?filter[bundleId]=$bundle&fields[apps]=bundleId" | jq -r --arg b "$bundle" '.data | map(select(.attributes.bundleId == $b))[0].id // empty')
if [ -z "$app" ]; then
  echo "error: No App Store Connect app for $bundle. Create it once in App Store Connect (Apps -> + -> New App) with bundle id $bundle, then rerun this workflow." >&2
  exit 1
fi

latest=$(api "builds?filter[app]=$app&filter[preReleaseVersion.platform]=IOS&sort=-uploadedDate&limit=1&fields[builds]=version" | jq -r '.data[0].attributes.version // "0"')
build=$((latest + 1))

(
  cd apple
  xcodebuild archive -skipMacroValidation -project Cooee.xcodeproj -scheme Cooee \
    -destination 'generic/platform=iOS' \
    -archivePath "$tmp/Cooee.xcarchive" \
    -allowProvisioningUpdates \
    -authenticationKeyPath "$ASC_KEY_PATH" \
    -authenticationKeyID "$ASC_KEY_ID" \
    -authenticationKeyIssuerID "$ASC_ISSUER_ID" \
    DEVELOPMENT_TEAM="$team" \
    CODE_SIGN_STYLE=Automatic \
    CURRENT_PROJECT_VERSION="$build" \
    INFOPLIST_KEY_ITSAppUsesNonExemptEncryption=NO 2>&1 | tee -a "$LOG"
)

dest="export"
if [ "$upload" = true ]; then
  dest="upload"
fi

cat > "$tmp/export.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>$dest</string>
  <key>signingStyle</key><string>automatic</string>
  <key>teamID</key><string>$team</string>
  <key>manageAppVersionAndBuildNumber</key><false/>
</dict></plist>
EOF

xcodebuild -exportArchive \
  -archivePath "$tmp/Cooee.xcarchive" \
  -exportOptionsPlist "$tmp/export.plist" \
  -exportPath "$tmp/export" \
  -allowProvisioningUpdates \
  -authenticationKeyPath "$ASC_KEY_PATH" \
  -authenticationKeyID "$ASC_KEY_ID" \
  -authenticationKeyIssuerID "$ASC_ISSUER_ID" 2>&1 | tee -a "$LOG"

if [ "$upload" = true ]; then
  echo "cooee $version ($build) uploaded to TestFlight: https://appstoreconnect.apple.com/apps/$app/testflight/ios"
else
  echo "cooee $version ($build) built and exported, not uploaded"
fi
