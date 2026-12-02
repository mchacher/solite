// A recipe that writes its state at each motion change: its book is locked at each call (spec 099,
// the lock order of D124: a reader takes the home and then the book, the task the book alone).
recipe({
  api: 1,
  version: "1.0.0",
  id: "count-state",
  name: "Count state",
  description: "Counts the motion changes in its state",
  slots: {},
  start: function (api) {
    var n = 0;
    api.onZone("motion", function () { n++; api.state.set("n", n); });
  },
});
