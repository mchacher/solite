// presence-heater: the port of Sowel's `sowel-recipe-presence-heater` 1.0.1 to the script API
// (spec 084): Sowel's id, slots, info, texts and behaviour, adapted for Solite where its engine
// differs (the time of day is the home's, `api.now().localTime`, where Sowel reads `new Date()`;
// while the clock is not set there is no time of day, so no night window is active until it is;
// a refused order's reason is logged; the orders go to every heater at once, `api.order`). Fil
// pilote convention: relay OFF = comfort, relay ON = eco. Solite's orders carry no list of
// accepted values, so the value sent is Sowel's fallback, "ON" or "OFF" (a relay takes them in
// any case). The top level is shared by the instances, so it holds functions only: each takes the
// instance's data `c` (made in `start`). `api.now()` is read once per entry point and passed down
// (the engine's stack is small).
var GRACE_MS = 5000;

// ---- Time windows ----
function minutesOf(text) {
  var p = text.split(":").map(Number);
  return p[0] * 60 + p[1];
}
// The minutes of the day of an entry point, or null while the clock is not set.
function clockOf(c) {
  var n = c.api.now();
  if (n.localTime === null) return null;
  return minutesOf(n.localTime);
}
function isInNightWindow(c, t) {
  if (!c.hasNight || t === null) return false;
  var s = minutesOf(c.nightStart), e = minutesOf(c.nightEnd);
  if (s <= e) return t >= s && t < e;
  return t >= s || t < e;
}
function hasMotion(c) {
  return c.api.get("zone", "motion") === true;
}
function formatDuration(ms) {
  if (ms >= 3600000) return Math.round(ms / 3600000) + "h";
  if (ms >= 60000) return Math.round(ms / 60000) + "min";
  return Math.round(ms / 1000) + "s";
}

// ---- The relay: OFF = comfort, ON = eco ----
function isComfortState(value) {
  var on = value === true || String(value).toUpperCase() === "ON";
  return !on;
}

// ---- Timers and state ----
function clearTimerState(c) {
  c.api.state.delete("timerExpiresAt");
}
function cancelEcoTimer(c) {
  if (c.ecoId !== null) c.api.cancel(c.ecoId);
  c.ecoId = null;
}
function cancelFailsafeTimer(c) {
  if (c.failsafeId !== null) {
    c.api.cancel(c.failsafeId);
    c.failsafeId = null;
    c.api.state.delete("failsafeExpiresAt");
  }
}
function clearOverrideMode(c) {
  if (!c.override) return;
  c.override = false;
  c.api.state.delete("overrideMode");
}
function startEcoTimer(c, suffix) {
  cancelEcoTimer(c);
  c.ecoId = c.api.after(c.timeout, function () {
    c.ecoId = null;
    clearTimerState(c);
    setEco(c, "No motion for " + formatDuration(c.timeout) + suffix);
  });
  c.api.state.set("timerExpiresAt", new Date(Date.now() + c.timeout).toISOString());
}
function startFailsafeTimer(c) {
  if (c.maxOn === null) return;
  cancelFailsafeTimer(c);
  c.failsafeId = c.api.after(c.maxOn, function () {
    c.failsafeId = null;
    c.api.state.delete("failsafeExpiresAt");
    cancelEcoTimer(c);
    clearTimerState(c);
    setEco(c, "Failsafe: forced eco after " + formatDuration(c.maxOn) + " max comfort duration");
  });
  c.api.state.set("failsafeExpiresAt", new Date(Date.now() + c.maxOn).toISOString());
}

// ---- Actions ----
function send(c, mode, value, reason) {
  c.mode = mode;
  c.api.state.set("currentMode", mode);
  c.graceUntil = Date.now() + GRACE_MS;
  var refused = c.api.order("heaters", "state", value);
  for (var i = 0; i < refused.length; i++) {
    c.api.log.error("Heater " + refused[i].id + " " + mode + " FAILED: " + refused[i].reason);
  }
  c.api.log(reason + " — heaters set to " + mode);
}
// Fil pilote: comfort = relay OFF.
function setComfort(c, reason) {
  send(c, "comfort", "OFF", reason);
  startFailsafeTimer(c);
}
// Fil pilote: eco = relay ON.
function setEco(c, reason) {
  send(c, "eco", "ON", reason);
  clearOverrideMode(c);
  cancelFailsafeTimer(c);
}

