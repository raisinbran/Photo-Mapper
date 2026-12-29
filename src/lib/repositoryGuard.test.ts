import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const repositoryRoot = fileURLToPath(new URL('../..', import.meta.url));
// The retired label, spelled in hex so that this file does not match itself.
const retiredLabel = Buffer.from('424348454e2d573130', 'hex').toString();

describe('repository text safeguards', () => {
  it('does not reintroduce the retired Windows label', () => {
    // Only files Git tracks: build output is large and is never committed.
    const search = spawnSync('git', ['grep', '--fixed-strings', '--files-with-matches', '-e', retiredLabel], {
      cwd: repositoryRoot,
      encoding: 'utf8'
    });

    // git grep exits with 1 when nothing matches, and above 1 when it fails.
    expect({ status: search.status, files: search.stdout }).toEqual({ status: 1, files: '' });
  });
});
