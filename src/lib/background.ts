// The library decodes two pictures at once. Pictures nobody asked for (row pictures and the ones on
// the map) take turns in one of those places, so the other is free for a photo the person picks or
// points at.
let tail: Promise<unknown> = Promise.resolve();

export function inBackground<T>(job: () => Promise<T>): Promise<T> {
  const run = tail.then(job);
  tail = run.catch(() => {});
  return run;
}
