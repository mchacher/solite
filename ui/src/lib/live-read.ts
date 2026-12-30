// Solite's own file: the one rule of the stores that read a list and follow live events. An HTTP
// answer can be older than what the screen already knows: an answer of a read started before one
// already applied is dropped, and the events received while a read was on its way are applied again
// to its answer.

/** Events kept per read, one per key: past it the oldest is forgotten. */
const MAX_PATCHES = 500;

export function liveRead<T>() {
  let started = 0;
  let applied = 0;
  /** The events of each read on its way. */
  const reads = new Set<Map<string, (value: T) => T>>();
  return {
    /** A live event, as a change of the read value; a later one with the same key replaces it. */
    record(key: string, patch: (value: T) => T): void {
      for (const patches of reads) {
        patches.delete(key);
        patches.set(key, patch);
        if (patches.size > MAX_PATCHES) patches.delete(patches.keys().next().value!);
      }
    },
    async run(
      read: () => Promise<T>,
      commit: (value: T) => void,
      fail: (err: unknown) => void,
    ): Promise<void> {
      const mine = ++started;
      const patches = new Map<string, (value: T) => T>();
      reads.add(patches);
      try {
        let value: T = await read();
        if (mine < applied) return;
        applied = mine;
        for (const patch of patches.values()) value = patch(value);
        commit(value);
      } catch (err) {
        if (mine > applied) fail(err);
      } finally {
        reads.delete(patches);
      }
    },
  };
}
