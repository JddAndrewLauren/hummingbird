#!/bin/bash
# Tests install.sh (#936) without touching this machine's own login items:
# HOME is a temporary folder, launchctl is a fake that keeps its "loaded"
# set in a file, curl is a fake that finds nothing listening, and the
# "built" service and page are stubs in a temporary tools/print-library
# (install.sh's test seams, named in its header). Nothing is built and
# nothing is loaded into launchd.
#
#   bash install/test-install.sh
#
# On macOS it also runs plutil -lint on the template and on every plist it
# writes; CI runs it there (print-library.yml's `install` job).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/install.sh"
template="$here/net.twinion.print-library.plist"
label=net.twinion.print-library

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

failures=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1" >&2; failures=$((failures + 1)); }
check() { local name=$1; shift; if "$@"; then pass "$name"; else fail "$name"; fi; }

# --- fakes -------------------------------------------------------------------
fakes="$tmp/fakes"
mkdir -p "$fakes"
state="$tmp/launchd-loaded"
calls="$tmp/launchctl-calls"
: >"$state"
: >"$calls"
cat >"$fakes/launchctl" <<EOF
#!/bin/bash
echo "\$*" >>"$calls"
case "\$1" in
  print) grep -qxF "\$2" "$state" ;;
  bootout) grep -vxF "\$2" "$state" >"$state.tmp" || true; mv "$state.tmp" "$state" ;;
  bootstrap)
    [ -f "\$3" ] || { echo "no plist \$3" >&2; exit 5; }
    target="\$2/$label"
    if grep -qxF "\$target" "$state"; then echo "already loaded" >&2; exit 5; fi
    echo "\$target" >>"$state" ;;
  *) exit 64 ;;
esac
EOF
printf '#!/bin/bash\nexit 7\n' >"$fakes/curl"
chmod +x "$fakes/launchctl" "$fakes/curl"

root="$tmp/print-library"
mkdir -p "$root/target/release" "$root/page/dist"
printf '#!/bin/bash\necho stub\n' >"$root/target/release/print-library"
chmod +x "$root/target/release/print-library"
echo '<!doctype html><title>stub</title>' >"$root/page/dist/index.html"

home="$tmp/home with space"
mkdir -p "$home/.config/print-library"
config="$home/.config/print-library/config.toml"
echo 'main_clone = "/made/up"' >"$config"

agents="$home/Library/LaunchAgents"
app="$home/Library/Application Support/print-library"
plist="$agents/$label.plist"

run() {
  HOME="$home" PATH="$fakes:$PATH" PRINT_LIBRARY_ROOT="$root" \
    PRINT_LIBRARY_LAUNCHCTL="$fakes/launchctl" PRINT_LIBRARY_WAIT=0 \
    PRINT_LIBRARY_CONFIG="" bash "$script" "$@"
}

have_plutil() { command -v plutil >/dev/null 2>&1; }
lints() { ! have_plutil || plutil -lint "$1" >/dev/null; }
one_item() { [ "$(ls -A "$agents")" = "$label.plist" ] && [ "$(wc -l <"$state" | tr -d ' ')" = 1 ]; }
loaded_count() { wc -l <"$state" | tr -d ' '; }
refused() { ! run "$@" >/dev/null 2>&1; }

# --- the template --------------------------------------------------------------
if have_plutil; then check "the template passes plutil -lint" lints "$template"; else echo "skip plutil (not macOS)"; fi
check "neither the template nor the script holds a home path" \
  bash -c '! grep -nE "/(Users|home)/[A-Za-z]" "$1" "$2"' _ "$template" "$script"

# --- install, twice ------------------------------------------------------------
check "install succeeds" run install --no-build
check "installed: one login item, loaded once" one_item
check "the written plist passes plutil -lint" lints "$plist"
check "no placeholder is left" bash -c '! grep -q "@[A-Z]*@" "$1"' _ "$plist"
check "the plist runs the installed copy" grep -qF "<string>$app/bin/print-library</string>" "$plist"
check "the plist names the config by its absolute path" grep -qF "<string>$config</string>" "$plist"
check "the plist serves the installed page" grep -qF "<string>$app/page</string>" "$plist"
check "the default port is 4925" grep -qF "<string>4925</string>" "$plist"
check "the service was copied" test -x "$app/bin/print-library"
check "the page was copied" test -f "$app/page/index.html"

check "install again succeeds" run install --no-build
check "installed twice: still one login item, loaded once" one_item
check "the second install unloaded the first" grep -qx "bootout gui/$(id -u)/$label" "$calls"
check "no stray files beside the installed copy" bash -c '[ "$(ls -A "$1")" = "bin
page" ] && [ "$(ls -A "$1/bin")" = print-library ]' _ "$app"

# --- ports ---------------------------------------------------------------------
before="$(cat "$plist")"
for port in 4926 4927 80 notaport; do
  check "port $port is refused" refused install --no-build --port "$port"
done
check "a refused install changes nothing" bash -c '[ "$(cat "$1")" = "$2" ]' _ "$plist" "$before"
check "a refused install keeps the item loaded" one_item
check "another port installs" run install --no-build --port 4935
check "that plist names it" grep -qF "<string>4935</string>" "$plist"
check "and there is still one login item" one_item

# --- config --------------------------------------------------------------------
mv "$config" "$config.away"
check "no config is refused" refused install --no-build
mv "$config.away" "$config"
other="$tmp/elsewhere/config.toml"
mkdir -p "$(dirname "$other")"
cp "$config" "$other"
check "--config names another file" run install --no-build --config "$tmp/elsewhere/../elsewhere/config.toml"
check "the plist holds it resolved" grep -qF "<string>$tmp/elsewhere/config.toml</string>" "$plist"

# --- uninstall, twice ----------------------------------------------------------
check "uninstall succeeds" run uninstall
check "uninstalled: no plist" test ! -e "$plist"
check "uninstalled: no installed copy" test ! -e "$app"
check "uninstalled: not loaded" test "$(loaded_count)" = 0
check "uninstalled: the config is kept" test -f "$config"
out="$(run uninstall)"
check "uninstall again succeeds and says so" bash -c '[[ "$1" == "nothing to uninstall"* ]]' _ "$out"

if [ "$failures" -gt 0 ]; then
  echo "$failures failed" >&2
  exit 1
fi
echo "all passed"
