// A recipe that fills an instance's book (spec 088) to every bound of the script API: 32 handlers
// with distinct aliases of 511 bytes in all (the bound is 512), 16 timers and a state of
// 512 bytes. `fill: false` starts the same instance with an empty book, for the measure of what
// the book costs.
recipe({
  api: 1,
  id: "book-bounds",
  name: "Book bounds",
  description: "Fills the book of its instance",
  version: "1.0.0",
  slots: {
    light: { type: "equipment", name: "Light" },
    fill: { type: "boolean", name: "Fill", defaultValue: true },
  },
  start: function (api) {
    if (!api.params.fill) return;
    // The first alias is 63 bytes and the others 64, and the state grows from 300 bytes to 512: a
    // text that grew by doubling would hold far more than its bound.
    // 8 distinct aliases hold 511 of the 512 bytes; the other 24 handlers listen to one of them.
    var aliases = [];
    for (var i = 0; i < 8; i++) {
      var alias = "a" + i;
      while (alias.length < (i === 0 ? 63 : 64)) alias += "x";
      aliases.push(alias);
    }
    for (var h = 0; h < 32; h++) api.on("light", aliases[h % 8], function () {});
    for (var j = 0; j < 16; j++) api.after("1h", function () {});
    api.state.set("k", "x".repeat(300 - 8));
    api.state.set("k", "x".repeat(512 - 8));
  },
});
