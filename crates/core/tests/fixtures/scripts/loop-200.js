// A recipe that loops until the engine stops it at its 200 ms limit: the recipe fails as a whole
// (spec 099: the same bounds hold for the radio and the API while it does).
recipe({
  api: 1,
  version: "1.0.0",
  id: "loop-200",
  name: "Loop 200",
  description: "Loops at each motion change",
  slots: {},
  start: function (api) {
    api.onZone("motion", function () {
      for (;;) {}
    });
  },
});
