import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const nodePackage = path.join(root, "bindings", "node");
const fixturesDirectory = path.join(root, "fixtures");
const temporaryDirectory = mkdtempSync(
  path.join(os.tmpdir(), "datafog-node-package-"),
);

function npm(arguments_, options) {
  // Windows ships npm as a .cmd wrapper; invoke its CLI without a shell.
  if (process.platform === "win32") {
    return execFileSync(process.execPath, [
      path.join(path.dirname(process.execPath), "node_modules", "npm", "bin", "npm-cli.js"),
      ...arguments_,
    ], options);
  }
  return execFileSync("npm", arguments_, options);
}

function run(command, arguments_, cwd, timeout) {
  if (command === "npm") return npm(arguments_, { cwd, stdio: "inherit", timeout });
  return execFileSync(command, arguments_, { cwd, stdio: "inherit", timeout });
}

function fixtureRecords(name) {
  return readFileSync(path.join(fixturesDirectory, name), "utf8")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line));
}

function writeConsumerTest() {
  writeFileSync(
    path.join(temporaryDirectory, "test-installed.mjs"),
    `
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { verifyPrivateKey, verifyPrivateKeyProviders } from "./private-key-conformance.mjs";
import { expandSyntheticFixture } from "./synthetic-fixtures.mjs";
import { verifyApiKey, verifyApiKeyProviders } from "./api-key-conformance.mjs";
import { verifyEmailContext } from "./email-context-conformance.mjs";
import { verifyUuid, verifyUuidProviders } from "./uuid-conformance.mjs";
import { verifyCredentialUri, verifyCredentialUriProviders } from "./credential-uri-conformance.mjs";
import { verifyUsRoutingNumber, verifyUsRoutingNumberProviders } from "./us-routing-number-conformance.mjs";
import { verifyStreetAddress } from "./street-address-conformance.mjs";
import { verifyAccountNumber } from "./account-number-conformance.mjs";
import { verifyNpi, verifyNpiProviders } from "./npi-conformance.mjs";
import { verifyGerman, verifyGermanProviders } from "./german-conformance.mjs";
import { verifyCredentialOverlaps } from "./credential-overlap-conformance.mjs";
import { verifyCoverageConflicts, verifyCoverageProviderCalls } from "./coverage-conformance.mjs";
import { verifyJwt, verifyJwtProviders } from "./jwt-conformance.mjs";
import { verifyBearerToken, verifyBearerTokenProviders } from "./bearer-token-conformance.mjs";
import {verifyNativeWorkspace} from "./native-node-workspace-conformance.mjs";
import {verifyNativeOperations} from "./native-node-operations-conformance.mjs";
import {verifyNativeConversations} from "./native-node-conversation-conformance.mjs";
import {verifyWorkspaceBackupOperationFields} from "./workspace-backup-operation-fields-conformance.mjs";
import {verifyNodeWorkspaceHost} from "./node-workspace-host-conformance.mjs";
import {verifyNodeToolEnvelope} from "./node-tool-envelope-conformance.mjs";
import {verifyWorkspaceStreaming} from "./workspace-streaming-conformance.mjs";
import {verifyWorkspaceForget} from "./workspace-forget-conformance.mjs";
import {verifyAdjacentEntities} from "./adjacent-entities-conformance.mjs";
import {verifyDenylist} from "./denylist-conformance.mjs";
import * as germanApi from "@datafog/node";
const workspaceCounters = JSON.parse(readFileSync(path.join(process.argv[2],"workspace/counters.json"),"utf8"));
verifyDenylist(germanApi);
await verifyNativeWorkspace(germanApi,workspaceCounters);
verifyWorkspaceForget(germanApi);
verifyAdjacentEntities(germanApi, JSON.parse(readFileSync(path.join(process.argv[2],"adjacent-entities.json"),"utf8")));
await verifyNativeOperations(germanApi,[workspaceCounters.high,JSON.parse(readFileSync(path.join(process.argv[2],"workspace/policy-v2.json"),"utf8"))]);
verifyWorkspaceBackupOperationFields(germanApi,JSON.parse(readFileSync(path.join(process.argv[2],"workspace/backup-operation-fields.json"),"utf8")));
await verifyWorkspaceStreaming(germanApi, JSON.parse(readFileSync(path.join(process.argv[2],"workspace/streaming-contract-v1.json"),"utf8")));
const conversationProof=await verifyNativeConversations(germanApi);
console.log("Native Node conversation proof passed: "+JSON.stringify(conversationProof));
const hostProof=await verifyNodeWorkspaceHost();
console.log("Native Node host proof passed: "+JSON.stringify(hostProof));
console.log("Native Node tool envelope proof passed: "+JSON.stringify(await verifyNodeToolEnvelope()));
verifyCoverageConflicts(germanApi);
await verifyCoverageProviderCalls(germanApi);
import { DataFogError, PrivacyManager, scan, scanAndTransform, transform, scanStructured, discoverFields, transformStructured, scanAndTransformStructured } from "@datafog/node";

const engineConfig = {
  bundle: path.join(process.cwd(), "missing-engine-bundle"),
  manifest_sha256: "a".repeat(64),
  limits: {max_input_bytes:1000,max_response_bytes:10000,max_findings:10,timeout_ms:1000,cleanup_timeout_ms:1000},
};
for (const [engine, errorPath, reason] of [
  ["private-engine", "/engine", "invalid_value"],
  [true, "/engine", "invalid_type"],
  [null, "/engine", "invalid_type"],
  ["gliner2", "/gliner2", "missing_field"],
]) {
  await assert.rejects(germanApi.ModelSession.open({...engineConfig, engine}), error =>
    error.detail === "invalid_configuration" && error.path === errorPath &&
    error.reason === reason && !error.message.includes("private-engine"));
}


    const overlapText = "👋 José: 123-45-6789";
    const nativeSsn = scan(overlapText).find(finding => finding.entityType === "SSN");
    if (!nativeSsn) throw new Error("SSN overlap fixture was not detected");
    const semanticPerson = {...nativeSsn, entityType: "PERSON", detectorName: "semantic-person", confidence: 1};
    for (const findings of [[nativeSsn, semanticPerson], [semanticPerson, nativeSsn]]) {
      const protectedCopy = transform(overlapText, findings, {default: {strategy: "redact"}});
      if (protectedCopy.text !== "👋 José: [SSN]" || protectedCopy.transformations[0].entityType !== "SSN") {
        throw new Error("Native SSN lost equal-span PERSON precedence");
      }
      const allowedCopy = transform(overlapText, findings, {
        default: {strategy: "redact"}, allow: {exact: {SSN: [nativeSsn.matchedText]}}
      });
      if (allowedCopy.text !== "👋 José: [PERSON]") throw new Error("SSN allowlist suppressed PERSON protection");
    }

    const selectionText = "👋 jane@example.com SSN 123-45-6789";
    const selectedTextFindings = scan(selectionText, {entities: ["EMAIL"]});
    const expectedSelected = scan(selectionText).filter(item => item.entityType === "EMAIL");
    if (selectedTextFindings.length !== 1 || JSON.stringify(selectedTextFindings) !== JSON.stringify(expectedSelected)) {
      throw new Error("selected text detectors changed finding offsets or metadata");
    }
    const selectedCopy = scanAndTransform(selectionText, {
      scan: {entities: ["EMAIL"]}, transform: {default: {strategy: "redact"}}
    });
    if (!selectedCopy.text.includes("123-45-6789") || selectedCopy.text.includes("jane@example.com")) {
      throw new Error("selected scan and transform changed an unselected type");
    }
    for (const entities of [[], ["EMAIL", "EMAIL"], ["PERSON"], ["email"], [1], "EMAIL"]) {
      let rejected = false;
      try { scan(selectionText, {entities}); } catch (error) {
        rejected = error.detail === "invalid_configuration" && error.path.startsWith("/entities");
      }
      if (!rejected) throw new Error("invalid entity selection accepted");
    }
    const selectedUuid = "550e8400-e29b-41d4-a716-446655440000";
    if (scan(selectedUuid, {entities: ["UUID"]}).length !== 0 ||
        scan(selectedUuid, {entities: ["UUID"], detect_uuid: true}).length !== 1 ||
        scan(selectedUuid, {entities: ["EMAIL"], detect_uuid: true}).length !== 0) {
      throw new Error("entity selection changed UUID activation");
    }

const fixturesDirectory = process.argv[2];
const germanRecords = readFileSync(path.join(fixturesDirectory,"german.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const credentialOverlapRecords = readFileSync(path.join(fixturesDirectory,"credential-overlaps.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const jwtRecords = readFileSync(path.join(fixturesDirectory,"jwt.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const bearerRecords = readFileSync(path.join(fixturesDirectory,"bearer-token.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const us_routing_numberRecords = readFileSync(path.join(fixturesDirectory,"us-routing-number.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const credential_uriRecords = readFileSync(path.join(fixturesDirectory,"credential-uri.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
verifyCredentialUri(germanApi,credential_uriRecords);
verifyUsRoutingNumber(germanApi,us_routing_numberRecords);
const npiRecords = readFileSync(path.join(fixturesDirectory,"npi.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
verifyNpi(germanApi,npiRecords);
verifyAccountNumber(germanApi, readFileSync(path.join(fixturesDirectory,"account-number.jsonl"),"utf8").trim().split("\\n").map(JSON.parse));
verifyStreetAddress(germanApi, readFileSync(path.join(fixturesDirectory,"street-address.jsonl"),"utf8").trim().split("\\n").map(JSON.parse));


verifyAccountNumber(germanApi, readFileSync(path.join(fixturesDirectory,"masked-account-number.jsonl"),"utf8").trim().split("\\n").map(JSON.parse));
verifyGerman(germanApi,germanRecords);
verifyCredentialOverlaps(germanApi,credentialOverlapRecords);
verifyJwt(germanApi,jwtRecords);
verifyBearerToken(germanApi,bearerRecords);
const privateKeyRecords = readFileSync(path.join(fixturesDirectory,"private-key.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
const apiKeyRecords = readFileSync(path.join(fixturesDirectory,"api-key.jsonl"),"utf8").trim().split("\\n").map(JSON.parse).map(expandSyntheticFixture);
verifyPrivateKey(germanApi,privateKeyRecords);
verifyApiKey(germanApi,apiKeyRecords);
const uuidRecords = readFileSync(path.join(fixturesDirectory,"uuid.jsonl"),"utf8").trim().split("\\n").map(JSON.parse);
verifyUuid(germanApi,uuidRecords);
verifyEmailContext(germanApi, readFileSync(path.join(fixturesDirectory,"email-context.jsonl"),"utf8").trim().split("\\n").map(JSON.parse));

assert.throws(() => scan(123), TypeError);

function legacyProjection(finding) {
  return {
    label: finding.entityType,
    text: finding.matchedText,
    start: finding.codepointRange.start,
    end: finding.codepointRange.end,
  };
}

function verifyContract(text, finding) {
  const bytes = Buffer.from(text, "utf8");
  assert.equal(
    bytes.subarray(finding.byteRange.start, finding.byteRange.end).toString("utf8"),
    finding.matchedText,
  );
  assert.equal(
    Array.from(text)
      .slice(finding.codepointRange.start, finding.codepointRange.end)
      .join(""),
    finding.matchedText,
  );
  assert.equal(
    text.slice(finding.utf16Range.start, finding.utf16Range.end),
    finding.matchedText,
  );
  assert.equal(finding.confidence, undefined);
  assert.ok(finding.detectorName.startsWith("datafog-core/"));
  assert.ok(finding.detectorVersion);
}

for (const name of ["development.jsonl", "final.jsonl"]) {
  const records = readFileSync(path.join(fixturesDirectory, name), "utf8")
    .split("\\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line));

  for (const record of records) {
    const findings = scan(record.text);
    assert.deepEqual(
      findings.map(legacyProjection),
      record.entities,
      \`\${name}: \${record.id}\`,
    );
    findings.forEach((finding) => verifyContract(record.text, finding));
  }
}

const structuredRecords = readFileSync(path.join(fixturesDirectory, "structured.jsonl"), "utf8").trim().split("\\n").map(JSON.parse);

function pointerValue(data, pointer) {
  return pointer.slice(1).split("/").reduce((value, key) => value[key.replaceAll("~1", "/").replaceAll("~0", "~")], data);
}
for (const record of structuredRecords) {
  const result = scanStructured(record.data, record.config);
  const mappings = result.mappings.map(m => ({path:m.path, entity_type:m.entityType, source:m.source, rule:m.rule}));
  if (JSON.stringify(mappings) !== JSON.stringify(record.mappings)) throw new Error("structured mappings: " + record.id);
  if (JSON.stringify(discoverFields(record.data, record.config)) !== JSON.stringify(result.mappings)) throw new Error("discovery mismatch");
  const actual = result.findings.map(({path, finding}) => {
    verifyContract(pointerValue(record.data, path), finding);
    return {path, ...legacyProjection(finding)};
  });
  if (JSON.stringify(actual) !== JSON.stringify(record.findings)) throw new Error("structured findings: " + record.id);
}
const cycle = {}; cycle.self = cycle;
for (const input of [null, "secret-value", {n:NaN}, {n:Infinity}, {n:2 ** 53}, {n:1n}, {n:undefined}, {n:new Date()}, {n:new Map()}, {n:[,]}, cycle]) {
  let failed = false;
  try { scanStructured(input); } catch (error) {
    failed = error instanceof DataFogError && error.code === "scan.invalid_settings" && error.detail === "invalid_configuration" && error.action === "change_settings" && error.message === "The scan settings aren't valid." && error.path === "/data";
  }
  if (!failed) throw new Error("invalid structured input accepted");
}

const structuredTransformRecords = readFileSync(path.join(fixturesDirectory, "structured-transform.jsonl"), "utf8").trim().split("\\n").map(JSON.parse);

for (const record of structuredTransformRecords) {
  const result = scanAndTransformStructured(record.data, record.config);
  const explicit = transformStructured(record.data, scanStructured(record.data, record.config.scan).findings, record.config.transform);
  // Compare recursively without depending on object insertion order.
  const ordered = value => Array.isArray(value) ? value.map(ordered) : value && typeof value === "object" ? Object.fromEntries(Object.keys(value).sort().map(k => [k,ordered(value[k])])) : value;
  if (JSON.stringify(ordered(result.data)) !== JSON.stringify(ordered(record.expected_data))) throw new Error("structured transform: " + record.id);
  if (JSON.stringify(result) !== JSON.stringify(explicit)) throw new Error("structured explicit mismatch");
  for (const {path, transformation:t} of result.transformations) {
    const source = pointerValue(record.data, path);
    const output = pointerValue(result.data, path);
    if (output.slice(t.outputUtf16Range.start,t.outputUtf16Range.end) !== t.replacement) throw new Error("structured output range");
    if (!source.slice(t.sourceUtf16Range.start,t.sourceUtf16Range.end)) throw new Error("structured source range");
    if ("matchedText" in t) throw new Error("structured record echoes plaintext");
  }
}

const denseData = {a:"👋 may@example.test ".repeat(80), b:"中 é other@example.test ".repeat(80)};
const denseFindings = scanStructured(denseData).findings;
assert.equal(denseFindings.length, 160);
for (const {path, finding} of denseFindings) verifyContract(pointerValue(denseData, path), finding);
for (const strategy of [{strategy:"redact"}, {strategy:"remove"}, {strategy:"mask",character:"🔒"}]) {
  const config = {default:strategy};
  const result = transformStructured(denseData, [...denseFindings].reverse(), config);
  assert.deepEqual(result, scanAndTransformStructured(denseData, {transform:config}));
  assert.equal(result.transformations.length, 160);
  for (const {path, transformation:t} of result.transformations) {
    const source = pointerValue(denseData, path);
    const output = pointerValue(result.data, path);
    const expectedSource = path === "/a" ? "may@example.test" : "other@example.test";
    assert.equal(source.slice(t.sourceUtf16Range.start,t.sourceUtf16Range.end), expectedSource);
    assert.equal(Array.from(output).slice(t.outputCodepointRange.start,t.outputCodepointRange.end).join(""), t.replacement);
    assert.equal(output.slice(t.outputUtf16Range.start,t.outputUtf16Range.end), t.replacement);
    assert.equal(Buffer.from(output).subarray(t.outputByteRange.start,t.outputByteRange.end).toString(), t.replacement);
  }
}

const emojiFinding = scan("👋 jane@example.com")[0];
assert.deepEqual(emojiFinding.byteRange, { start: 5, end: 21 });
assert.deepEqual(emojiFinding.codepointRange, { start: 2, end: 18 });
assert.deepEqual(emojiFinding.utf16Range, { start: 3, end: 19 });
const { utf16Range: _derivedRange, ...preSliceEightFinding } = emojiFinding;
assert.equal(
  transform("👋 jane@example.com", [preSliceEightFinding], {
    default: { strategy: "redact" },
  }).text,
  "👋 [EMAIL]",
);
assert.deepEqual(
  scan("Email jane@example.com", { locale: "en-US" }),
  scan("Email jane@example.com"),
);

const transformText = "👋 jane@example.com and jane@example.com";
const explicit = transform(transformText, scan(transformText), {
  default: { strategy: "redact" },
});
const convenience = scanAndTransform(transformText, {
  transform: { default: { strategy: "redact" } },
});
assert.deepEqual(explicit, convenience);
assert.equal(explicit.text, "👋 [EMAIL] and [EMAIL]");
assert.equal(explicit.transformations.length, 2);
assert.equal(explicit.transformations[0].replacement, "[EMAIL]");
assert.deepEqual(explicit.transformations[0].outputByteRange, { start: 5, end: 12 });
assert.deepEqual(explicit.transformations[0].outputCodepointRange, { start: 2, end: 9 });
assert.deepEqual(explicit.transformations[0].sourceUtf16Range, { start: 3, end: 19 });
assert.deepEqual(explicit.transformations[0].outputUtf16Range, { start: 3, end: 10 });
for (const record of explicit.transformations) {
  assert.equal(
    transformText.slice(record.sourceUtf16Range.start, record.sourceUtf16Range.end),
    "jane@example.com",
  );
  assert.equal(
    explicit.text.slice(record.outputUtf16Range.start, record.outputUtf16Range.end),
    record.replacement,
  );
}
assert.equal("finding" in explicit.transformations[0], false);
assert.equal("matchedText" in explicit.transformations[0], false);
assert.equal(explicit.transformations[0].entityType, "EMAIL");
assert.equal(
  scanAndTransform("Email jane@example.com", {
    transform: { default: { strategy: "mask" } },
  }).text,
  "Email ****************",
);
const partialMask = scanAndTransform("Email jane@example.com", {
  transform: {
    default: {
      strategy: "mask",
      character: "•",
      reveal: { direction: "last", count: 4 },
    },
  },
});
assert.equal(partialMask.text, "Email ••••••••••••.com");
assert.equal(partialMask.transformations[0].strategy, "mask");
assert.equal(partialMask.transformations[0].replacement, "••••••••••••.com");
assert.deepEqual(partialMask.transformations[0].outputByteRange, { start: 6, end: 46 });

assert.equal(
  scanAndTransform("Email jane@example.com", {
    transform: {
      default: {
        strategy: "mask",
        reveal: { direction: "first", count: 99 },
      },
    },
  }).text,
  "Email jane@example.co*",
);

const removed = scanAndTransform("Email jane@example.com today", {
  transform: { default: { strategy: "remove" } },
});
assert.equal(removed.text, "Email  today");
assert.equal(removed.transformations[0].strategy, "remove");
assert.equal(removed.transformations[0].replacement, "");
assert.deepEqual(removed.transformations[0].outputCodepointRange, { start: 6, end: 6 });

for (const invalidConfig of [
  { strategy: "mask", character: "" },
  { strategy: "mask", character: "**" },
  { strategy: "mask", character: " " },
  { strategy: "mask", unexpected: true },
  { strategy: "remove", character: "*" },
  { strategy: "mask", reveal: { direction: "last", count: -1 } },
  { strategy: "mask", reveal: { direction: "middle", count: 4 } },
]) {
  assert.throws(
    () => scanAndTransform("Email jane@example.com", {
      transform: { default: invalidConfig },
    }),
    DataFogError,
  );
}
assert.throws(
  () => transform(
    transformText,
    [{ ...scan(transformText)[0], confidence: 2 }],
    { default: { strategy: "redact" } },
  ),
  (error) =>
    error instanceof DataFogError &&
    error.detail === "invalid_finding" &&
    error.reason === "invalid_confidence" &&
    error.path === "/findings/0/confidence" &&
    error.findingIndex === 0,
);

const selected = scanAndTransform(
  "Email support@example.com or call (212) 555-0100",
  {
    scan: { locale: "en-US" },
    transform: {
      default: { strategy: "redact" },
      entities: ["EMAIL", "PHONE"],
      overrides: {
        PHONE: {
          strategy: "mask",
          reveal: { direction: "last", count: 4 },
        },
      },
      allow: {
        exact: { EMAIL: ["support@example.com"] },
        regex: {},
      },
    },
  },
);
assert.equal(selected.text, "Email support@example.com or call **********0100");
assert.equal(selected.transformations.length, 1);

const pseudonymConfig = {
  default: {
    strategy: "pseudonymize",
    key_ref: "customers/email",
    key_version: "7",
  },
};
assert.throws(
  () => transform(transformText, scan(transformText), pseudonymConfig),
  (error) =>
    error instanceof DataFogError &&
    error.detail === "key_provider_required" &&
    error.path === "/default/key_ref",
);
const providerCalls = [];
const manager = new PrivacyManager({
  async resolveKey(request) {
    providerCalls.push(request);
    return { key: Uint8Array.from({ length: 32 }, (_, index) => index), resolvedVersion: "7" };
  },
});
const pseudonymized = await manager.scanAndTransform(
  "jane@example.com jane@example.com",
  { transform: pseudonymConfig },
);
const expectedToken = "lIdYiXR1nTA9XURAF5GmA62F/aknbUP3Q2B31wnZ2hA=";
assert.equal(pseudonymized.text, expectedToken + " " + expectedToken);
assert.deepEqual(providerCalls, [{ keyRef: "customers/email", keyVersion: "7" }]);
for (const record of pseudonymized.transformations) {
  assert.equal(record.replacement, expectedToken);
  assert.equal(record.keyRef, "customers/email");
  assert.equal(record.resolvedKeyVersion, "7");
  assert.equal("finding" in record, false);
  assert.equal("matchedText" in record, false);
}
await assert.rejects(
  new PrivacyManager({
    async resolveKey() {
      return { key: new Uint8Array(31), resolvedVersion: "7" };
    },
  }).scanAndTransform("Email jane@example.com", { transform: pseudonymConfig }),
  (error) =>
    error instanceof DataFogError &&
    error.detail === "invalid_key_material" &&
    error.path === "/transform/default/key_ref",
);


const structuredPseudonyms = await manager.scanAndTransformStructured({first_name:"May",last_name:"May"}, {transform:pseudonymConfig});
assert.equal(structuredPseudonyms.data.first_name, structuredPseudonyms.data.last_name);
assert.notEqual(structuredPseudonyms.data.first_name,"May");
assert.equal(providerCalls.length,2);
const invalidContextData = {first_name:"May"};
await assert.rejects(
  manager.transformStructured(invalidContextData, scanStructured(invalidContextData).findings, pseudonymConfig, {scope:""}),
  error => error instanceof DataFogError && error.detail === "invalid_configuration",
);
await assert.rejects(
  manager.scanAndTransformStructured(invalidContextData, {transform:pseudonymConfig}, {scope:""}),
  error => error instanceof DataFogError && error.detail === "invalid_configuration",
);
assert.equal(providerCalls.length,2, "invalid structured context must fail before resolving keys");
const mutableData = {first_name:"May"};
const mutableConfig = {transform:{default:{strategy:"pseudonymize",key_ref:"names"}}};
const snapshotManager = new PrivacyManager({async resolveKey() {
  mutableData.first_name="changed";
  mutableConfig.transform.default.strategy="remove";
  return {key: new Uint8Array(32),resolvedVersion:"v1"};
}});
const snapshotResult = await snapshotManager.scanAndTransformStructured(mutableData,mutableConfig);
assert.notEqual(snapshotResult.data.first_name,"");
assert.notEqual(snapshotResult.data.first_name,"changed");
assert.equal(snapshotResult.transformations[0].transformation.strategy,"pseudonymize");
const tokenRecords = new Map();
let tokenCounter = 0;
const tokenProvider = {
  async tokenizeBatch(scope, items) {
    return items.map((item) => {
      const payload = new TextEncoder().encode(String(++tokenCounter));
      tokenRecords.set(Buffer.from(payload).toString("hex"), {
        scope,
        tokenRef: item.tokenRef,
        version: "active-1",
        value: item.exactValue,
      });
      return { id: item.id, payload, resolvedVersion: "active-1" };
    });
  },
  async restoreBatch(scope, items) {
    return items.map((item) => {
      const record = tokenRecords.get(Buffer.from(item.payload).toString("hex"));
      if (!record || record.scope !== scope || record.tokenRef !== item.tokenRef || record.version !== item.resolvedVersion) {
        const error = new Error("denied");
        error.code = "token_access_denied";
        throw error;
      }
      return { id: item.id, value: record.value };
    });
  },
};
const tokenManager = new PrivacyManager({ tokenProvider });
const tokenContext = { scope: "tenant/α" };
const tokenized = await tokenManager.scanAndTransform(
  "👋 jane@example.com jane@example.com",
  { transform: { default: { strategy: "tokenize", token_ref: "customers/default" } } },
  tokenContext,
);
assert.notEqual(tokenized.transformations[0].replacement, tokenized.transformations[1].replacement);
assert.equal(tokenized.transformations[0].tokenRef, "customers/default");
assert.equal(tokenized.transformations[0].resolvedTokenVersion, "active-1");

await verifyCredentialUriProviders(credential_uriRecords, manager, tokenManager, tokenContext);
await verifyUsRoutingNumberProviders(us_routing_numberRecords, manager, tokenManager, tokenContext);
await verifyNpiProviders(npiRecords, manager, tokenManager, tokenContext);
await verifyGermanProviders(germanRecords, manager, tokenManager, tokenContext);
await verifyJwtProviders(jwtRecords, manager, tokenManager, tokenContext);
await verifyBearerTokenProviders(bearerRecords, manager, tokenManager, tokenContext);
await verifyPrivateKeyProviders(privateKeyRecords, manager, tokenManager, tokenContext);
await verifyApiKeyProviders(apiKeyRecords, manager, tokenManager, tokenContext);
await verifyUuidProviders(manager,tokenManager,tokenContext);

const structuredOriginal = {users:[{first_name:"👋 José"},{full_name:"May"}], count:2};
const structuredTokens = await tokenManager.scanAndTransformStructured(structuredOriginal, {transform:{default:{strategy:"tokenize",token_ref:"names"}}}, tokenContext);
const structuredRestored = await tokenManager.restoreStructured(structuredTokens.data, tokenContext);
assert.deepEqual(structuredRestored.data, structuredOriginal);
assert.equal(structuredRestored.restorations.length,2);
await assert.rejects(tokenManager.restoreStructured(structuredTokens.data,{scope:"wrong"}), e => e.detail === "token_access_denied");
const invalidStructured = scanStructured(structuredOriginal).findings;
invalidStructured[1].finding.byteRange.end = 999;
const callsBefore = tokenCounter;
await assert.rejects(tokenManager.transformStructured(structuredOriginal,invalidStructured,{default:{strategy:"tokenize",token_ref:"names"}},tokenContext), e => e.detail === "invalid_finding" && e.findingIndex === 1);
assert.equal(tokenCounter,callsBefore);
const restored = await tokenManager.restore(tokenized.text, tokenContext);
assert.equal(restored.text, "👋 jane@example.com jane@example.com");
assert.equal(restored.restorations.length, 2);
for (const record of restored.restorations) {
  assert.ok(
    tokenized.text
      .slice(record.sourceUtf16Range.start, record.sourceUtf16Range.end)
      .startsWith("DFTOKENv1("),
  );
  assert.equal(
    restored.text.slice(record.outputUtf16Range.start, record.outputUtf16Range.end),
    "jane@example.com",
  );
}
await assert.rejects(
  tokenManager.restore(tokenized.text, { scope: "tenant/b" }),
  (error) => error instanceof DataFogError && error.detail === "token_access_denied",
);
await assert.rejects(
  tokenManager.restore("DFTOKENv2(3):abc", tokenContext),
  (error) => error instanceof DataFogError && error.detail === "unsupported_token_version",
);

assert.throws(
  () => transform(transformText, scan(transformText), {
    default: { strategy: "redact" },
    overides: {},
  }),
  (error) =>
    error instanceof DataFogError &&
    error.reason === "unknown_field" &&
    error.path === "/overides",
);

const denseTokens = await tokenManager.scanAndTransformStructured(denseData, {transform:{default:{strategy:"tokenize",token_ref:"dense"}}}, tokenContext);
const denseRestored = await tokenManager.restoreStructured(denseTokens.data, tokenContext);
assert.deepEqual(denseRestored.data, denseData);
assert.equal(denseRestored.restorations.length, 160);
for (const {path, restoration:r} of denseRestored.restorations) {
  const source = pointerValue(denseTokens.data, path);
  const output = pointerValue(denseRestored.data, path);
  assert.ok(source.slice(r.sourceUtf16Range.start,r.sourceUtf16Range.end).startsWith("DFTOKENv1("));
  assert.equal(output.slice(r.outputUtf16Range.start,r.outputUtf16Range.end), path === "/a" ? "may@example.test" : "other@example.test");
}

console.log("Installed @datafog/node package matches fixtures and transform contracts.");
`.trimStart(),
  );

  writeFileSync(
    path.join(temporaryDirectory, "type-smoke.ts"),
    `
import {
  scan,
  scanAndTransform,
  transform,
  PrivacyManager,
  type EntityType,
  type Finding,
  type FindingInput,
  type MaskRevealConfig,
  type KeyProvider,
  type ScanAndTransformConfig,
  type TextRange,
  type TransformationConfig,
  type TransformResult,
} from "@datafog/node";

scan("Project Atlas", {deny: [{phrase: "Project Atlas", case_sensitive: false, boundary: "word"}]});
// @ts-expect-error A literal phrase is required.
scan("", {deny: [{boundary: "word"}]});
// @ts-expect-error Boundary modes are closed.
scan("", {deny: [{phrase: "Atlas", boundary: "regex"}]});
// @ts-expect-error Case sensitivity is boolean.
scan("", {deny: [{phrase: "Atlas", case_sensitive: "false"}]});
// @ts-expect-error Unsupported source format.
scan("", {format: "yaml"});
// @ts-expect-error Entity selection must be an array.
scan("", {entities: "EMAIL"});
const findings: Finding[] = scan("Email jane@example.com", {detect_uuid: true, format: "env", entities: ["EMAIL"]});
const suppliedFinding: FindingInput = findings[0];
const entityType: EntityType = findings[0]?.entityType ?? "CUSTOM_ENTITY";
const range: TextRange = findings[0]?.byteRange ?? { start: 0, end: 0 };
const utf16Range: TextRange = findings[0]?.utf16Range ?? { start: 0, end: 0 };
const explicit: TransformResult = transform(
  "Email jane@example.com",
  findings,
  { default: { strategy: "redact" } },
);
const convenience: TransformResult = scanAndTransform(
  "Email jane@example.com",
  { transform: { default: { strategy: "redact" } } },
);
const reveal: MaskRevealConfig = { direction: "last", count: 4 };
const maskConfig: TransformationConfig = {
  default: {
    strategy: "mask",
    character: "•",
    reveal,
  },
};
const combined: ScanAndTransformConfig = { transform: maskConfig };
const masked: TransformResult = scanAndTransform("Email jane@example.com", combined);
const provider: KeyProvider = {
  async resolveKey() {
    return { key: new Uint8Array(32), resolvedVersion: "1" };
  },
};
const pseudonymized: Promise<TransformResult> = new PrivacyManager(provider).transform(
  "Email jane@example.com",
  findings,
  { default: { strategy: "pseudonymize", key_ref: "customer/email" } },
);

void entityType;
void suppliedFinding;
void range;
void utf16Range;
void explicit;
void convenience;
void masked;
void pseudonymized;

import { discoverFields, scanStructured, transformStructured, scanAndTransformStructured, type StructuredScanResult, type StructuredTransformResult } from "@datafog/node";
import {Workspace, type WorkspaceFinding, type WorkspaceHead, type WorkspaceReviewResult, type WorkspacePolicy, type PreparedWorkspaceChange, workspaceByteRangeFromUtf16} from "@datafog/node";
const workspaceErrorCodes: readonly import("@datafog/node").DataFogErrorCode[] = ["vault.closed", "vault.changed_elsewhere", "vault.full", "vault.unreadable", "scan.input_too_large", "review.overlapping_findings", "internal.invalid_request", "internal.unexpected"];
const workspaceErrorActions: readonly import("@datafog/node").DataFogErrorAction[] = ["reload", "retry", "edit_text", "report_issue", "none"];
function isWorkspacePolicyFailure(error: import("@datafog/node").DataFogError): boolean { return error.detail === "invalid_policy"; }
void workspaceErrorCodes; void workspaceErrorActions; void isWorkspacePolicyFailure;
const missingInputIndex: import("@datafog/node").DataFogError["inputIndex"] = null;
const missingFindingIndex: import("@datafog/node").DataFogError["findingIndex"] = null;
void missingInputIndex; void missingFindingIndex;
const operation: import("@datafog/node").WorkspaceOperation={id:new Uint8Array(16),occurredAtMs:0};
const timed=Workspace.createWithOperation(new Uint8Array(16),operation);
const conversation: import("@datafog/node").WorkspaceConversation={id:new Uint8Array(16),surface:"synthetic",siteId:null,siteIdByteBudget:128};
const conversationPlan=timed.prepareConversationSend([{input:{text:"",scannerFindings:[],userSelections:[]},conversation}],operation);
const intent: import("@datafog/node").WorkspaceSendIntent=conversationPlan.sendIntents()[0];
const sendStatus: import("@datafog/node").WorkspaceSendStatus=timed.sendIntentStatus(intent);
const conversationState: import("@datafog/node").WorkspaceConversationState=timed.conversation(new Uint8Array(16));
const siteIdentity: Uint8Array=timed.conversationForSite("synthetic","chat");
timed.prepareObservedSend(intent,new Uint8Array(16),"synthetic","chat",operation).discard();
timed.prepareDefinitelyNotSent(intent,new Uint8Array(16),operation).discard();
const scopedText: string=timed.restoreInConversation("",new Uint8Array(16));
const scopedReport: import("@datafog/node").WorkspaceRestoreReport=timed.restoreReportInConversation("",new Uint8Array(16));
const scopedBuffered=timed.bufferedRestoreInConversation(new Uint8Array(16),"utf16");scopedBuffered.feedUtf16(new Uint16Array());scopedBuffered.finalize();scopedBuffered.close();
const scopedProgressive=timed.progressiveRestoreInConversation(new Uint8Array(16));scopedProgressive.feed(new Uint8Array());scopedProgressive.finalize();scopedProgressive.close();
const scopedIssue: import("@datafog/node").WorkspaceMarkerIssue["kind"]="not_issued_in_conversation";
const sendError: import("@datafog/node").DataFogErrorCode="internal.invalid_request";
const sendKind: import("@datafog/node").WorkspaceOperationRecord["kind"]="send_confirmed";
// @ts-expect-error First-chat null is explicit and required.
const missingBinding: import("@datafog/node").WorkspaceConversation={id:new Uint8Array(16),surface:"synthetic",siteIdByteBudget:128};
// @ts-expect-error A send intent is not a prepared-plan capability.
timed.activateSaved(intent,timed.head(),timed.head());
// @ts-expect-error Scoped streaming requires byte IDs.
timed.progressiveRestoreInConversation("site-id");
void sendStatus;void conversationState;void siteIdentity;void scopedText;void scopedReport;void scopedIssue;void sendError;void sendKind;void missingBinding;
const operationCounts: import("@datafog/node").WorkspaceCounts=timed.counts();
const coverage: import("@datafog/node").WorkspaceHistoryCoverage=timed.historyCoverage();
const operationPage: import("@datafog/node").WorkspaceOperationPage=timed.operationsPage(0,1000);
const operationRows: readonly import("@datafog/node").WorkspaceOperationRecord[]=timed.operations();
const nextPageOffset: number|null=operationPage.nextOffset;
timed.prepareWithOperation("",[],operation).discard();
timed.prepareBatchWithOperation([{text:"",findings:[]}],operation).discard();
timed.prepareRecoveryWithOperation(operation).discard();
timed.prepareOutcome({kind:"copy_confirmed",issueCount:0},operation).discard();
// @ts-expect-error operation timestamps are numeric host assertions, not strings.
const wrongOperation: import("@datafog/node").WorkspaceOperation={id:new Uint8Array(16),occurredAtMs:"0"};
// @ts-expect-error successful send is not an exposed operation outcome.
const wrongOutcome: import("@datafog/node").WorkspaceOutcome={kind:"send_confirmed",issueCount:0};
void operationCounts;void coverage;void operationRows;void nextPageOffset;void wrongOperation;void wrongOutcome;timed.close();
const workspace=Workspace.create(new Uint8Array(16),new Uint8Array(16));
const finding: WorkspaceFinding={entityType:"PERSON",matchedText:"Jane",range:workspaceByteRangeFromUtf16("Jane",0,4),source:"user",needsReview:true};
const review: WorkspaceReviewResult=workspace.review({text:"Jane",scannerFindings:[],userSelections:[finding]});
const policy: WorkspacePolicy=workspace.policy();
const plan: PreparedWorkspaceChange=workspace.prepareReview([{text:"Jane",scannerFindings:[finding],userSelections:[]}],new Uint8Array(16));
const head: WorkspaceHead=plan.heads().candidateHead;
const revision: string=head.revision;
plan.policyPreview();plan.snapshotFormat();plan.discard();
const buffered=workspace.bufferedRestore("utf16");buffered.feedUtf16(new Uint16Array());buffered.finalize();buffered.close();
const progressive=workspace.progressiveRestore();
const chunk: import("@datafog/node").WorkspaceRestoreChunk=progressive.feed(new Uint8Array());
const progress: import("@datafog/node").WorkspaceRestoreProgress=chunk.delivered;
// @ts-expect-error UTF16 units are not UTF8 bytes.
progressive.feed(new Uint16Array());
// @ts-expect-error strict buffering does not release chunks.
const impossibleChunk: import("@datafog/node").WorkspaceRestoreChunk=buffered.feed(new Uint8Array());
// @ts-expect-error raw stream capabilities are private.
import {NativeRestoreStream} from "@datafog/node";
void progress;void impossibleChunk;progressive.close();workspace.close();
// @ts-expect-error raw native plan handles are not public package declarations.
import {NativeWorkspace} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {prepareScanAndTransform} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {prepareStructuredScanAndTransform} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {requiredKeySelectors} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {requiredRestoreItems} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {requiredTokenizationItems} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {restoreWithResults} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredRequiredKeySelectors} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredRequiredRestoreItems} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredRequiredTokenizationItems} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredRestoreWithResults} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredScanAndTransform} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredTransform} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {structuredTransformWithProviderResults} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {transformWithProviderResults} from "@datafog/node";
// @ts-expect-error private transport helper has no root runtime export.
import {transformWithResolvedKeys} from "@datafog/node";
// @ts-expect-error revisions cannot use lossy JavaScript numbers.
const invalidHead: WorkspaceHead={revision:9007199254740993,commitId:[]};
void review;void policy;void revision;void invalidHead;

const document = { first_name: "May", count: 1 };
const discovered = discoverFields(document, { mappings: { "/first_name": "PERSON" } });
const structured: StructuredScanResult = scanStructured(document);
const protectedDocument: StructuredTransformResult = transformStructured(document, structured.findings, maskConfig);
const protectedTogether: StructuredTransformResult = scanAndTransformStructured(document, { transform: maskConfig });
void discovered;
void protectedDocument;
void protectedTogether;
const structuredManagerResult: Promise<StructuredTransformResult> = new PrivacyManager(provider).transformStructured(document, structured.findings, maskConfig);
void structuredManagerResult;

`.trimStart(),
  );

  writeFileSync(
    path.join(temporaryDirectory, "tsconfig.json"),
    JSON.stringify(
      {
        compilerOptions: {
          module: "NodeNext",
          moduleResolution: "NodeNext",
          noEmit: true,
          strict: true,
        },
      },
      null,
      2,
    ),
  );
}

