import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const repositoryRoot = fileURLToPath(new URL('../..', import.meta.url));
const blockedBytes = Buffer.from('424348454e2d573130', 'hex');
const skippedDirectories = new Set(['.git', 'dist', 'node_modules', 'target']);

function findBlockedReferences(directory: string, relativeDirectory = ''): string[] {
  const matches: string[] = [];

  for (const name of readdirSync(directory)) {
    if (skippedDirectories.has(name)) continue;

    const path = join(directory, name);
    const relativePath = relativeDirectory ? `${relativeDirectory}/${name}` : name;

    if (statSync(path).isDirectory()) {
      matches.push(...findBlockedReferences(path, relativePath));
    } else if (readFileSync(path).includes(blockedBytes)) {
      matches.push(relativePath);
    }
  }

  return matches;
}

describe('repository text safeguards', () => {
  it('does not reintroduce the retired Windows label', () => {
    expect(findBlockedReferences(repositoryRoot)).toEqual([]);
  });
});
