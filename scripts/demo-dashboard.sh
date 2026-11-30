#!/bin/sh
# Sets up the demo of the dashboard (spec 075) through the API of a running host
# (`--sim scenarios/dashboard.json --serve`, after `--pair 30` or after adding the devices from the
# interface): the zone "Dashboard demo", the eight simulated devices placed in it and one equipment
# per device (a relay, a dimmer, a colour bulb, a shutter, a thermostat, a temperature sensor, a
# plug, a button), the types the dashboard serves. Prints the ids. The tiles are then added from
# the dashboard's own Edit mode.
# The box asks for its password (spec 029): SOLITE_PASSWORD (and SOLITE_USER, `admin` when unset);
# a box without an account is set up with it, else the script logs in. Never an argument.
# usage: SOLITE_PASSWORD=<password> sh scripts/demo-dashboard.sh [<port> | <address>[:<port>]]
#   a number alone is a port on 127.0.0.1 (8080 by default); anything else is an address, port 80
#   by default.
set -eu

TARGET="${1:-8080}"
case "$TARGET" in
  '' | *[!0-9]*)
    case "$TARGET" in
      *:*) HOST_PART=${TARGET%%:*}; PORT=${TARGET##*:} ;;
      *) HOST_PART=$TARGET; PORT=80 ;;
    esac ;;
  *) HOST_PART=127.0.0.1; PORT=$TARGET ;;
esac
API="http://$HOST_PART:$PORT/api/v1"
JSON='Content-Type: application/json'
AUTH_DIR=$(mktemp -d "${TMPDIR:-/tmp}/solite-demo.XXXXXX")
AUTH_FILE="$AUTH_DIR/auth"
: >"$AUTH_FILE"

# The account (spec 029): the password comes from SOLITE_PASSWORD, never from an argument, and is
# never printed; the user name from SOLITE_USER (admin when unset). The box is asked whether it
# needs an account: set it up when it does, else log in. The token goes to curl in a header file.
SOLITE_USER=${SOLITE_USER:-admin}
export SOLITE_USER
if [ -z "${SOLITE_PASSWORD:-}" ]; then
  echo "demo-dashboard: set SOLITE_PASSWORD (the password of the box)" >&2
  exit 2
fi
export SOLITE_PASSWORD
# Prints the host's `error` text of an answer file, else the status.
refusal() {
  python3 -c '
import sys, json
try:
    print(json.load(open(sys.argv[1])).get("error", "refused"))
except (ValueError, OSError, AttributeError):
    print("refused")' "$1"
}
# Sets the account up (when the host asks for one) or logs in; writes the token header file.
sign_in() {
  if ! STATUS=$(curl -sS -f --max-time 10 "$API/auth/status" 2>/dev/null); then
    return 1
  fi
  case "$STATUS" in *'"setupRequired":true'*) ROUTE=setup ;; *) ROUTE=login ;; esac
  export ROUTE
  python3 -c '
import os, json
body = {"username": os.environ["SOLITE_USER"], "password": os.environ["SOLITE_PASSWORD"]}
if os.environ["ROUTE"] == "setup":
    body["displayName"] = os.environ["SOLITE_USER"]
print(json.dumps(body))' | curl -sS -o "$AUTH_DIR/answer" -w '%{http_code}' --max-time 30 \
    -X POST "$API/auth/$ROUTE" -H "$JSON" -d @- >"$AUTH_DIR/code" 2>/dev/null || echo 000 >"$AUTH_DIR/code"
  CODE=$(cat "$AUTH_DIR/code")
  if [ "$CODE" != 200 ] && [ "$CODE" != 201 ]; then
    echo "demo-dashboard: $ROUTE refused ($CODE): $(refusal "$AUTH_DIR/answer")" >&2
    exit 1
  fi
  python3 -c '
