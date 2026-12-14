import {init, Workspace, scan} from './node_modules/@datafog/wasm/index.js';
import {FogVault, randomId, clearRecord} from './node_modules/@datafog/fogvault-browser/dist/client.mjs';
import {FogVaultWorkspace} from './node_modules/@datafog/core-fogvault-browser/index.mjs';

const options = {limits: {payload: 16 * 1024 * 1024, metadata: 88, records: 64},
  storageProfile: 'arraybuffer', kdfProfiles: [{memory_kib: 65536, passes: 3}]};
const password = 'SYNTHETIC Core–FogVault integration password';
const cases = [], measurements = [], names = [], owners = new Set();
const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
function require(value, message) { if (!value) throw Error(message); }
async function rejected(run, code) {
  try { await run(); } catch (error) { require(!code || (error.detail ?? error.code) === code, `expected ${code}; received ${error.detail ?? error.code}`); return error; }
  throw Error('expected rejection');
}
function findings(text) { return scan(text).map(f => ({entityType: f.entityType, matchedText: f.matchedText,
  range: {unit: 'utf8_bytes', ...f.byteRange}, detectorName: f.detectorName})); }
function review(owner, text = '🦀 Email alice@example.test') {
  return owner.prepareReview([{text, scannerFindings: findings(text), userSelections: []}], randomId());
}
async function make(CoreWorkspace = Workspace) {
  const vault = new FogVault(options); owners.add(vault);
  const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name);
  await vault.create(name, password);
  const recordId = randomId(), namespace = randomId();
  const owner = await FogVaultWorkspace.create({Workspace: CoreWorkspace, vault, recordId, namespace});
  return {vault, owner, name, recordId, namespace};
}
function receiptBarrier(vault) {
  let entered, release, first = true;
  const arrived = new Promise(resolve => { entered = resolve; });
  const gate = new Promise(resolve => { release = resolve; });
  const proxy = new Proxy(vault, {get(target, property) {
    if (property === 'receipt') return async () => {
      if (first) { first = false; entered(); await gate; }
      return target.receipt();
    };
    const value = Reflect.get(target, property, target);
    return typeof value === 'function' ? value.bind(target) : value;
  }});
  return {vault: proxy, arrived, release: () => release()};
}
async function record(id, run) {
  const started = performance.now();
  try { await run(); cases.push({id, status: 'pass', executed: true, duration_ms: performance.now() - started}); }
  catch (error) { cases.push({id, status: 'fail', executed: true, code: error.code || error.name, message: error.message}); throw error; }
}