// ---- Events ----
function onZoneChanged(c, motion) {
  // Override mode: the recipe is suspended, only the room's vacancy is tracked.
  if (c.override) {
    if (motion) {
      cancelEcoTimer(c);
      clearTimerState(c);
    } else {
      startEcoTimer(c, " — override cleared");
    }
    return;
  }
  // Night window: eco whatever the motion.
  if (isInNightWindow(c, clockOf(c))) {
    if (c.mode === "comfort") {
      cancelEcoTimer(c);
      clearTimerState(c);
      cancelFailsafeTimer(c);
      setEco(c, "Night window — forced eco");
    }
    return;
  }
  if (motion) {
    cancelEcoTimer(c);
    clearTimerState(c);
    if (c.mode === "eco") setComfort(c, "Motion detected");
  } else if (c.mode === "comfort") {
    startEcoTimer(c, "");
  }
}
function onHeaterStateChanged(c, value) {
  if (c.override) return;
  if (Date.now() < c.graceUntil) return;
  // An unexpected state is a manual change.
  var comfort = isComfortState(value);
  if ((c.mode === "comfort" && !comfort) || (c.mode === "eco" && comfort)) {
    c.override = true;
    c.api.state.set("overrideMode", true);
    c.api.log("Manual relay change detected — entering override mode");
  }
}

// ---- The night check (every minute) ----
function checkNightTransition(c) {
  if (c.override) return;
  var inNight = isInNightWindow(c, clockOf(c));
  // Entering the night window: eco.
  if (inNight && c.mode === "comfort") {
    cancelEcoTimer(c);
    clearTimerState(c);
    cancelFailsafeTimer(c);
    setEco(c, "Night window started — forced eco");
  }
  // Leaving it: back by the motion.
  if (!inNight && c.mode === "eco" && hasMotion(c)) {
    setComfort(c, "Night window ended — motion present");
  }
}

// ---- The start sync ----
function syncOnStart(c, t) {
  if (isInNightWindow(c, t)) setEco(c, "Recipe activated — night window active");
  else if (hasMotion(c)) setComfort(c, "Recipe activated — motion detected");
  else setEco(c, "Recipe activated — no motion");
}

// ---- Validation helpers ----
function given(v) {
  return v !== undefined && v !== null && v !== "";
}
function str(v) {
  return typeof v === "string" && v !== "" ? v : null;
}
// Two digits, a colon, two digits (the engine has no regular expressions).
function hhmm(v) {
  if (typeof v !== "string" || v.length !== 5 || v.charAt(2) !== ":") return false;
  for (var i = 0; i < 5; i++) {
    var d = v.charCodeAt(i);
    if (i !== 2 && (d < 48 || d > 57)) return false;
  }
  return true;
}
function durationText(v) {
  return "Invalid duration format: " + String(v) + '. Use e.g. "10m", "30s", "1h"';
}
function idList(value) {
  var out = [], list = value, i;
  if (typeof value === "string" && value.length > 0) list = value.split(",");
  if (!Array.isArray(list)) return out;
  for (i = 0; i < list.length; i++) if (typeof list[i] === "string" && list[i] !== "") out.push(list[i]);
  return out;
}

// ---- The slots and their texts ----
function tables() {
var SLOTS = {
  zone: { type: "zone", name: "Zone", description: "Zone to monitor for presence", required: true },
  heaters: {
    type: "equipment",
    name: "Heaters",
    description: "Electric heater equipments (relay-controlled)",
    required: true,
    list: true,
    constraints: { equipmentType: "heater" }
  },
  timeout: {
    type: "duration",
    name: "Timeout",
    description: "Delay with no motion before switching to eco",
    required: true,
    defaultValue: "30m"
  },
  nightStart: {
    type: "time",
    name: "Night Start",
    description: "Start of forced eco window (HH:MM)",
    required: false,
    group: "night"
  },
  nightEnd: {
    type: "time",
    name: "Night End",
    description: "End of forced eco window (HH:MM)",
    required: false,
    group: "night"
  },
  maxOnDuration: {
    type: "duration",
    name: "Max Comfort Duration",
    description: "Force eco after this duration even with continued motion (safety)",
    required: false
  }
};
var FR = {
  zone: { name: "Zone", description: "Zone à surveiller" },
  heaters: { name: "Radiateurs", description: "Radiateurs électriques (contrôlés par relais)" },
  timeout: { name: "Délai", description: "Délai sans mouvement avant passage en éco" },
  nightStart: { name: "Début nuit", description: "Début de la plage éco forcé (HH:MM)" },
  nightEnd: { name: "Fin nuit", description: "Fin de la plage éco forcé (HH:MM)" },
  maxOnDuration: {
    name: "Durée max confort",
    description: "Forcer éco après cette durée même si mouvement continu (sécurité)"
  }
};
return { slots: SLOTS, fr: FR };
}