let tarball;
let platformTarball;
const suppliedTarball = process.argv.indexOf("--tarball");
const suppliedPlatform = process.argv.indexOf("--platform-tarball");


// The package ships its own copy of Core's error catalog.
assert.equal(
  readFileSync(path.join(nodePackage, "errors.json"), "utf8"),
  readFileSync(path.join(root, "crates", "core", "errors.json"), "utf8"),
  "node errors.json must match crates/core/errors.json",
);
assert.deepEqual(
  (await import(pathToFileURL(path.join(nodePackage, "errors.js")).href)).default,
  JSON.parse(readFileSync(path.join(root, "crates", "core", "errors.json"), "utf8")),
  "node errors.js must match crates/core/errors.json",
);
try {
  if (!process.argv.includes("--prebuilt")) {
    run("npm", ["run", "build"], nodePackage);
  }
  const platformArgument = process.argv.indexOf("--platform-package");
  if (platformArgument !== -1) {
    const platformDirectory = path.resolve(nodePackage, process.argv[platformArgument + 1]);
    const packed = JSON.parse(npm(["pack", "--json"], {
      cwd: platformDirectory,
      encoding: "utf8",
    }));
    platformTarball = path.join(platformDirectory, packed[0].filename);
  }

  if (suppliedPlatform !== -1) platformTarball = path.resolve(process.argv[suppliedPlatform + 1]);
  if (suppliedTarball !== -1) {
    tarball = path.resolve(process.argv[suppliedTarball + 1]);
  } else {
    const packed = JSON.parse(
      npm(["pack", "--json"], {
        cwd: nodePackage,
        encoding: "utf8",
      }),
    );
    tarball = path.join(nodePackage, packed[0].filename);
  }

  const nodePackageJson = JSON.parse(
    readFileSync(path.join(nodePackage, "package.json"), "utf8"),
  );

  writeFileSync(
    path.join(temporaryDirectory, "package.json"),
    JSON.stringify(
      {
        name: "datafog-node-consumer-test",
        private: true,
        type: "module",
      },
      null,
      2,
    ),
  );

  writeFileSync(path.join(temporaryDirectory,"german-conformance.mjs"), readFileSync(path.join(root,"scripts/german-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"credential-overlap-conformance.mjs"), readFileSync(path.join(root,"scripts/credential-overlap-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"coverage-conformance.mjs"), readFileSync(path.join(root,"scripts/coverage-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"jwt-conformance.mjs"), readFileSync(path.join(root,"scripts/jwt-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"bearer-token-conformance.mjs"), readFileSync(path.join(root,"scripts/bearer-token-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"private-key-conformance.mjs"), readFileSync(path.join(root,"scripts/private-key-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"api-key-conformance.mjs"), readFileSync(path.join(root,"scripts/api-key-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"synthetic-fixtures.mjs"), readFileSync(path.join(root,"scripts/synthetic-fixtures.mjs")));
  writeFileSync(path.join(temporaryDirectory,"email-context-conformance.mjs"), readFileSync(path.join(root,"scripts/email-context-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"uuid-conformance.mjs"), readFileSync(path.join(root,"scripts/uuid-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"us-routing-number-conformance.mjs"), readFileSync(path.join(root,"scripts/us-routing-number-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"credential-uri-conformance.mjs"), readFileSync(path.join(root,"scripts/credential-uri-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"street-address-conformance.mjs"), readFileSync(path.join(root,"scripts/street-address-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"account-number-conformance.mjs"), readFileSync(path.join(root,"scripts/account-number-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"npi-conformance.mjs"), readFileSync(path.join(root,"scripts/npi-conformance.mjs")));
  for (const file of ["node-tool-envelope-conformance.mjs","native-node-conversation-conformance.mjs","workspace-conversation-conformance.mjs","workspace-backup-field-bytes.mjs","workspace-backup-operation-fields-conformance.mjs","native-node-operations-conformance.mjs","workspace-streaming-conformance.mjs","workspace-forget-conformance.mjs","adjacent-entities-conformance.mjs","denylist-conformance.mjs","workspace-conformance.mjs","workspace-review-conformance.mjs","native-node-workspace-conformance.mjs","native-node-workspace-worker.mjs","native-node-workspace-gc.mjs","node-workspace-host.mjs","node-workspace-host-worker.mjs","node-workspace-host-crash.mjs","node-workspace-host-conformance.mjs"]) {
    writeFileSync(path.join(temporaryDirectory,file),readFileSync(path.join(root,"scripts",file)));
  }
  writeConsumerTest();

  run(
    "npm",
    [
      "install",
      "--ignore-scripts",
      tarball,
      ...(platformTarball ? [platformTarball] : []),
      `typescript@${nodePackageJson.devDependencies.typescript}`,
    ],
    temporaryDirectory,
  );

  // Repeated natural exits exercise external-byte finalizers after worker cleanup.
  for (let iteration = 0; iteration < 10; iteration++) {
    console.log(`Installed Node consumer natural exit ${iteration + 1}/10`);
    run(
      process.execPath,
      ["test-installed.mjs", fixturesDirectory],
      temporaryDirectory,
      60_000,
    );
  }

  run(process.execPath,["--expose-gc","native-node-workspace-gc.mjs","node-workspace-host.mjs","node-workspace-host-worker.mjs","node-workspace-host-crash.mjs","node-workspace-host-conformance.mjs"],temporaryDirectory);


  run(
    process.execPath,
    [path.join(temporaryDirectory, "node_modules", "typescript", "bin", "tsc"), "--project", "tsconfig.json"],
    temporaryDirectory,
  );
} finally {
  if (tarball && suppliedTarball === -1) {
    rmSync(tarball, { force: true });
  }
  if (platformTarball && suppliedPlatform === -1) {
    rmSync(platformTarball, { force: true });
  }
  rmSync(temporaryDirectory, { recursive: true, force: true });
}