window.coreFogVaultDone = (async () => {
  let failure;
  try {
    await init();
    await record('restoration_policy_reopen', async () => {
      const f = await make();
      const text = 'Orchid Delta or Orchid Delta';
      const input = {text, scannerFindings: [], userSelections: [{entityType:'CUSTOM',matchedText:'Orchid Delta',range:{unit:'utf8_bytes',start:0,end:12}}]};
      const prepare = () => f.owner.prepareRestoreOnlyReview([input], randomId());
      const discarded = prepare();
      discarded.discard();
      require(!f.owner.recall(text).findings.length,'discard leaked');
      const saved = await f.owner.commit(prepare(), {approved:true});
      const preview = saved.previews[0].text;
      require(/^\[\[CUSTOM_\w+\]\] or Orchid Delta$/.test(preview),'wrong occurrence');
      await f.owner.lock(); await f.vault.unlock(password);
      const reopened = await FogVaultWorkspace.open({Workspace,vault:f.vault,recordId:f.recordId,expectedHead:saved.head});
      require(reopened.restore(preview)===text,'restore failed');
      require(reopened.recall(text).findings.length === 0, 'manual selection became a match');
      require(!reopened.review({text, scannerFindings:[], userSelections:[]}).candidates.length, 'review recalled selection');
      const empty = reopened.prepareReview([{text, scannerFindings:[], userSelections:[]}],randomId());
      require(empty.preview().text === text, 'future review changed output');
      empty.discard();
      const logicalId = randomId(), surface = 'synthetic-exact';
      const marker = preview.split(' ')[0];
      const pending = reopened.prepareConversationSend([{input:{text:marker, scannerFindings:[], userSelections:[]},
        conversation:{id:logicalId,surface,siteId:null,siteIdByteBudget:64}}], {id:randomId(), occurredAtMs:1});
      const [intent] = pending.sendIntents();
      await reopened.commit(pending,{approved:true});
      await rejected(() => reopened.restoreReportInConversation(marker,logicalId), 'conversation_pending');
      await reopened.commit(reopened.prepareObservedSend(intent,logicalId,surface,'thread-a',{id:randomId(),occurredAtMs:2}),{approved:true});
      require(reopened.restoreInConversation(marker,logicalId)==='Orchid Delta','issued marker failed');
      const values = ['16','May','Jóse Álvarez','16 Garden Road'];
      const batch = values.map((value,i)=>({text:value, findings:[{entityType:i===3?'ADDRESS':'CUSTOM',matchedText:value,
        range:{unit:'utf8_bytes',start:0,end:new TextEncoder().encode(value).length}}]}));
      const approved = await reopened.commit(reopened.prepareRestoreOnlyBatch(batch,randomId()),{approved:true});
      await reopened.lock(); await f.vault.unlock(password);
      const again = await FogVaultWorkspace.open({Workspace,vault:f.vault,recordId:f.recordId,expectedHead:approved.head});
      require(again.restoreInConversation(marker,logicalId)==='Orchid Delta','lost grant on reopen');
      for(const [i,value] of values.entries()){
        require(again.restore(approved.previews[i].text)===value,'batch restoration');
        require(!again.recall(value).findings.length,'batch recall');
        require(!again.review({text:value,scannerFindings:[],userSelections:[]}).candidates.length,'batch review');
      }
      require(!again.recall('$16.22').findings.length,'numeric recall');
      const exact = again.prepareRestoreOnly(values[1],batch[1].findings,randomId());
      require(exact.preview().text===approved.previews[1].text,'exact reuse failed'); exact.discard();
      const rule = {text: values[1], scannerFindings: batch[1].findings, userSelections: []};
      require(again.review(rule).candidates[0].selected, 'independent rule was suppressed');
      require(!again.review({...rule, scannerFindings: []}).candidates.length, 'removed rule kept matching');
      require(again.restore(approved.previews[1].text) === values[1], 'removing rule broke restoration');
      const code = approved.previews[1].text.slice(-8, -2);
      await again.commit(again.prepareForget([code], randomId()), {approved: true});
      require(again.restoreReport(approved.previews[1].text).issues[0].kind === 'expired', 'retirement failed');
      require(again.review(rule).candidates[0].selected, 'forget removed rule');
      await again.close();
    });
    await record('create_approve_save_activate_lock_reopen_restore', async () => {
      const f = await make(), text = '🦀 Email alice@example.test', plan = review(f.owner, text);
      const preview = plan.preview().text;
      require(!preview.includes('alice@example.test'), 'preview leaked source');
      const saved = await f.owner.commit(plan, {approved: true});
      require(saved.recordRevision === 2n && saved.previews[0].text === preview, 'wrong confirmed result');
      const stream = f.owner.bufferedRestore();
      const locking = f.owner.lock();
      await rejected(() => plan.preview()); await rejected(() => stream.feed(new Uint8Array()), 'owner_closed');
      await locking;
      const other = new FogVault(options); owners.add(other); await other.open(f.name); await other.unlock(password);
      const reopened = await FogVaultWorkspace.open({Workspace, vault: other, recordId: f.recordId, expectedNamespace: f.namespace, expectedHead: saved.head});
      require(reopened.restore(preview) === text, 'reopened restoration mismatch');
      require(reopened.recall('ALICE@example.test').findings.length === 1, 'reopened recall mismatch');
      const raw = await other.read(f.recordId);
      require(raw.metadata.length === 88 && same(raw.metadata.subarray(24, 40), f.recordId), 'binding metadata mismatch');
      clearRecord(raw); await reopened.close();
    });
    await record('forget_persists_retirement_and_revokes_old_streams', async () => {
      const f = await make(), text = 'Email alice@example.test', logicalId = randomId(), surface = 'synthetic-expiry';
      const sent = f.owner.prepareConversationSend([{input: {text, scannerFindings: findings(text), userSelections: []},
        conversation: {id: logicalId, surface, siteId: null, siteIdByteBudget: 64}}], {id: randomId(), occurredAtMs: 1});
      const intents = sent.sendIntents(), saved = await f.owner.commit(sent, {approved: true});
      await f.owner.commit(f.owner.prepareObservedSend(intents[0], logicalId, surface, 'synthetic-expiry-chat',
        {id: randomId(), occurredAtMs: 2}), {approved: true});
      const marker = saved.previews[0].text.match(/\[\[EMAIL_[0-9A-HJKMNP-TV-Z]{6}\]\]/)[0];
      const code = marker.slice(2, -2).split('_').at(-1);
      const before = await f.vault.receipt();
      const discard = f.owner.prepareForget([code], randomId()); discard.discard();
      require(f.owner.restore(marker) === 'alice@example.test', 'discard applied retirement');
      const stream = f.owner.bufferedRestore(); stream.feed(new TextEncoder().encode(marker));
      const plan = f.owner.prepareForget([code], randomId());
      require(plan.snapshotFormat().candidateVersion === 4 && plan.previews().length === 0, 'wrong retirement plan');
      await rejected(() => f.owner.commit(plan, {approved: false}), 'approval_required');
      require(same(before.head_digest, (await f.vault.receipt()).head_digest) && f.owner.restore(marker) === 'alice@example.test',
        'unapproved retirement changed stored state');
      const forgotten = await f.owner.commit(plan, {approved: true});
      require(forgotten.previews.length === 0, 'retirement released a preview');
      await rejected(() => stream.finalize(), 'workspace_conflict'); stream.close();
      await rejected(() => f.owner.restore(marker), 'invalid_marker');
      await rejected(() => f.owner.commit(plan, {approved: true}), 'foreign_or_consumed_plan');
      await f.owner.lock(); await f.vault.unlock(password);
      const reopened = await FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId, expectedHead: forgotten.head});
      require(reopened.sendIntentStatus(intents[0]) === 'observed_sent', 'retirement invalidated conversation provenance');
      for (const report of [reopened.restoreReport(marker), reopened.restoreReportInConversation(marker, logicalId)]) {
        require(report.text === null && report.issues[0].kind === 'expired', 'encrypted reopen revived forgotten marker');
      }
      require(reopened.recall('alice@example.test').findings.length === 0, 'retired value still recalled');
      await rejected(() => reopened.prepareForget([code], randomId()), 'invalid_marker');
      const again = await reopened.commit(review(reopened, text), {approved: true});
      require(!again.previews[0].text.includes(marker) && reopened.restore(again.previews[0].text) === text,
        'retired code reused for a returning value');
      require(reopened.restoreReport(marker).issues[0].kind === 'expired', 'returning value revived old marker');
      await reopened.close();
    });
    await record('literal_approval_and_foreign_plan_rejection_before_save', async () => {
      let preparations = 0;
      const observedWorkspace = {
        create(...args) {
          const core = Workspace.create(...args);
          return new Proxy(core, {get(target, property) {
            const value = Reflect.get(target, property, target);
            if (typeof value !== 'function') return value;
            return (...values) => {
              if (String(property).startsWith('prepare')) preparations++;
              return value.apply(target, values);
            };
          }});
        },
        openBundle: (...args) => Workspace.openBundle(...args),
      };
      const f = await make(observedWorkspace), second = await make(), plan = review(f.owner);
      require(preparations === 1, 'initial Core preparation missing');
      await rejected(() => review(f.owner), 'resource_limit');
      require(preparations === 1, 'quota rejection reached Core clone');
      const before = await f.vault.receipt();
      for (const approved of [false, 1, 'true', undefined]) await rejected(() => f.owner.commit(plan, {approved}), 'approval_required');
      await rejected(() => second.owner.commit(plan, {approved: true}), 'foreign_or_consumed_plan');
      require(same(before.head_digest, (await f.vault.receipt()).head_digest), 'rejected approval mutated storage');
      await rejected(() => review(f.owner), 'resource_limit');
      require(preparations === 1, 'rejected approval released live quota');
      plan.discard(); await rejected(() => plan.preview(), 'foreign_or_consumed_plan');
      const replacement = review(f.owner);
      require(preparations === 2, 'discard did not release quota');
      await f.owner.commit(replacement, {approved: true});
      await rejected(() => f.owner.commit(replacement, {approved: true}), 'foreign_or_consumed_plan');
      const afterCommit = review(f.owner);
      require(preparations === 3, 'confirmed commit did not release quota');
      afterCommit.discard();
      // Chromium/Edge expose real CDP collection through this fixture only.
      // More than the unchanged raw Core32 limit proves collected wrappers do
      // not leave hidden candidates accumulated in Core's handle map.
      if (typeof window.__datafogCollectBrowserGarbage === 'function') {
        for (let index = 0; index < 35; index++) {
          let abandoned = review(f.owner);
          const weak = new WeakRef(abandoned); abandoned = null;
          await window.__datafogCollectBrowserGarbage();
          require(weak.deref() === undefined, 'test plan wrapper was retained');
        }
      }
      const activeAtLock = review(f.owner), preparedAtLock = preparations;
      const locking = f.owner.lock();
      await rejected(() => activeAtLock.preview(), 'owner_closed');
      await rejected(() => review(f.owner), 'owner_closed');
      require(preparations === preparedAtLock, 'closed owner reached Core clone');
      await locking; await f.owner.close(); await second.owner.close();
    });
    await record('occupied_creation_rejects_exact_duplicate_request_without_overwrite', async () => {
      const vault = new FogVault(options); owners.add(vault);
      const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name); await vault.create(name, password);
      const parameters = {Workspace, vault, recordId: randomId(), namespace: randomId(), operationId: randomId(), requestId: randomId()};
      const owner = await FogVaultWorkspace.create(parameters), before = await vault.read(parameters.recordId), receiptBefore = await vault.receipt();
      await rejected(() => FogVaultWorkspace.create(parameters), 'occupied_destination');
      const after = await vault.read(parameters.recordId);
      require(before.revision === after.revision && same(before.payload, after.payload) && same(before.metadata, after.metadata), 'occupied creation changed record');
      require(same(receiptBefore.head_digest, (await vault.receipt()).head_digest), 'occupied replay changed vault head');
      clearRecord(before); clearRecord(after); await owner.close();
    });
    await record('complete_head_cas_conflict_closes_stale_owner', async () => {
      const f = await make(), competing = new FogVault(options); owners.add(competing);
      await competing.open(f.name); await competing.unlock(password);
      const other = await FogVaultWorkspace.open({Workspace, vault: competing, recordId: f.recordId});
      const stale = review(f.owner, 'Email first@example.test');
      const winning = await other.commit(review(other, 'Email second@example.test'), {approved: true});
      await rejected(() => f.owner.commit(stale, {approved: true}), 'vault_conflict');
      require(f.owner.closed, 'conflict retained Core authority');
      await rejected(() => f.owner.restore(winning.previews[0].text), 'owner_closed');
      await f.owner.lock(); await other.close();
    });
    await record('authenticated_record_and_namespace_substitution_rejected', async () => {
      const f = await make(), raw = await f.vault.read(f.recordId), otherId = randomId();
      await f.vault.save(otherId, raw.metadata, raw.payload, {expectedRevision: 0n});
      await rejected(() => FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: otherId}), 'binding_mismatch');
      await rejected(() => FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId, expectedNamespace: randomId()}), 'binding_mismatch');
      clearRecord(raw); await f.owner.close();
    });
    await record('saved_core_commit_id_mismatch_rejected', async () => {
      const f = await make(), raw = await f.vault.read(f.recordId);
      raw.metadata[72] ^= 1;
      await f.vault.save(f.recordId, raw.metadata, raw.payload, {expectedRevision: raw.revision});
      await rejected(() => FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId}), 'binding_mismatch');
      clearRecord(raw); await f.owner.close();
    });
    await record('async_open_expectations_and_creation_request_ids_are_snapshotted', async () => {
      const f = await make(), savedHead = f.owner.head();
      await f.owner.lock(); await f.vault.unlock(password);
      const wrongNamespace = randomId(), wrongHead = {revision: savedHead.revision, commitId: Array.from(randomId())};
      const barrier = receiptBarrier(f.vault);
      const pending = FogVaultWorkspace.open({Workspace, vault: barrier.vault, recordId: f.recordId,
        expectedNamespace: wrongNamespace, expectedHead: wrongHead});
      const failed = rejected(() => pending, 'binding_mismatch');
      await barrier.arrived; wrongNamespace.set(f.namespace); wrongHead.commitId.splice(0, 16, ...savedHead.commitId);
      barrier.release(); await failed;
      const namespace = f.namespace.slice(), expected = {revision: savedHead.revision, commitId: [...savedHead.commitId]};
      const positive = receiptBarrier(f.vault);
      const opening = FogVaultWorkspace.open({Workspace, vault: positive.vault, recordId: f.recordId,
        expectedNamespace: namespace, expectedHead: expected});
      await positive.arrived; namespace.fill(0); expected.revision = '18446744073709551615'; expected.commitId.fill(0);
      positive.release(); const opened = await opening;
      require(same(opened.namespace(), f.namespace), 'caller mutation changed trusted open expectations');
      await opened.close();

      const raw = new FogVault(options); owners.add(raw);
      const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name); await raw.create(name, password);
      const requestId = randomId(), expectedRequest = requestId.slice(), creation = receiptBarrier(raw);
      const creating = FogVaultWorkspace.create({Workspace, vault: creation.vault, recordId: randomId(), namespace: randomId(), requestId});
      await creation.arrived; requestId.fill(0); creation.release(); const created = await creating;
      require(same((await raw.receipt()).request_id, expectedRequest), 'caller mutation changed creation request identity');
      await created.close();
    });
    await record('lost_save_reply_reconciles_without_handoff_or_old_approval', async () => {
      const NativeWorker = globalThis.Worker;
      let f, intercept = false;
      globalThis.Worker = class ReplyLossWorker extends NativeWorker {
        constructor(...args) {
          super(...args);
          this.addEventListener('message', event => {
            if (intercept && event.data?.ok && event.data?.result?.saved) {
              event.stopImmediatePropagation(); void f.owner.lock();
            }
          });
        }
      };
      try {
        f = await make(); const plan = review(f.owner), requestId = randomId();
        intercept = true;
        const failure = await rejected(() => f.owner.commit(plan, {approved: true, requestId}), 'outcome_unknown');
        require(same(failure.requestId, requestId) && f.owner.closed, 'uncertain outcome lost request/closed state');
        await rejected(() => plan.preview(), 'owner_closed');
        intercept = false; await f.vault.unlock(password);
        const reconciled = await f.vault.reconcileLatest(requestId);
        require(same(reconciled.receipt.request_id, requestId), 'wrong reconciliation request');
        const reopened = await FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId});
        require(reopened.recall('alice@example.test').findings.length === 1, 'committed target not reopened');
        await rejected(() => reopened.commit(plan, {approved: true}), 'foreign_or_consumed_plan');
        const fresh = review(reopened, 'Email alice@example.test');
        await reopened.commit(fresh, {approved: true}); await reopened.close();
      } finally { intercept = false; globalThis.Worker = NativeWorker; await f?.vault.close(); }
    });
    await record('late_confirmed_save_after_lock_never_activates', async () => {
      const raw = new FogVault(options); owners.add(raw);
      const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name); await raw.create(name, password);
      let intercept = false, submitted, release;
      const arrived = new Promise(resolve => { submitted = resolve; });
      const gate = new Promise(resolve => { release = resolve; });
      const transport = new Proxy(raw, {get(target, property) {
        if (property === 'save') return async (...args) => {
          const saved = await target.save(...args);
          if (intercept) { submitted(); await gate; }
          return saved;
        };
        const value = Reflect.get(target, property, target);
        return typeof value === 'function' ? value.bind(target) : value;
      }});
      const recordId = randomId(), owner = await FogVaultWorkspace.create({Workspace, vault: transport, recordId, namespace: randomId()});
      const plan = review(owner); intercept = true;
      const pending = owner.commit(plan, {approved: true});
      const failed = rejected(() => pending, 'owner_closed');
      await arrived; await owner.lock(); release(); await failed;
      require(owner.closed, 'late confirmation reopened owner');
      intercept = false; await raw.unlock(password);
      const reopened = await FogVaultWorkspace.open({Workspace, vault: raw, recordId});
      require(reopened.recall('alice@example.test').findings.length === 1, 'persisted late target missing');
      await reopened.close();
    });
    await record('pending_conversation_survives_reopen_and_requires_observed_send', async () => {
      const f = await make(), text = 'Email alice@example.test', logicalId = randomId(), surface = 'synthetic-no-network';
      const plan = f.owner.prepareConversationSend([{input: {text, scannerFindings: findings(text), userSelections: []},
        conversation: {id: logicalId, surface, siteId: null, siteIdByteBudget: 64}}], {id: randomId(), occurredAtMs: 1});
      const intents = plan.sendIntents(), saved = await f.owner.commit(plan, {approved: true});
      require(intents.length === 1, 'missing send intent');
      await rejected(() => f.owner.restoreInConversation(saved.previews[0].text, logicalId));
      await f.owner.lock(); await f.vault.unlock(password);
      const reopened = await FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId});
      require(reopened.sendIntentStatus(intents[0]) === 'pending', 'uncertain send changed during reopen');
      await rejected(() => reopened.restoreInConversation(saved.previews[0].text, logicalId));
      const observed = reopened.prepareObservedSend(intents[0], logicalId, surface, 'synthetic-confirmed-chat', {id: randomId(), occurredAtMs: 2});
      await reopened.commit(observed, {approved: true});
      require(reopened.restoreInConversation(saved.previews[0].text, logicalId) === text, 'confirmed scoped restore mismatch');
      await reopened.close();
    });
    await record('authenticated_bundle_recovery_preserves_aliases_and_refuses_occupied_destination', async () => {
      const f = await make(), text = 'Email alice@example.test';
      const saved = await f.owner.commit(review(f.owner, text), {approved: true});
      const source = await f.vault.read(f.recordId);
      const target = new FogVault(options); owners.add(target);
      const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name); await target.create(name, password);
      const recordId = randomId(), parameters = {Workspace, vault: target, recordId, bundle: source.payload,
        expectedNamespace: f.namespace, expectedHead: saved.head, operationId: randomId(), requestId: randomId(), approved: true};
      const before = await target.receipt();
      await rejected(() => FogVaultWorkspace.importAuthenticatedBundle({...parameters, approved: false}), 'approval_required');
      await rejected(() => FogVaultWorkspace.importAuthenticatedBundle({...parameters, expectedNamespace: randomId()}), 'binding_mismatch');
      require(same(before.head_digest, (await target.receipt()).head_digest), 'rejected source mutated destination');
      const imported = await FogVaultWorkspace.importAuthenticatedBundle(parameters);
      require(imported.restore(saved.previews[0].text) === text, 'recovery lost alias');
      require(imported.head().revision !== saved.head.revision, 'recovery did not create a fresh Core head');
      const installed = await target.read(recordId);
      const view = new DataView(installed.metadata.buffer, installed.metadata.byteOffset, installed.metadata.byteLength);
      require(view.getBigUint64(40, true).toString() === saved.head.revision && view.getBigUint64(64, true).toString() === imported.head().revision, 'recovery binding lost source/candidate heads');
      clearRecord(installed);
      await rejected(() => FogVaultWorkspace.importAuthenticatedBundle(parameters), 'occupied_destination');
      require(imported.restore(saved.previews[0].text) === text, 'occupied import damaged existing destination');
      clearRecord(source); await imported.close(); await f.owner.close();
    });
    await record('authenticated_import_rejects_unrelated_occupied_vault_without_mutation', async () => {
      const source = await make(), destination = await make(), recordId = randomId();
      const sourceRecord = await source.vault.read(source.recordId), before = await destination.vault.read(destination.recordId);
      const prior = await destination.vault.receipt();
      await rejected(() => FogVaultWorkspace.importAuthenticatedBundle({Workspace, vault: destination.vault, recordId,
        bundle: sourceRecord.payload, expectedNamespace: source.namespace, expectedHead: source.owner.head(), approved: true}), 'occupied_destination');
      const after = await destination.vault.read(destination.recordId);
      require(before.revision === after.revision && same(before.metadata, after.metadata) && same(before.payload, after.payload), 'recovery changed unrelated destination record');
      require(same(prior.head_digest, (await destination.vault.receipt()).head_digest), 'recovery advanced occupied vault');
      await rejected(() => destination.vault.read(recordId), 'NotFound');
      clearRecord(sourceRecord); clearRecord(before); clearRecord(after); await source.owner.close(); await destination.owner.close();
    });
    await record('whole_bundle_growth_samples_and_payload_admission', async () => {
      for (const count of [1, 100, 1000]) {
        const f = await make();
        const values = Array.from({length: count}, (_, index) => `synthetic${index}@example.test`);
        const text = values.join(' '), items = []; let offset = 0;
        for (const value of values) {
          items.push({entityType: 'EMAIL', matchedText: value, range: {unit: 'utf8_bytes', start: offset, end: offset + value.length}});
          offset += value.length + 1;
        }
        let started = performance.now();
        const plan = f.owner.prepareReview([{text, scannerFindings: items, userSelections: []}], randomId());
        const prepareMs = performance.now() - started;
        started = performance.now(); const saved = await f.owner.commit(plan, {approved: true}); const saveMs = performance.now() - started;
        const record = await f.vault.read(f.recordId), bundleBytes = record.payload.length; clearRecord(record);
        await f.owner.lock(); started = performance.now(); await f.vault.unlock(password); const unlockMs = performance.now() - started;
        started = performance.now(); const reopened = await FogVaultWorkspace.open({Workspace, vault: f.vault, recordId: f.recordId}); const reopenMs = performance.now() - started;
        started = performance.now(); require(reopened.restore(saved.previews[0].text) === text, 'growth restore mismatch'); const restoreMs = performance.now() - started;
        measurements.push({mappings: count, source_bytes: new TextEncoder().encode(text).length, bundle_bytes: bundleBytes,
          prepare_ms: prepareMs, confirmed_save_activate_ms: saveMs, password_unlock_ms: unlockMs,
          authenticated_open_ms: reopenMs, restore_ms: restoreMs,
          advisory_js_heap_bytes: performance.memory?.usedJSHeapSize ?? null});
        await reopened.close();
      }
      // Admission rejection is actual SDK behavior; it must never become a successful handoff.
      const limited = new FogVault({...options, limits: {...options.limits, payload: 1}}); owners.add(limited);
      const name = 'datafog-SYNTHETIC-joint-' + crypto.randomUUID(); names.push(name); await limited.create(name, password);
      await rejected(() => FogVaultWorkspace.create({Workspace, vault: limited, recordId: randomId(), namespace: randomId()}), 'invalid_record');
      require((await limited.receipt()).generation === 0n, 'admission rejection mutated vault'); await limited.close();
    });
  } catch (error) { failure = {code: error.code || error.name, message: error.message}; }
  finally {
    for (const owner of owners) await owner.close();
    for (const name of names) await new Promise((resolve, reject) => {
      const request = indexedDB.deleteDatabase(name); request.onsuccess = resolve; request.onerror = () => reject(request.error);
    });
  }
  return {schema: 'datafog-fogvault-browser-cases/v1', pass: !failure, executed: true, userAgent: navigator.userAgent, cases, measurements,
    measurement_scope: 'Single synthetic run; JS heap excludes Worker/WASM/allocator/foreign copies and is not a peak-memory or device qualification.', failure};
})();
