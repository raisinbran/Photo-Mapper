import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const repositoryRoot = fileURLToPath(new URL('../..', import.meta.url));
const blockedBytes = Buffer.from('424348454e2d573130', 'hex');
const skippedDirectories = new Set(['.git', 'dist', 'node_modules', 'target']);

function findBlockedReferences(directory: string, relativeDirectory = ''): string[] {
  const matches: string[] = [];

  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (!relativeDirectory && skippedDirectories.has(entry.name)) continue;

    const path = join(directory, entry.name);
    const relativePath = relativeDirectory ? `${relativeDirectory}/${entry.name}` : entry.name;

    if (entry.isDirectory()) {
      matches.push(...findBlockedReferences(path, relativePath));
    } else if (entry.isFile() && readFileSync(path).includes(blockedBytes)) {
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
