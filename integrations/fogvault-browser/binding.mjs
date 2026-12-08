import catalog from './errors.js';

const DOMAIN = new TextEncoder().encode('DFVBRG01');
const U64_MAX = (1n << 64n) - 1n;

// Catalog code of each detail listed under exactly one code.
const listed = new Map();
for (const [code, {details}] of Object.entries(catalog.errors)) {
  for (const detail of details) listed.set(detail, listed.has(detail) ? undefined : code);
}
const adapterCodes = {resource_limit: 'vault.full'};

// Detail for each FogVault error name, matching the native bridge.
const vaultDetails = {
  Authentication: 'invalid_credentials', ResourceLimit: 'resource_limit', Integrity: 'vault_integrity',
  InvalidInput: 'invalid_record', Crypto: 'crypto_failed', Capacity: 'capacity', Storage: 'storage_error',
  Exists: 'occupied_destination', NotFound: 'not_found', Locked: 'vault_locked', StaleSession: 'vault_locked',
  Conflict: 'vault_conflict', OperationIdReuse: 'operation_reused', OutcomeUnknown: 'outcome_unknown',
  UnsupportedCapability: 'unsupported_capability', ProviderDenied: 'key_access_denied',
  ProviderUnavailable: 'key_provider_unavailable', Cancelled: 'key_request_cancelled',
  ProviderInvalidResponse: 'invalid_key_material', ProviderIdentityChanged: 'key_provider_error',
  ProviderFailure: 'key_provider_error',
};

export class WorkspaceVaultError extends Error {
  constructor(detail, requestId) {
    const code = adapterCodes[detail] ?? listed.get(detail) ?? 'internal.unexpected';
    const {action, message} = catalog.errors[code];
    super(message);
    this.name = 'WorkspaceVaultError';
    this.code = code; this.detail = detail; this.action = action;
    if (requestId instanceof Uint8Array && requestId.length === 16) this.requestId = requestId.slice();
  }
}

/** Run a vault call, reporting its failure as a catalog error. */
export async function vaultCall(call) {
  try { return await call(); } catch (error) {
    if (error instanceof WorkspaceVaultError) throw error;
    throw new WorkspaceVaultError(vaultDetails[error?.code] ?? 'vault_error', error?.requestId);
  }
}

export function bytes16(value) {
  if (!(value instanceof Uint8Array) || value.length !== 16 || !value.some(Boolean)) {
    throw new WorkspaceVaultError('invalid_identity');
  }
  return value.slice();
}

export function equalBytes(a, b) {
  return a.length === b.length && a.every((value, index) => value === b[index]);
}

export function head(value) {
  if (!value || typeof value.revision !== 'string' || value.revision.length > 20 || !/^(0|[1-9][0-9]*)$/.test(value.revision)) {
    throw new WorkspaceVaultError('invalid_head');
  }
  const revision = BigInt(value.revision);
  const commit = value.commitId;
  if (revision > U64_MAX || !(commit instanceof Uint8Array || Array.isArray(commit)) ||
      commit.length !== 16 || !Array.from(commit).every(x => Number.isInteger(x) && x >= 0 && x <= 255)) {
    throw new WorkspaceVaultError('invalid_head');
  }
  return {revision: revision.toString(), commitId: Array.from(commit)};
}

export function sameHead(a, b) {
  const left = head(a), right = head(b);
  return left.revision === right.revision && equalBytes(left.commitId, right.commitId);
}

export function encodeBinding(namespace, recordId, parent, saved) {
  const data = new Uint8Array(88), view = new DataView(data.buffer);
  const before = head(parent), after = head(saved);
  data.set(DOMAIN); data.set(bytes16(namespace), 8); data.set(bytes16(recordId), 24);
  view.setBigUint64(40, BigInt(before.revision), true); data.set(before.commitId, 48);
  view.setBigUint64(64, BigInt(after.revision), true); data.set(after.commitId, 72);
  return data;
}

export function decodeBinding(value) {
  if (!(value instanceof Uint8Array) || value.length !== 88 || !equalBytes(value.subarray(0, 8), DOMAIN) ||
      !value.subarray(8, 24).some(Boolean) || !value.subarray(24, 40).some(Boolean)) {
    throw new WorkspaceVaultError('invalid_binding');
  }
  const view = new DataView(value.buffer, value.byteOffset, value.byteLength);
  return {
    namespace: bytes16(value.subarray(8, 24)), recordId: bytes16(value.subarray(24, 40)),
    parent: {revision: view.getBigUint64(40, true).toString(), commitId: Array.from(value.subarray(48, 64))},
    saved: {revision: view.getBigUint64(64, true).toString(), commitId: Array.from(value.subarray(72, 88))},
  };
}
