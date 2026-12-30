// The thin JavaScript layer of Solite's script-recipe API, version 1 (spec 041, R2; spec 088). It
// runs in the recipe's own context before the recipe's source and returns the entry points the
// Rust side calls. What each instance keeps (its handlers, timers and state) and the checks of the
// bounds are in Rust (`book.rs`): the compiled layer cannot be shared between contexts, native code
// can, so the layer holds only what has to live in the context: the script's own values (the
// callbacks, kept by id), `Date`, `console`, `recipe()`, the coercions JavaScript does (they can
// run the script's own code, which must not run from native code, deeper in the stack) and the
// handling of a callback's error. QuickJS keeps the source text of every function it compiles,
// nested ones again inside the ones around them: the layer is written short, and its methods are
// functions of the outer level that the instance binds to its own native function (`n`).
// The engine's one native function (`N`) is captured here and removed from the globals: the script
// cannot reach it. N(handle, generation, callbacks, operation, ...): every call into the engine
// goes by operation, instance handle and generation; Rust refuses a handle that is not one of this
// recipe's. The placeholders `@NAME@` are replaced by Rust with the numbers of the operations.
// The entry points are the value this script evaluates to; Rust keeps them as the global
// `__solite_shim` (not enumerable), since a saved value cannot move between threads. A script that
// reached them could only call into its own recipe's instances.
(function () {
  "use strict";
  // `G` is the native function for what belongs to no instance.
  var N = globalThis.__host, G = N.bind(null, 0, 0, 0);
  delete globalThis.__host;
  var RD = Date;
  // Captured here: a script that rewrites `JSON.stringify` or `String.prototype.toWellFormed`
  // changes nothing of what the engine is told.
  var J = JSON.stringify, P = JSON.parse;
  var wf = Function.prototype.call.bind(String.prototype.toWellFormed);
  var isWf = Function.prototype.call.bind(String.prototype.isWellFormed);
  var defs = 0, defn = null;
  // The callbacks of the instances, by handle and then by id (a timer's id, or the negative id of a
  // handler): Rust chooses which one to call and says so by its id.
  var fns = Object.create(null);
  // Promises rejected with no handler yet (at most 8 kept) during the call: a throw inside a
  // `then` is one, and the engine would not otherwise hear of it.
  var rej = [];
  var ZA = ["motion", "luminosity", "motionSensors"];
  // What the API does not give in Solite (made once for the recipe, not once per instance).
  var NO_MODE = G.bind(null, @NA@, "mode"), NO_HISTORY = G.bind(null, @NA@, "history");
  var NO_ENERGY = { claim: G.bind(null, @NA@, "energy"), release: G.bind(null, @NA@, "energy") };

  // ---- Time: Date is pinned to the wall clock of the call ----
  function PD() {
    if (!new.target) return new RD(G(@WALL@)).toString();
    return arguments.length ? new RD(...arguments) : new RD(G(@WALL@));
  }
  PD.prototype = RD.prototype;
  PD.now = G.bind(null, @WALL@);
  PD.UTC = RD.UTC;
  PD.parse = RD.parse;
  globalThis.Date = PD;

  // ---- Log ----
  function al(level, text) {
    if (!G(@ROOM@)) return;
    text = String(text);
    if (text.length > 400) {
      // Never cut a surrogate pair in two.
      var c = text.charCodeAt(399);
      text = text.slice(0, c >= 0xd800 && c < 0xdc00 ? 399 : 400);
    }
    G(@LOG@, level, wf(text));
  }
  var log = al.bind(null, 0);
  log.warn = al.bind(null, 1);
  log.error = al.bind(null, 2);
  globalThis.console = { log: log, info: log, warn: log.warn, error: log.error };

  // ---- The definition: `recipe({...})`, once, at the top level of the script ----
  globalThis.recipe = function (d) { defs++; if (defs === 1) defn = d; };

  // ---- Errors ----
  function msg(e) { return e !== null && e !== undefined && e.message !== undefined ? String(e.message) : String(e); }
  // A failure of the recipe as a whole, not of the instance.
  function fo(e) {
    if (e === null || e === undefined) return null;
    var m = msg(e);
    if (e.name === "RangeError" && m.indexOf("stack") >= 0) return "stack overflow";
    if (e.name === "InternalError" && m.indexOf("out of memory") >= 0) return "out of memory";
    return null;
  }
  // ---- The API of an instance ----
  // Each method takes the instance's native function `n` first (the instance binds it). `sl` asks
  // for the slot by the script's value as a property key, as `hasOwnProperty` reads it (a symbol
  // stays one); the engine answers `undefined` for a slot the instance has not.
  function sl(n, name, equipment) {
    var i = n(@SLOT@, typeof name === "symbol" ? name : String(name), equipment);
    if (i === undefined) throw new Error("Unknown slot: " + name);
    return i;
  }
  function on(n, name, alias, fn) {
    var i = sl(n, name, 1);
    if (typeof fn !== "function") throw new TypeError("on: a function is expected");
    alias = String(alias);
    if (!isWf(alias)) throw new Error("on: the alias is not valid text");
    n(@ON@, i, alias, fn);
  }
  function oz(n, alias, fn) {
    alias = String(alias);
    var z = ZA.indexOf(alias);
    if (z < 0) throw new Error("Unknown zone data: " + alias);
    if (typeof fn !== "function") throw new TypeError("onZone: a function is expected");
    n(@ON_ZONE@, z, fn);
  }
  function get(n, name, alias) { return n(@GET@, sl(n, name, 0), String(alias), name); }
  // `only` (Solite's own): the ids, among the slot's, that the order is for.
  function order(n, name, alias, value, only) {
    var i = sl(n, name, 1), json = J(value);
    if (json === undefined) throw new TypeError("order: the value cannot be sent");
    return n(@ORDER@, i, String(alias), json, name, only === undefined ? "" : J(only));
  }
  function at(n, time, fn) {
    if (typeof fn !== "function") throw new TypeError("at: a function is expected");
    var p = String(time).split(":"), two = p.length === 2;
    return n(@AT@, two ? Number(p[0]) : NaN, two ? Number(p[1]) : NaN, two ? p[1].length : 0, fn);
  }
  function put(n, key, value) {
    key = String(key);
    var json = J(value);
    if (json === undefined) throw new TypeError("state.set: the value cannot be kept");
    n(@ST_SET@, J(key), json);
  }
  function read(n, key) {
    var json = n(@ST_GET@, J(String(key)));
    return json === undefined ? undefined : P(json);
  }
  // One instance's API object: each method is a function above bound to `n`, the native function
  // bound to the instance (handle, generation, callbacks by id). The methods keep working when
  // detached (`var st = api.state`). An object of an instance that stopped (whatever handle the
  // engine gave again) changes nothing the engine keeps.
  function mk(h, gen, params, t) {
    var n = N.bind(null, h, gen, t);
    return {
      params: params,
      on: on.bind(null, n),
      onZone: oz.bind(null, n),
      onMotionReport: n.bind(null, @ON_MOTION@),
      get: get.bind(null, n),
      order: order.bind(null, n),
      after: n.bind(null, @AFTER@),
      every: n.bind(null, @EVERY@),
      at: at.bind(null, n),
      cancel: n.bind(null, @CANCEL@),
      now: G.bind(null, @NOW@),
      state: {
        set: put.bind(null, n),
        get: read.bind(null, n),
        delete: function (key) { return n(@ST_DEL@, J(String(key))); }
      },
      log: log,
      mode: NO_MODE,
      energy: NO_ENERGY,
      history: NO_HISTORY
    };
  }

  // `home.equipment(id)` and `home.zone(id)`: the text of the id, made well formed; the engine
  // answers with a JSON text, or `null`.
  function F(op, id) {
    var f = G(op, wf(String(id)));
    return f === null ? null : P(f);
  }

  var entry = {
    // What the script declared: a JSON text for Rust to check.
    def: function () {
      var d = defn;
      if (defs !== 1 || d === null || typeof d !== "object") return J({ count: defs });
      // The slots as [id, definition] pairs: an object's order is lost once it is parsed in Rust.
      var s = d.slots, pairs = null;
      if (s === undefined) pairs = [];
      else if (s !== null && typeof s === "object" && !Array.isArray(s)) {
        pairs = [];
        for (var k in s) if (Object.prototype.hasOwnProperty.call(s, k)) pairs.push([k, s[k]]);
      }
      var text = J({
        count: defs, api: d.api, id: d.id, version: d.version, name: d.name, description: d.description,
        icon: d.icon, i18n: d.i18n, slots: pairs,
        hasStart: typeof d.start === "function", hasValidate: typeof d.validate === "function"
      });
      // Rust has what it needs: only the two functions stay in memory.
      defn = { start: d.start, validate: d.validate };
      return text;
    },
    validate: function (paramsJson) {
      rej = [];
      try {
        // `validate` may look at the equipments its own params name, and no others: Rust answers
        // only for those.
        var home = { equipment: F.bind(null, @FACTS@), zone: F.bind(null, @ZONE_FACTS@) };
        var r = defn.validate(P(paramsJson), home);
        return typeof r === "string" && r !== "" ? "v:" + r : "";
      } catch (e) {
        var f = fo(e);
        return f !== null ? "f:" + f : "e:" + msg(e);
      }
    },
    start: function (h, gen, paramsJson) {
      rej = [];
      try { defn.start(mk(h, gen, P(paramsJson), fns[h] = Object.create(null))); } catch (e) {
        var f = fo(e);
        return f !== null ? "f:" + f : "e:" + msg(e);
      }
      return "";
    },
    // Runs one callback of an instance, chosen by Rust; `drop` frees its entry first (an `after`
    // that fired). An id with no entry does nothing. `c` is a motion report's only: whether the sensor said motion before.
    // The callback's error is a log line, the call goes on; a failure of the recipe is kept by the
    // engine for the end of the call.
    call: function (h, id, a, b, drop, c) {
      var t = fns[h];
      if (t === undefined) return;
      var fn = t[id];
      if (drop) delete t[id];
      if (fn !== undefined) {
        try { if (c === undefined) fn(a, b); else fn(a, b, c); } catch (e) {
          var f = fo(e);
          if (f !== null) G(@FAIL@, f); else al(2, "Script error: " + msg(e));
        }
      }
    },
    // The end of a call, once the pending jobs have run: a promise rejected and never handled is an
    // error of the script.
    settle: function () {
      for (var r = 0; r < rej.length; r++) {
        var why = fo(rej[r][1]);
        if (why !== null) G(@FAIL@, why); else al(2, "Script error: " + msg(rej[r][1]));
      }
      rej = [];
    },
    // The engine's hook on promise rejections (set by Rust once the layer is loaded).
    rejected: function (p, reason, handled) {
      if (!handled) { if (rej.length < 8) rej.push([p, reason]); return; }
      for (var i = 0; i < rej.length; i++) if (rej[i][0] === p) { rej.splice(i, 1); return; }
    },
    stop: function (h) { delete fns[h]; }
  };
  Object.freeze(entry);
  Object.defineProperty(globalThis, "__solite_shim", { value: entry, enumerable: false, configurable: false, writable: false });
})();
