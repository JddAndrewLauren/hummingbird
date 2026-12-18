#!/bin/bash
# The print library's login item (#936): build, install, uninstall.
#
#   install/install.sh install [--port <n>] [--config <path>] [--no-build]
#   install/install.sh uninstall
#
# `install` builds the service (`cargo build --release`) and the page
# (`pnpm install --frozen-lockfile && pnpm build`), copies both out of the
# checkout into ~/Library/Application Support/print-library/ (so a later
# pull or a pull request's build never changes the running copy), writes
# ~/Library/LaunchAgents/net.twinion.print-library.plist from the template
# beside this script, loads it, and waits for the page to answer.
# `uninstall` unloads it and removes the plist and the installed copy; the
# config and the log (~/Library/Logs/print-library.log) are left alone.
#
# Both are idempotent: an install replaces the one login item and the one
# installed copy, so running it twice leaves one; an uninstall of nothing
# says so and succeeds.
#
# No real path is in this file or the template. The config is `--config`,
# else $PRINT_LIBRARY_CONFIG, else ~/.config/print-library/config.toml (the
# service's own order, service/src/config.rs); its absolute path goes into
# the plist, so the service reads the operator's paths at every start. The
# port is `--port`, else 4925. It may not be 4926 (the demo rig's) or 4927
# (the live rig's, which runs beside the installed copy): docs/agents/rigs.yaml.
#
# Test seams, used by install/test-install.sh and by nothing else:
#   PRINT_LIBRARY_ROOT      the tools/print-library folder to build in and
#                           copy from (default: this script's parent folder)
#   PRINT_LIBRARY_LAUNCHCTL the launchctl to call (default: launchctl)
#   PRINT_LIBRARY_WAIT      seconds to wait for the page (default 30; 0 skips)
set -euo pipefail

LABEL=net.twinion.print-library
DEFAULT_PORT=4925
RESERVED_PORTS="4926 4927"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="${PRINT_LIBRARY_ROOT:-$(dirname "$here")}"
launchctl_bin="${PRINT_LIBRARY_LAUNCHCTL:-launchctl}"
wait_seconds="${PRINT_LIBRARY_WAIT:-30}"

app_dir="$HOME/Library/Application Support/print-library"
agents_dir="$HOME/Library/LaunchAgents"
plist="$agents_dir/$LABEL.plist"
log="$HOME/Library/Logs/print-library.log"
domain="gui/$(id -u)"

usage() {
  cat <<EOF
usage:
  install/install.sh install [--port <n>] [--config <path>] [--no-build]
  install/install.sh uninstall
EOF
}

die() { echo "print-library install: $*" >&2; exit 2; }

