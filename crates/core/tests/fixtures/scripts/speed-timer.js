// A timer of 10 seconds, logged when it fires (spec 099: the task's waits follow the clock's speed).
recipe({
  api: 1,
  version: "1.0.0",
  id: "speed-timer",
  name: "Speed timer",
  description: "after 10 s",
  slots: {},
  start: function (api) {
    api.after("10s", function () { api.log("fired"); });
  },
});
