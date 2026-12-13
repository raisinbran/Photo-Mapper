import { expect, it } from 'vitest';
import { listLoads } from './listLoads';

/** A load whose answer the test releases by hand, in any order. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((ok, fail) => {
    resolve = ok;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function setup() {
  const problems: (string | null)[] = [];
  const applied: string[] = [];
  const loads = listLoads((p) => problems.push(p));
  const problem = () => (problems.length ? problems[problems.length - 1] : null);
  const start = (rows: string) => {
    const answer = deferred<string>();
    const done = loads.load(() => answer.promise, (r) => applied.push(r)).catch(() => 'failed');
    return { answer, done, rows };
  };
  return { loads, problems, applied, problem, start };
}

it('reports a failed reload after a removal and clears it when a retry applies', async () => {
  const t = setup();
  t.loads.removed();
  const first = t.start('after');
  first.answer.reject('disk busy');
  expect(await first.done).toBe('failed');
  expect(t.problem()).toContain('could not be reloaded, so it may still show removed photos: disk busy');
  const retry = t.start('after');
  retry.answer.resolve('fresh');
  await retry.done;
  expect(t.applied).toEqual(['fresh']);
  expect(t.problem()).toBeNull();
});

it('keeps a newer successful load when an older retry fails afterwards', async () => {
  const t = setup();
  t.loads.removed();
  const failed = t.start('after');
  failed.answer.reject('disk busy');
  await failed.done;
  const retry = t.start('retry');
  const importReload = t.start('import');
  importReload.answer.resolve('fresh');
  await importReload.done;
  expect(t.problem()).toBeNull();
  retry.answer.reject('late failure');
  await retry.done;
  expect(t.problem()).toBeNull();
  expect(t.applied).toEqual(['fresh']);
});

it('does not count a superseded reload as caught up when the newer one fails', async () => {
  const t = setup();
  t.loads.removed();
  const removalReload = t.start('removal');
  const startupReload = t.start('startup');
  removalReload.answer.resolve('rows A');
  await removalReload.done;
  expect(t.applied).toEqual([]);
  expect(t.problems).toEqual([]);
  startupReload.answer.reject('check failed');
  await startupReload.done;
  expect(t.problem()).toContain('may still show removed photos: check failed');
});

it('ignores a load that started before the removal, even if it finishes last', async () => {
  const t = setup();
  const before = t.start('before');
  t.loads.removed();
  const after = t.start('after');
  after.answer.reject('disk busy');
  await after.done;
  before.answer.resolve('old rows');
  await before.done;
  expect(t.applied).toEqual([]);
  expect(t.problem()).toContain('disk busy');
});

it('reports nothing for an ordinary failed load when no photos were removed', async () => {
  const t = setup();
  const load = t.start('plain');
  load.answer.reject('disk busy');
  expect(await load.done).toBe('failed');
  expect(t.problems).toEqual([]);
});
