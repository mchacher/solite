// A recipe that reads the home in a loop at each motion change: thousands of short holds of the
// home's lock (spec 099, R4: the engine waits for at most one of them). `READS` is replaced by the
// test with the count that takes the call about 15 ms on its machine, measured by each test.
recipe({
  api: 1,
  version: "1.0.0",
  id: "reads-190",
  name: "Reads 190",
  description: "get in a loop",
  slots: {},
  start: function (api) {
    api.onZone("motion", function () {
      var reads = 0;
      for (var i = 0; i < READS; i++) { api.get("zone", "motion"); reads++; }
      api.log("reads " + (reads > 0));
    });
  },
});