import sys, json
print("Authorization: Bearer " + json.load(open(sys.argv[1]))["accessToken"])' "$AUTH_DIR/answer" >"$AUTH_FILE"
  rm -f "$AUTH_DIR/answer" "$AUTH_DIR/code"
}

# The `id` of a JSON object read on the standard input.
# An empty or unexpected answer (a call that failed) stops the script with a clear message.
id_of() {
  python3 -c '
import sys, json
text = sys.stdin.read()
try:
    print(json.loads(text)["id"])
except (ValueError, KeyError, TypeError):
    sys.exit("demo-dashboard: the host did not answer with an object that has an id: " + (text.strip()[:200] or "empty answer"))'
}

ZONE=""
# Once the zone exists, any failure leaves a half-built demo: say how to remove it (the zone's
# equipments and devices stay; nothing is deleted here).
undo_hint() {
  status=$?
  rm -rf "$AUTH_DIR"
  if [ "$status" -ne 0 ] && [ -n "$ZONE" ]; then
    echo "demo-dashboard: failed after creating the zone $ZONE; to undo it:" >&2
    echo "  curl -sS -f -X DELETE $API/zones/$ZONE -H 'Authorization: Bearer <access token>'" >&2
  fi
}
trap undo_hint EXIT

if ! sign_in; then
  echo "demo-dashboard: no host answers at $HOST_PART:$PORT: start it with --sim scenarios/dashboard.json --serve (or give the box's address)" >&2
  exit 1
fi
ZONES=$(curl -sS -f -H "@$AUTH_FILE" "$API/zones")
if echo "$ZONES" | python3 -c '
import sys, json
def names(zones):
    for z in zones:
        yield z["name"]
        yield from names(z.get("children", []))
sys.exit(0 if "Dashboard demo" in names(json.load(sys.stdin)) else 1)'; then
  echo "demo-dashboard: a zone named Dashboard demo exists already: nothing done" >&2
  exit 1
fi

DEVICES=$(curl -sS -f -H "@$AUTH_FILE" "$API/devices")
# The id of the first paired device of this model (empty when none is).
device_id() {
  echo "$DEVICES" | python3 -c "
import sys, json
ids = [d['id'] for d in json.load(sys.stdin) if d.get('model') == sys.argv[1]]
print(ids[0] if ids else '')" "$1"
}

CREATED=$(curl -sS -f -H "@$AUTH_FILE" -X POST "$API/zones" -H "$JSON" -d '{"name":"Dashboard demo"}')
ZONE=$(echo "$CREATED" | id_of)
echo "zone      $ZONE"
# Places the device of a model in the zone and binds an equipment of this type to it.
equip() {
  MODEL=$1; NAME=$2; TYPE=$3
  DEVICE=$(device_id "$MODEL")
  if [ -z "$DEVICE" ]; then
    echo "demo-dashboard: the device $MODEL is missing: pair first (--pair 30)" >&2
    exit 1
  fi
  curl -sS -f -H "@$AUTH_FILE" -X PUT "$API/devices/$DEVICE" -H "$JSON" -d "{\"zoneId\":\"$ZONE\"}" > /dev/null
  EQUIPMENT=$(curl -sS -f -H "@$AUTH_FILE" -X POST "$API/equipments" -H "$JSON" \
    -d "{\"name\":\"$NAME\",\"type\":\"$TYPE\",\"zoneId\":\"$ZONE\",\"deviceIds\":[\"$DEVICE\"]}" | id_of)
  echo "equipment $EQUIPMENT  $NAME ($TYPE)"
}
equip ZBMINIR2 "Relay light" light_onoff
equip DIM01 "Dimmer" light_dimmable
equip CLR01 "Colour bulb" light_color
equip SHT01 "Shutter" shutter
equip THM01 "Thermostat" thermostat
equip TH01 "Climate" sensor
equip PLG01 "Plug" switch
equip BTN01 "Button" button
echo "Open the interface, Dashboard, Edit, Add a widget: a tile per equipment, and a zone tile per family."
