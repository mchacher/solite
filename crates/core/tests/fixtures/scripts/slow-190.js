// A recipe busy for most of its 200 ms limit at each motion change (spec 099: the radio and the API
// must not wait for it), then logging that it is done. `Date` is pinned to the call's start, so the
// time is spent by a loop of `ITERATIONS` turns: the test replaces the word by the count that takes
// the call 60 ms on its machine (about 190 ms was the spec's, which a machine that is busy with
// other work passes: the engine stops the call at 200 ms and the recipe fails).
recipe({
  api: 1,
  version: "1.0.0",
  id: "slow-190",
  name: "Slow 190",
  description: "Works for a while on each motion change",
  slots: {},
  start: function (api) {
    api.onZone("motion", function () {
      var n = 0;
      for (var i = 0; i < ITERATIONS; i++) { n += i; }
      api.log("done");
    });
  },
});
