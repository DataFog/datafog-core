import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {encodeBinding, decodeBinding, head, vaultCall, WorkspaceVaultError} from '../binding.mjs';
import catalog from '../errors.js';

const fixture = JSON.parse(readFileSync(new URL('../../../fixtures/fogvault/record-binding-v1.json', import.meta.url), 'utf8'));
for (const vector of fixture.valid) test(`shared binding vector ${vector.id}`, () => {
  const bytes = encodeBinding(new Uint8Array(vector.namespace), new Uint8Array(vector.recordId), vector.parent, vector.saved);
  assert.equal(Buffer.from(bytes).toString('hex'), vector.metadataHex);
  const decoded = decodeBinding(bytes);
  assert.deepEqual(decoded.parent, vector.parent); assert.deepEqual(decoded.saved, vector.saved);
});
for (const vector of fixture.invalid) test(`reject shared binding ${vector.id}`, () => {
  assert.throws(() => decodeBinding(new Uint8Array(Buffer.from(vector.metadataHex, 'hex'))), {code: 'internal.invalid_request', detail: 'invalid_binding', action: 'report_issue'});
});
test('heads reject Number conversion, noncanonical decimals and overflowing u64', () => {
  for (const revision of [1, '01', '-1', '18446744073709551616', '1'.repeat(1000)]) {
    assert.throws(() => head({revision, commitId: Array(16).fill(1)}), {code: 'internal.invalid_request', detail: 'invalid_head'});
  }
});
test('errors.js matches the Core catalog', () => {
  assert.deepEqual(catalog, JSON.parse(readFileSync(new URL('../../../crates/core/errors.json', import.meta.url), 'utf8')));
});
test('adapter details report catalog codes and messages', () => {
  const full = new WorkspaceVaultError('resource_limit');
  assert.deepEqual([full.code, full.detail, full.action, full.message],
    ['vault.full', 'resource_limit', 'none', catalog.errors['vault.full'].message]);
  assert.equal(new WorkspaceVaultError('stale_plan').code, 'vault.changed_elsewhere');
  assert.equal(new WorkspaceVaultError('unlisted').code, 'internal.unexpected');
});
test('vault failures report the native bridge details', async () => {
  const fail = error => vaultCall(async () => { throw error; });
  await assert.rejects(fail({code: 'NotFound'}), {code: 'internal.invalid_request', detail: 'not_found'});
  await assert.rejects(fail({code: 'Conflict'}), {code: 'vault.changed_elsewhere', detail: 'vault_conflict'});
  await assert.rejects(fail({code: 'Authentication'}), {code: 'vault.wrong_credentials', detail: 'invalid_credentials'});
  const request = new Uint8Array(16).fill(7);
  const uncertain = await fail({code: 'OutcomeUnknown', requestId: request}).catch(error => error);
  assert.deepEqual([uncertain.code, uncertain.detail, uncertain.requestId], ['vault.save_uncertain', 'outcome_unknown', request]);
  await assert.rejects(fail(new TypeError('synthetic')), {code: 'internal.unexpected', detail: 'vault_error'});
  const own = new WorkspaceVaultError('stale_plan');
  await assert.rejects(fail(own), error => error === own);
});