# Escapes a value for an XML text node.
xml_escape() {
  local s=$1
  s=${s//&/"&amp;"}
  s=${s//</"&lt;"}
  s=${s//>/"&gt;"}
  printf '%s' "$s"
}

loaded() { "$launchctl_bin" print "$domain/$LABEL" >/dev/null 2>&1; }

# Unloads the login item if it is loaded, and waits until launchd has let
# go of it: a bootstrap straight after a bootout can otherwise fail.
unload() {
  if loaded; then
    "$launchctl_bin" bootout "$domain/$LABEL" >/dev/null 2>&1 || true
    local i
    for i in 1 2 3 4 5 6 7 8 9 10; do
      loaded || return 0
      sleep 0.5
    done
    die "launchd still holds $LABEL after bootout"
  fi
}

answers() {
  curl -fsS --max-time 20 -o /dev/null "http://127.0.0.1:$1/api/projects" 2>/dev/null
}

cmd_install() {
  local port="$DEFAULT_PORT" config="" build=1
  while [ $# -gt 0 ]; do
    case "$1" in
      --port) [ $# -ge 2 ] || die "--port needs a value"; port=$2; shift 2 ;;
      --config) [ $# -ge 2 ] || die "--config needs a value"; config=$2; shift 2 ;;
      --no-build) build=0; shift ;;
      *) usage >&2; die "unknown argument \`$1\` for install" ;;
    esac
  done

  case "$port" in
    ''|*[!0-9]*) die "--port \`$port\` is not a port" ;;
  esac
  if [ "$port" -lt 1024 ] || [ "$port" -gt 65535 ]; then
    die "--port $port is outside 1024-65535"
  fi
  local reserved
  for reserved in $RESERVED_PORTS; do
    [ "$port" != "$reserved" ] || die "port $port belongs to a rig (4926 demo, 4927 live); the installed copy needs its own"
  done

  if [ -z "$config" ]; then
    config="${PRINT_LIBRARY_CONFIG:-$HOME/.config/print-library/config.toml}"
  fi
  [ -f "$config" ] || die "no config at $config: write it first (README.md, \"Configuration\")"
  config="$(cd "$(dirname "$config")" && pwd)/$(basename "$config")"

  if [ "$build" = 1 ]; then
    echo "building the service"
    (cd "$root" && cargo build --release)
    echo "building the page"
    (cd "$root/page" && pnpm install --frozen-lockfile && pnpm build)
  fi
  local built_bin="$root/target/release/print-library" built_page="$root/page/dist"
  [ -x "$built_bin" ] || die "no built service at $built_bin"
  [ -f "$built_page/index.html" ] || die "no built page at $built_page"

  unload
  if answers "$port"; then
    die "something already answers on 127.0.0.1:$port; pick another --port"
  fi

  mkdir -p "$app_dir/bin" "$agents_dir" "$(dirname "$log")"
  cp "$built_bin" "$app_dir/bin/print-library.new"
  chmod 755 "$app_dir/bin/print-library.new"
  mv -f "$app_dir/bin/print-library.new" "$app_dir/bin/print-library"
  rm -rf "$app_dir/page.new"
  cp -R "$built_page" "$app_dir/page.new"
  rm -rf "$app_dir/page"
  mv "$app_dir/page.new" "$app_dir/page"

  local text
  text="$(cat "$here/$LABEL.plist")"
  text=${text//@BINARY@/"$(xml_escape "$app_dir/bin/print-library")"}
  text=${text//@CONFIG@/"$(xml_escape "$config")"}
  text=${text//@PORT@/"$port"}
  text=${text//@PAGE@/"$(xml_escape "$app_dir/page")"}
  text=${text//@LOG@/"$(xml_escape "$log")"}
  case "$text" in
    *@[A-Z]*@*) die "the template holds a placeholder this script does not fill" ;;
  esac
  printf '%s\n' "$text" >"$plist.new"
  if command -v plutil >/dev/null 2>&1; then
    plutil -lint "$plist.new" >/dev/null || { rm -f "$plist.new"; die "the written plist fails plutil -lint"; }
  fi
  mv -f "$plist.new" "$plist"

  "$launchctl_bin" bootstrap "$domain" "$plist"
  echo "installed $LABEL: $plist"
  echo "  service: $app_dir/bin/print-library serve --config $config --port $port"
  echo "  log:     $log"

  if [ "$wait_seconds" -gt 0 ]; then
    local deadline=$((SECONDS + wait_seconds))
    until answers "$port"; do
      if [ "$SECONDS" -ge "$deadline" ]; then
        echo "print-library install: the page did not answer on 127.0.0.1:$port within ${wait_seconds}s; the log's end:" >&2
        tail -n 20 "$log" >&2 2>/dev/null || true
        exit 1
      fi
      sleep 1
    done
  fi
  echo "open http://127.0.0.1:$port/"
}

cmd_uninstall() {
  [ $# -eq 0 ] || { usage >&2; die "uninstall takes no arguments"; }
  local removed=0
  if loaded; then unload; removed=1; fi
  if [ -e "$plist" ]; then rm -f "$plist"; removed=1; fi
  if [ -e "$app_dir" ]; then rm -rf "$app_dir"; removed=1; fi
  if [ "$removed" = 1 ]; then
    echo "uninstalled $LABEL (the config and $log are kept)"
  else
    echo "nothing to uninstall: $LABEL is not installed"
  fi
}

case "${1:-}" in
  install) shift; cmd_install "$@" ;;
  uninstall) shift; cmd_uninstall "$@" ;;
  -h|--help) usage ;;
  *) usage >&2; exit 2 ;;
esac