function define(T) {
return {
  api: 1,
  id: "presence-heater",
  version: "1.0.1",
  name: "Presence Heater",
  description:
    "Switches electric heaters to comfort on motion, eco after absence timeout. Fil pilote convention: relay OFF = comfort, relay ON = eco.",
  icon: "Heater",
  i18n: {
    fr: {
      name: "Chauffage présence",
      description:
        "Passe les radiateurs électriques en confort sur mouvement, éco après un délai sans présence. Convention fil pilote : relais OFF = confort, relais ON = éco.",
      slots: T.fr,
      groups: { night: "Nuit" }
    },
    en: {
      name: "Presence Heater",
      description:
        "Switches electric heaters to comfort on motion, eco after absence timeout. Fil pilote: relay OFF = comfort, relay ON = eco.",
      groups: { night: "Night" }
    }
  },
  slots: T.slots,

  // Sowel's `validate`, with its texts and in its order (the host's own checks of the slots
  // follow, and can only refuse more).
  validate: function (params, home) {
    var i, item, ids, ns, ne, hasNs, hasNe;
    if (typeof params.zone !== "string" || params.zone === "") return "Zone parameter is required";
    if (!home.zone(params.zone)) return "Zone not found: " + params.zone;
    ids = idList(params.heaters);
    if (ids.length === 0) return "At least one heater is required";
    for (i = 0; i < ids.length; i++) {
      item = home.equipment(ids[i]);
      if (!item) return "Heater equipment not found: " + ids[i];
      if (item.type !== "heater") return 'Equipment "' + item.name + '" is not a heater';
      if (item.orders.indexOf("state") < 0) return 'Heater "' + item.name + '" has no "state" order binding';
    }
    if (params.timeout && typeof params.timeout !== "number") return durationText(params.timeout);
    ns = params.nightStart;
    ne = params.nightEnd;
    hasNs = given(ns);
    hasNe = given(ne);
    if (hasNs !== hasNe) return "nightStart and nightEnd must both be provided or both omitted";
    if (hasNs && typeof ns === "string" && !hhmm(ns)) return "nightStart must be in HH:MM format";
    if (hasNe && typeof ne === "string" && !hhmm(ne)) return "nightEnd must be in HH:MM format";
    if (given(params.maxOnDuration) && typeof params.maxOnDuration !== "number") return durationText(params.maxOnDuration);
    return "";
  },

  start: function (api) {
    var p = api.params;
    var c = {
      api: api,
      timeout: Math.max(100, p.timeout || 1800000),
      nightStart: str(p.nightStart),
      nightEnd: str(p.nightEnd),
      maxOn: given(p.maxOnDuration) ? Math.max(100, p.maxOnDuration) : null,
      hasNight: false,
      mode: "eco",
      override: false,
      graceUntil: 0, // wall clock
      ecoId: null,
      failsafeId: null
    };
    c.hasNight = c.nightStart !== null && c.nightEnd !== null;

    api.state.delete("overrideMode");
    api.state.set("currentMode", "eco");
    if (api.get("zone", "motionSensors") === 0) {
      api.log.warn("Zone has no motion sensors — recipe will only work with night window");
    }

    api.onZone("motion", function (motion) {
      onZoneChanged(c, motion === true);
    });
    api.on("heaters", "state", function (value) {
      onHeaterStateChanged(c, value);
    });
    if (c.hasNight) {
      api.every(60000, function () {
        checkNightTransition(c);
      });
    }
    syncOnStart(c, clockOf(c));
  }
};
}
recipe(define(tables()));
// The definition is made: its builders are not needed again, and their code and texts are freed.
tables = define = undefined;
