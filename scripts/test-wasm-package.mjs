import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const wasmPackage = path.join(root, "bindings", "wasm");
const fixturesDirectory = path.join(root, "fixtures");
const temporaryDirectory = mkdtempSync(
  path.join(os.tmpdir(), "datafog-wasm-package-"),
);
const requireFromWasmPackage = createRequire(
  path.join(wasmPackage, "package.json"),
);
const { chromium } = requireFromWasmPackage("playwright");

function run(command, arguments_, cwd) {
  execFileSync(command, arguments_, { cwd, stdio: "inherit" });
}

function contentType(file) {
  if (file.endsWith(".html")) return "text/html; charset=utf-8";
  if (file.endsWith(".js") || file.endsWith(".mjs")) {
    return "text/javascript; charset=utf-8";
  }
  if (file.endsWith(".json") || file.endsWith(".jsonl")) {
    return "application/json; charset=utf-8";
  }
  if (file.endsWith(".wasm")) return "application/wasm";
  return "application/octet-stream";
}

function startServer(directory) {
  const server = createServer((request, response) => {
    const pathname = new URL(request.url, "http://localhost").pathname;
    const file = path.resolve(directory, `.${pathname === "/" ? "/index.html" : pathname}`);

    if (!file.startsWith(`${directory}${path.sep}`)) {
      response.writeHead(403).end();
      return;
    }

    try {
      response.writeHead(200, { "content-type": contentType(file) });
      response.end(readFileSync(file));
    } catch {
      response.writeHead(404).end();
    }
  });

  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      resolve({ server, url: `http://127.0.0.1:${address.port}` });
    });
  });
}

function writeConsumerFiles() {
  writeFileSync(
    path.join(temporaryDirectory, "package.json"),
    JSON.stringify(
      {
        name: "datafog-wasm-consumer-test",
        private: true,
        type: "module",
      },
      null,
      2,
    ),
  );

  writeFileSync(path.join(temporaryDirectory, "index.html"), "<!doctype html><title>WASM test</title>\n");

  writeFileSync(
    path.join(temporaryDirectory, "type-smoke.ts"),
    `
import {
  init,
  workspaceContractVersion,
  type WorkspaceOperation,
  type WorkspaceCounts,
  type WorkspaceOperationRecord,
  scan,
  scanAndTransform,
  restore,
  transform,
  type EntityType,
  type Finding,
  type FindingInput,
  type MaskRevealConfig,
  type ScanAndTransformConfig,
  type TextRange,
  type TransformationConfig,
  type TransformResult,
  type RestoreResult,
} from "@datafog/wasm";

import {ModelSession, type ModelScanResult} from "@datafog/wasm/models";
async function modelTypes() {
  const session = await ModelSession.open({modelBaseUrl: "/models/", labels: {person: "PERSON"}});
  const nativeLabel: string = session.describe().labels.person;
  const result: ModelScanResult = await session.scan("John Smith", {entities: ["PERSON"]});
  transform("John Smith", result.findings, {default: {strategy: "redact"}});
  await session.scanModel("John Smith");
  await session.close();
}
// @ts-expect-error Models require an explicit asset URL.
ModelSession.open();
// @ts-expect-error Threshold is numeric.
ModelSession.open({modelBaseUrl: "/models/", threshold: "high"});
void modelTypes;
function operationTypes() {
  const context: WorkspaceOperation = {id: new Uint8Array(16), occurredAtMs: 0};
  const workspace = Workspace.createWithOperation(new Uint8Array(16), context);
  const counts: WorkspaceCounts = workspace.counts();
  const records: readonly WorkspaceOperationRecord[] = workspace.operations();
  workspace.prepareWithOperation("", [], context).discard();
  workspace.prepareBatchWithOperation([{text: "", findings: []}], context).discard();
  workspace.prepareRecoveryWithOperation(context).discard();
  workspace.prepareOutcome({kind: "blocked_input", issueCount: 1}, context).discard();
  // @ts-expect-error Raw content is forbidden in an outcome.
  workspace.prepareOutcome({kind: "blocked_input", issueCount: 1, text: "secret"}, context);
  // @ts-expect-error A host timestamp is required on the explicit operation call.
  workspace.prepareWithOperation("", [], {id: new Uint8Array(16)});
  return {counts, records};
}
void operationTypes;
const ready: Promise<void> = init();
const workspaceContractId: number = workspaceContractVersion();
void workspaceContractId;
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
const transformed: TransformResult = transform(
  "Email jane@example.com",
  findings,
  { default: { strategy: "redact" } },
);
const scannedAndTransformed: TransformResult = scanAndTransform(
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
const unchanged: RestoreResult = restore("ordinary text", { scope: "tenant" });

void ready;
void entityType;
void suppliedFinding;
void range;
void utf16Range;
void transformed;
void scannedAndTransformed;
void masked;
void unchanged;

import { discoverFields, scanStructured, transformStructured, scanAndTransformStructured, type StructuredScanResult, type StructuredTransformResult } from "@datafog/wasm";
const document = { first_name: "May", count: 1 };
const discovered = discoverFields(document, { mappings: { "/first_name": "PERSON" } });
const structured: StructuredScanResult = scanStructured(document);
const protectedDocument: StructuredTransformResult = transformStructured(document, structured.findings, maskConfig);
const protectedTogether: StructuredTransformResult = scanAndTransformStructured(document, { transform: maskConfig });
void discovered;
void protectedDocument;
void protectedTogether;

import { Workspace, DataFogError, type WorkspaceFinding, type WorkspaceInput, type WorkspacePreview, type WorkspaceRestoreReport } from "@datafog/wasm";
const workspaceErrorCodes: readonly import("@datafog/wasm").DataFogErrorCode[] = ["vault.closed", "vault.changed_elsewhere", "vault.full", "vault.unreadable", "scan.input_too_large", "review.overlapping_findings", "internal.invalid_request", "internal.unexpected"];
const workspaceErrorActions: readonly import("@datafog/wasm").DataFogErrorAction[] = ["reload", "retry", "edit_text", "report_issue", "none"];
function isWorkspacePolicyFailure(error: import("@datafog/wasm").DataFogError): boolean { return error.detail === "invalid_policy"; }
void workspaceErrorCodes; void workspaceErrorActions; void isWorkspacePolicyFailure;
const missingInputIndex: import("@datafog/wasm").DataFogError["inputIndex"] = null;
const missingFindingIndex: import("@datafog/wasm").DataFogError["findingIndex"] = null;
void missingInputIndex; void missingFindingIndex;
const workspace = Workspace.create(new Uint8Array(16), new Uint8Array(16));
const conversationDefinition = {id: new Uint8Array(16), surface: "synthetic_chat", siteId: null, siteIdByteBudget: 128};
const conversationPlan = workspace.prepareConversationSend([{input: {text: "Jane", scannerFindings: [], userSelections: []}, conversation: conversationDefinition}], {id: new Uint8Array(16), occurredAtMs: 0});
const sendIntent = conversationPlan.sendIntents()[0];
const sendStatus: "pending" | "observed_sent" | "definitely_not_sent" = workspace.sendIntentStatus(sendIntent);
workspace.prepareObservedSend(sendIntent, new Uint8Array(16), "synthetic_chat", "thread_a", {id: new Uint8Array(16), occurredAtMs: 0});
workspace.prepareDefinitelyNotSent(sendIntent, new Uint8Array(16), {id: new Uint8Array(16), occurredAtMs: 0});
const scopedReport: WorkspaceRestoreReport = workspace.restoreReportInConversation("text", new Uint8Array(16));
const scopedAtomic = workspace.bufferedRestoreInConversation(new Uint8Array(16));
const scopedProgressive = workspace.progressiveRestoreInConversation(new Uint8Array(16), "utf16");
const resolvedContext: Uint8Array = workspace.conversationForSite("synthetic_chat", "thread_a");
// @ts-expect-error Nullable site identity is required before first send.
workspace.prepareConversationSend([{input: {text: "x", scannerFindings: [], userSelections: []}, conversation: {id: new Uint8Array(16), surface: "synthetic_chat", siteIdByteBudget: 128}}], {id: new Uint8Array(16), occurredAtMs: 0});
// @ts-expect-error Observed send cannot accept replacement mappings or arbitrary text.
workspace.prepareObservedSend(sendIntent, new Uint8Array(16), "synthetic_chat", "thread_a", {id: new Uint8Array(16), occurredAtMs: 0}, "replacement");
void sendStatus; void scopedReport; void scopedAtomic; void scopedProgressive; void resolvedContext;
const nullableWorkspaceFinding: WorkspaceFinding = {entityType: "PERSON", matchedText: "Jane", range: {unit: "utf8_bytes", start: 0, end: 4}, confidence: null, detectorName: null, detectorVersion: null};
const reviewedNullable = workspace.review({text: "Jane", scannerFindings: [nullableWorkspaceFinding], userSelections: []});
workspace.prepare("Jane", reviewedNullable.candidates.map(candidate => candidate.finding), new Uint8Array(16));

const inputs: readonly WorkspaceInput[] = [{text: "Jane", findings: [{entityType: "PERSON", matchedText: "Jane", range: {unit: "utf8_bytes", start: 0, end: 4}}]}];
const pending = workspace.prepareBatch(inputs, new Uint8Array(16));
const previews: readonly WorkspacePreview[] = pending.previews();
const findingSource: "scanner" | "recall" | "user" = previews[0].transformations[0].source;
const needsReview: boolean = previews[0].transformations[0].needsReview;
const recalled = workspace.recall("Jane");
const completeRecall: true = recalled.complete;
const recallSource: "recall" = recalled.findings[0].finding.source;
workspace.prepare("Jane", recalled.findings.map(span => span.finding), new Uint8Array(16));
void completeRecall; void recallSource;
workspace.prepare("Jane", [{...inputs[0].findings[0], source: "user", needsReview: false}], new Uint8Array(16));
// @ts-expect-error Review source is a closed set.
workspace.prepare("Jane", [{...inputs[0].findings[0], source: "private"}], new Uint8Array(16));
void findingSource; void needsReview;
const currentPolicy = workspace.policy();
const snapshotVersion: 1 | 2 | 3 | 4 | 5 = currentPolicy.snapshotVersion;
const policyChange = workspace.preparePolicyChanges({rules: [], choices: [{entityType: "PERSON", value: "May", disposition: "not_sensitive"}]}, new Uint8Array(16));
const settingPreview = policyChange.policyPreview();
const previousChoice: "keep" | "not_sensitive" | null | undefined = settingPreview?.choices[0]?.before;
const currentFormat: 1 | 2 | 3 | 4 | 5 = policyChange.snapshotFormat().currentVersion;
// @ts-expect-error Choices use a closed disposition set.
workspace.preparePolicyChanges({rules: [], choices: [{entityType: "PERSON", value: "May", disposition: "notSensitive"}]}, new Uint8Array(16));
// @ts-expect-error Review flags cannot grant an exception through a settings edit.
workspace.preparePolicyChanges({rules: [], choices: [{entityType: "PERSON", value: "May", disposition: "not_sensitive", needsReview: false}]}, new Uint8Array(16));
void snapshotVersion; void previousChoice; void currentFormat;
const recovery = workspace.prepareRecovery(new Uint8Array(16));
const recoveredBytes: Uint8Array = recovery.exportCandidateBundle();
workspace.activateSaved(recovery, recovery.heads().expectedHead, recovery.heads().candidateHead);
const position: number | null | undefined = ({} as DataFogError).inputIndex;
// @ts-expect-error Batch findings must declare their coordinate system.
workspace.prepareBatch([{text: "Jane", findings: [{entityType: "PERSON", matchedText: "Jane", range: {start: 0, end: 4}}]}], new Uint8Array(16));
const atomicResponse = workspace.bufferedRestore();
const noFeedOutput: void = atomicResponse.feed(new Uint8Array([65]));
const atomicReport: WorkspaceRestoreReport = atomicResponse.finalize();
const liveResponse = workspace.progressiveRestore("utf16");
const liveChunk = liveResponse.feedUtf16(new Uint16Array([65]));
const deliveredBytes: number = liveChunk.delivered.bytes;
const completeResponse: boolean = liveResponse.finalize().complete;
const terminalCounts: number | undefined = ({} as DataFogError).delivered?.utf16;
const terminalIncomplete: false | undefined = ({} as DataFogError).complete;
// @ts-expect-error Progressive feed accepts bytes, not a coercible array/string.
liveResponse.feed([65]);
// @ts-expect-error Encoding is a closed set.
workspace.progressiveRestore("utf32");
// @ts-expect-error Atomic feeds never release text.
const unexpectedAtomicChunk: string = atomicResponse.feed(new Uint8Array());
void noFeedOutput; void atomicReport; void deliveredBytes; void completeResponse; void terminalCounts; void terminalIncomplete;
const report: WorkspaceRestoreReport = workspace.restoreReport("Jane");
const restoredText: string | null = report.text;
// @ts-expect-error Issue kinds are a closed set.
const unexpectedKind: "missing" = report.issues[0].kind;
void previews;
void position;
void restoredText;
void unexpectedKind;

`.trimStart(),
  );

  writeFileSync(
    path.join(temporaryDirectory, "tsconfig.json"),
    JSON.stringify(
      {
        compilerOptions: {
          module: "ESNext",
          moduleResolution: "Bundler",
          noEmit: true,
          strict: true,
          target: "ES2022",
        },
      },
      null,
      2,
    ),
  );
}

let tarball;
let server;
let browser;


// The package ships its own copy of Core's error catalog.
assert.equal(
  readFileSync(path.join(wasmPackage, "errors.json"), "utf8"),
  readFileSync(path.join(root, "crates", "core", "errors.json"), "utf8"),
  "wasm errors.json must match crates/core/errors.json",
);
assert.deepEqual(
  (await import(pathToFileURL(path.join(wasmPackage, "errors.js")).href)).default,
  JSON.parse(readFileSync(path.join(root, "crates", "core", "errors.json"), "utf8")),
  "wasm errors.js must match crates/core/errors.json",
);
try {
  run("npm", ["run", "build"], wasmPackage);

  const packed = JSON.parse(
    execFileSync("npm", ["pack", "--json"], {
      cwd: wasmPackage,
      encoding: "utf8",
    }),
  );
  tarball = path.join(wasmPackage, packed[0].filename);

  const packageJson = JSON.parse(
    readFileSync(path.join(wasmPackage, "package.json"), "utf8"),
  );

  writeConsumerFiles();

  run(
    "npm",
    [
      "install",
      "--ignore-scripts",
      tarball,
      `typescript@${packageJson.devDependencies.typescript}`,
    ],
    temporaryDirectory,
  );

  run(
    path.join(temporaryDirectory, "node_modules", ".bin", "tsc"),
    ["--project", "tsconfig.json"],
    temporaryDirectory,
  );

  for (const fixture of ["adjacent-entities.json", "email-context.jsonl", "development.jsonl", "final.jsonl", "structured.jsonl", "structured-transform.jsonl", "german.jsonl", "jwt.jsonl", "credential-overlaps.jsonl", "bearer-token.jsonl", "private-key.jsonl", "uuid.jsonl", "us-routing-number.jsonl", "npi.jsonl", "account-number.jsonl", "masked-account-number.jsonl", "street-address.jsonl", "api-key.jsonl", "credential-uri.jsonl"]) {
    writeFileSync(
      path.join(temporaryDirectory, fixture),
      readFileSync(path.join(fixturesDirectory, fixture)),
    );
  }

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
  const serverInfo = await startServer(temporaryDirectory);
  server = serverInfo.server;
  writeFileSync(path.join(temporaryDirectory,"workspace-backup-fields-conformance.mjs"),readFileSync(path.join(root,"scripts/workspace-backup-fields-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"workspace-backup-fields.json"),readFileSync(path.join(root,"fixtures/workspace/backup-current-fields.json")));
  for(const file of ["workspace-backup-field-bytes.mjs","workspace-backup-operation-fields-conformance.mjs"])writeFileSync(path.join(temporaryDirectory,file),readFileSync(path.join(root,"scripts",file)));
  writeFileSync(path.join(temporaryDirectory,"workspace-backup-operation-fields.json"),readFileSync(path.join(root,"fixtures/workspace/backup-operation-fields.json")));
  writeFileSync(path.join(temporaryDirectory,"workspace-streaming-conformance.mjs"),readFileSync(path.join(root,"scripts/workspace-streaming-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"workspace-conversation-conformance.mjs"),readFileSync(path.join(root,"scripts/workspace-conversation-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory,"workspace-streaming.json"),readFileSync(path.join(root,"fixtures/workspace/streaming-contract-v1.json")));
  writeFileSync(path.join(temporaryDirectory, "workspace-policy-conformance.mjs"), readFileSync(path.join(root, "scripts/workspace-policy-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "denylist-conformance.mjs"), readFileSync(path.join(root, "scripts/denylist-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "adjacent-entities-conformance.mjs"), readFileSync(path.join(root, "scripts/adjacent-entities-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "workspace-forget-conformance.mjs"), readFileSync(path.join(root, "scripts/workspace-forget-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "workspace-conformance.mjs"), readFileSync(path.join(root, "scripts/workspace-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "workspace-review-conformance.mjs"), readFileSync(path.join(root, "scripts/workspace-review-conformance.mjs")));
  writeFileSync(path.join(temporaryDirectory, "workspace-counters.json"), readFileSync(path.join(root, "fixtures/workspace/counters.json")));
  browser = await chromium.launch();
  const page = await browser.newPage();
  const modelRequests = [];
  page.on("request", request => {
    if (/onnxruntime|huggingface|model\.onnx|tokenizer\.json/.test(request.url())) modelRequests.push(request.url());
  });
  await page.goto(serverInfo.url);
  await page.evaluate(async () => {
    const {ModelSession} = await import("/node_modules/@datafog/wasm/models/index.js");
    if (typeof ModelSession.open !== "function") throw new Error("Model subpath is missing from the installed package");
  });

  await page.evaluate(async () => {
    const { DataFogError, init, workspaceContractVersion, restore, scan, scanAndTransform, transform, scanStructured, discoverFields, transformStructured, scanAndTransformStructured, restoreStructured } = await import(
      "/node_modules/@datafog/wasm/index.js"
    );

    function expectThrows(callback, name) {
      try {
        callback();
      } catch (error) {
        if (error instanceof Error && error.name === name) {
          return;
        }
        throw new Error(`Expected ${name}, received ${error}`);
      }
      throw new Error(`Expected ${name} to be thrown`);
    }

    expectThrows(() => scan("Email jane@example.com"), "Error");
    expectThrows(() => workspaceContractVersion(), "Error");
    await Promise.all([init(), init()]);
    if (workspaceContractVersion() !== 1) throw new Error("Installed WASM Workspace contract mismatch");
    const {BrowserModelContract} = await import("/node_modules/@datafog/wasm/dist/datafog_wasm.js");
    const contract = new BrowserModelContract(JSON.parse('{"company":"COMPANY","__proto__":"PERSON"}'));
    try {
      const descriptor = JSON.parse(contract.describe());
      if (descriptor.backend !== "gliner25_onnx_web" ||
          descriptor.labels.company !== "COMPANY" ||
          !Object.hasOwn(descriptor.labels, "__proto__") ||
          descriptor.labels.__proto__ !== "PERSON" ||
          descriptor.score_scale !== "gliner25_pair_sigmoid") {
        throw new Error("Browser descriptor does not match configured Core metadata");
      }
      descriptor.labels.company = "CHANGED";
      if (JSON.parse(contract.describe()).labels.company !== "COMPANY") throw new Error("Descriptor changed Core labels");
    } finally { contract.free(); }
    expectThrows(() => scan(123), "TypeError");
    const germanApi = await import("/node_modules/@datafog/wasm/index.js");
    const {verifyCoverageConflicts} = await import("/coverage-conformance.mjs");
    verifyCoverageConflicts(germanApi);
    const {verifyGerman} = await import("/german-conformance.mjs");
    const {verifyCredentialOverlaps} = await import("/credential-overlap-conformance.mjs");
    const {verifyJwt} = await import("/jwt-conformance.mjs");
    const {verifyBearerToken} = await import("/bearer-token-conformance.mjs");
    const germanRecords = (await fetch("/german.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const credentialOverlapRecords = (await fetch("/credential-overlaps.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const jwtRecords = (await fetch("/jwt.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const bearerRecords = (await fetch("/bearer-token.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const {verifyUsRoutingNumber} = await import("/us-routing-number-conformance.mjs");
    const us_routing_numberRecords = (await fetch("/us-routing-number.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const {verifyCredentialUri} = await import("/credential-uri-conformance.mjs");
    const credential_uriRecords = (await fetch("/credential-uri.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    verifyCredentialUri(germanApi,credential_uriRecords);
    verifyUsRoutingNumber(germanApi,us_routing_numberRecords);
    const {verifyNpi} = await import("/npi-conformance.mjs");
    const npiRecords = (await fetch("/npi.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    verifyNpi(germanApi,npiRecords);
    const streetContract = new BrowserModelContract({"street line":"STREET_ADDRESS", "address":"ADDRESS"});
    try {
      const text = "👋 Street address: 12 Willow Road, Anytown";
      const start = new TextEncoder().encode(text.slice(0,text.indexOf("12 Willow"))).length;
      const streetEnd = start + "12 Willow Road".length;
      const end = new TextEncoder().encode(text).length;
      if (!streetContract.needs_model(text, {entities:["STREET_ADDRESS"]})) throw new Error("street rule skipped configured model");
      const result = streetContract.complete(text, [
        {native_label:"street line",start,end:streetEnd,coordinate_unit:"utf8_byte"},
        {native_label:"address",start,end,coordinate_unit:"utf8_byte"},
      ], {});
      const index = result.findings.findIndex(f => f.entityType === "STREET_ADDRESS");
      if (index < 0 || result.evidence[index].sources.length !== 2 ||
          !result.findings.some(f => f.entityType === "ADDRESS" && f.matchedText === "12 Willow Road, Anytown")) throw new Error("street/full-address evidence changed");
    } finally { streetContract.free(); }
    const {verifyStreetAddress} = await import("/street-address-conformance.mjs");
    verifyStreetAddress(germanApi, (await fetch("/street-address.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse));
    const {verifyAccountNumber} = await import("/account-number-conformance.mjs");
    verifyAccountNumber(germanApi, (await fetch("/account-number.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse));
    verifyAccountNumber(germanApi, (await fetch("/masked-account-number.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse));
    const accountContract = new BrowserModelContract({"bank account":"ACCOUNT_NUMBER"});
    try {
      for (const [text, value, sources] of [
        ["👋 account number: 12345678", "12345678", 2],
        ["👋 12345678", "12345678", 1],
        ["👋 account ending in 1234", "1234", 2],
        ["👋 account number: XXXX1234", "XXXX1234", 2],
        ["👋 XXXX1234", "XXXX1234", 1],
      ]) {
        const config = {entities:["ACCOUNT_NUMBER"]};
        if (!accountContract.needs_model(text, config)) throw new Error("partial account rule skipped model");
        const start = new TextEncoder().encode(text.slice(0,text.indexOf(value))).length;
        const result = accountContract.complete(text, [{native_label:"bank account", start, end:start+value.length, coordinate_unit:"utf8_byte"}], config);
        if (result.findings.length !== 1 || result.findings[0].matchedText !== value) throw new Error("model account coverage lost");
        if (result.evidence[0].sources.length !== sources) throw new Error("account evidence lost");
      }
    } finally { accountContract.free(); }
    verifyGerman(germanApi,germanRecords);
    verifyCredentialOverlaps(germanApi,credentialOverlapRecords);
    verifyJwt(germanApi,jwtRecords);
    verifyBearerToken(germanApi,bearerRecords);
    const {verifyPrivateKey} = await import("/private-key-conformance.mjs");
    const {expandSyntheticFixture} = await import("/synthetic-fixtures.mjs");
    const {verifyApiKey} = await import("/api-key-conformance.mjs");
    const privateKeyRecords = (await fetch("/private-key.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);
    const apiKeyRecords = (await fetch("/api-key.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse).map(expandSyntheticFixture);
    verifyPrivateKey(germanApi,privateKeyRecords);
    verifyApiKey(germanApi,apiKeyRecords);
    const {verifyUuid} = await import("/uuid-conformance.mjs");
    const uuidRecords = (await fetch("/uuid.jsonl").then(r=>r.text())).trim().split("\n").map(JSON.parse);
    verifyUuid(germanApi,uuidRecords);
    const {verifyEmailContext} = await import("/email-context-conformance.mjs");
    verifyEmailContext(germanApi, (await fetch("/email-context.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse));
    for (const row of [...germanRecords,...jwtRecords,...bearerRecords,...privateKeyRecords,...apiKeyRecords].filter(r => r.sample)) {
      for (const strategy of [{strategy:"pseudonymize",key_ref:"german"},{strategy:"tokenize",token_ref:"german"}]) {
        let rejected = false;
        try { scanAndTransform(row.text,{scan:row.config,transform:{default:strategy,entities:[...new Set(row.entities.map(e => e.label))]}}); }
        catch (error) { rejected = error.detail === "unsupported_strategy"; }
        if (!rejected) throw new Error("Provider strategy accepted in WASM: " + row.id + " " + strategy.strategy);
      }
    }

    function legacyProjection(finding) {
      return {
        label: finding.entityType,
        text: finding.matchedText,
        start: finding.codepointRange.start,
        end: finding.codepointRange.end,
      };
    }

    function verifyContract(text, finding) {
      const bytes = new TextEncoder().encode(text);
      const matchedBytes = bytes.slice(finding.byteRange.start, finding.byteRange.end);
      const matchedText = new TextDecoder().decode(matchedBytes);
      if (matchedText !== finding.matchedText) {
        throw new Error("byte range does not select matched text");
      }

      const matchedCodepoints = Array.from(text)
        .slice(finding.codepointRange.start, finding.codepointRange.end)
        .join("");
      if (matchedCodepoints !== finding.matchedText) {
        throw new Error("code-point range does not select matched text");
      }
      if (
        text.slice(finding.utf16Range.start, finding.utf16Range.end) !==
        finding.matchedText
      ) {
        throw new Error("UTF-16 range does not select matched text");
      }
      if (finding.confidence !== undefined) {
        throw new Error("rule-based findings must omit confidence");
      }
      if (!finding.detectorName.startsWith("datafog-core/") || !finding.detectorVersion) {
        throw new Error("detector provenance is missing");
      }
    }

    for (const fixture of ["development.jsonl", "final.jsonl"]) {
      const source = await fetch(`/${fixture}`).then((response) => response.text());
      const records = source
        .split("\n")
        .filter(Boolean)
        .map((line) => JSON.parse(line));

      for (const record of records) {
        const findings = scan(record.text);
        if (
          JSON.stringify(findings.map(legacyProjection)) !==
          JSON.stringify(record.entities)
        ) {
          throw new Error(`${fixture}: ${record.id}`);
        }
        findings.forEach((finding) => verifyContract(record.text, finding));
      }
    }

const structuredRecords = (await fetch("/structured.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);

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

const structuredTransformRecords = (await fetch("/structured-transform.jsonl").then(r => r.text())).trim().split("\n").map(JSON.parse);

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
if (denseFindings.length !== 160) throw new Error("dense finding count");
for (const {path, finding} of denseFindings) verifyContract(pointerValue(denseData, path), finding);
for (const strategy of [{strategy:"redact"}, {strategy:"remove"}, {strategy:"mask",character:"🔒"}]) {
  const config = {default:strategy};
  const result = transformStructured(denseData, [...denseFindings].reverse(), config);
  if (JSON.stringify(result) !== JSON.stringify(scanAndTransformStructured(denseData, {transform:config}))) throw new Error("dense explicit mismatch");
  if (result.transformations.length !== 160) throw new Error("dense transformation count");
  for (const {path, transformation:t} of result.transformations) {
    const source = pointerValue(denseData, path);
    const output = pointerValue(result.data, path);
    const expectedSource = path === "/a" ? "may@example.test" : "other@example.test";
    if (source.slice(t.sourceUtf16Range.start,t.sourceUtf16Range.end) !== expectedSource) throw new Error("dense source range");
    if (Array.from(output).slice(t.outputCodepointRange.start,t.outputCodepointRange.end).join("") !== t.replacement) throw new Error("dense codepoint range");
    if (output.slice(t.outputUtf16Range.start,t.outputUtf16Range.end) !== t.replacement) throw new Error("dense UTF-16 range");
    if (new TextDecoder().decode(new TextEncoder().encode(output).subarray(t.outputByteRange.start,t.outputByteRange.end)) !== t.replacement) throw new Error("dense byte range");
  }
}

for (const strategy of [{strategy:"pseudonymize",key_ref:"names"},{strategy:"tokenize",token_ref:"names"}]) {
  let rejected=false;
  try { scanAndTransformStructured({first_name:"May"},{transform:{default:strategy}}); } catch(e) { rejected=e.detail === "unsupported_strategy"; }
  if (!rejected) throw new Error("structured provider operation accepted in WASM");
}
let restoreRejected = false;
try { restoreStructured({}, {scope:"test"}); } catch(e) { restoreRejected=e.detail === "unsupported_strategy"; }
if (!restoreRejected) throw new Error("structured restore accepted in WASM");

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

    const emojiFinding = scan("👋 jane@example.com")[0];
    if (
      JSON.stringify(emojiFinding.byteRange) !== JSON.stringify({ start: 5, end: 21 }) ||
      JSON.stringify(emojiFinding.codepointRange) !== JSON.stringify({ start: 2, end: 18 }) ||
      JSON.stringify(emojiFinding.utf16Range) !== JSON.stringify({ start: 3, end: 19 }) ||
      "👋 jane@example.com".slice(
        emojiFinding.utf16Range.start,
        emojiFinding.utf16Range.end,
      ) !== emojiFinding.matchedText
    ) {
      throw new Error("Unicode ranges do not use the documented coordinate systems");
    }
    const { utf16Range: _derivedRange, ...preSliceEightFinding } = emojiFinding;
    if (
      transform("👋 jane@example.com", [preSliceEightFinding], {
        default: { strategy: "redact" },
      }).text !== "👋 [EMAIL]"
    ) {
      throw new Error("UTF-16 output fields changed the accepted finding input shape");
    }
    if (
      JSON.stringify(scan("Email jane@example.com", { locale: "en-US" })) !==
      JSON.stringify(scan("Email jane@example.com"))
    ) {
      throw new Error("standalone scan configuration changed detector output");
    }

    const text = "👋 jane@example.com and jane@example.com";
    const findings = scan(text);
    const explicit = transform(text, findings, {
      default: { strategy: "redact" },
    });
    const convenient = scanAndTransform(text, {
      transform: { default: { strategy: "redact" } },
    });
    if (JSON.stringify(explicit) !== JSON.stringify(convenient)) {
      throw new Error("explicit and convenience transforms differ");
    }
    if (explicit.text !== "👋 [EMAIL] and [EMAIL]") {
      throw new Error(`unexpected transformed text: ${explicit.text}`);
    }
    if (
      explicit.transformations.length !== 2 ||
      explicit.transformations.some(
        (record) =>
          record.strategy !== "redact" ||
          record.replacement !== "[EMAIL]" ||
          text.slice(record.sourceUtf16Range.start, record.sourceUtf16Range.end) !==
            "jane@example.com" ||
          explicit.text.slice(record.outputUtf16Range.start, record.outputUtf16Range.end) !==
            record.replacement ||
          Array.from(explicit.text)
            .slice(record.outputCodepointRange.start, record.outputCodepointRange.end)
            .join("") !== record.replacement,
      )
    ) {
      throw new Error("transformation records do not select their replacements");
    }
    if (
      "finding" in explicit.transformations[0] ||
      "matchedText" in explicit.transformations[0]
    ) {
      throw new Error("transformation records must not echo original PII");
    }

    if (
      scanAndTransform("Email jane@example.com", {
        transform: { default: { strategy: "mask" } },
      }).text !==
      "Email ****************"
    ) {
      throw new Error("full masking did not replace every code point");
    }

    const partialMask = scanAndTransform("Email jane@example.com", {
      transform: {
        default: {
          strategy: "mask",
          character: "•",
          reveal: { direction: "last", count: 4 },
        },
      },
    });
    if (
      partialMask.text !== "Email ••••••••••••.com" ||
      partialMask.transformations[0].strategy !== "mask" ||
      partialMask.transformations[0].replacement !== "••••••••••••.com" ||
      JSON.stringify(partialMask.transformations[0].outputByteRange) !==
        JSON.stringify({ start: 6, end: 46 })
    ) {
      throw new Error("partial multibyte masking contract failed");
    }

    if (
      scanAndTransform("Email jane@example.com", {
        transform: {
          default: {
            strategy: "mask",
            reveal: { direction: "first", count: 99 },
          },
        },
      }).text !== "Email jane@example.co*"
    ) {
      throw new Error("oversized reveal count must leave one character masked");
    }

    const removed = scanAndTransform("Email jane@example.com today", {
      transform: { default: { strategy: "remove" } },
    });
    if (
      removed.text !== "Email  today" ||
      removed.transformations[0].strategy !== "remove" ||
      removed.transformations[0].replacement !== "" ||
      JSON.stringify(removed.transformations[0].outputCodepointRange) !==
        JSON.stringify({ start: 6, end: 6 })
    ) {
      throw new Error("exact removal contract failed");
    }

    for (const invalidConfig of [
      { strategy: "mask", character: "" },
      { strategy: "mask", character: "**" },
      { strategy: "mask", character: " " },
      { strategy: "mask", unexpected: true },
      { strategy: "remove", character: "*" },
      { strategy: "mask", reveal: { direction: "last", count: -1 } },
      { strategy: "mask", reveal: { direction: "middle", count: 4 } },
    ]) {
      expectThrows(
        () =>
          scanAndTransform("Email jane@example.com", {
            transform: { default: invalidConfig },
          }),
        "DataFogError",
      );
    }

    try {
      transform(
        text,
        [{ ...findings[0], confidence: 2 }],
        { default: { strategy: "redact" } },
      );
      throw new Error("invalid finding should fail");
    } catch (error) {
      if (
        !(error instanceof DataFogError) ||
        error.detail !== "invalid_finding" ||
        error.reason !== "invalid_confidence" ||
        error.path !== "/findings/0/confidence" ||
        error.findingIndex !== 0
      ) {
        throw error;
      }
    }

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
    if (
      selected.text !== "Email support@example.com or call **********0100" ||
      selected.transformations.length !== 1
    ) {
      throw new Error("selection, overrides, or allowlists failed");
    }

    try {
      scanAndTransform("Email jane@example.com", {
        transform: {
          default: { strategy: "pseudonymize", key_ref: "customers/email" },
        },
      });
      throw new Error("browser pseudonymization should be unsupported");
    } catch (error) {
      if (
        !(error instanceof DataFogError) ||
        error.detail !== "unsupported_strategy" ||
        error.path !== "/transform/default/key_ref"
      ) {
        throw error;
      }
    }

    try {
      scanAndTransform("Email jane@example.com", {
        transform: {
          default: { strategy: "tokenize", token_ref: "customers/default" },
        },
      });
      throw new Error("browser tokenization should be unsupported");
    } catch (error) {
      if (!(error instanceof DataFogError) || error.detail !== "unsupported_strategy") {
        throw error;
      }
    }
    try {
      restore("ordinary text", { scope: "tenant" });
      throw new Error("browser restoration should be unsupported");
    } catch (error) {
      if (!(error instanceof DataFogError) || error.detail !== "unsupported_strategy") {
        throw error;
      }
    }
    try {
      restore("DFTOKENv1(8):YQ.Yg.Yw", { scope: "tenant" });
      throw new Error("browser token restoration should be unsupported");
    } catch (error) {
      if (!(error instanceof DataFogError) || error.detail !== "unsupported_strategy") {
        throw error;
      }
    }

    try {
      transform(text, findings, {
        default: { strategy: "redact" },
        overides: {},
      });
      throw new Error("unknown configuration field should fail");
    } catch (error) {
      if (
        !(error instanceof DataFogError) ||
        error.detail !== "invalid_configuration" ||
        error.reason !== "unknown_field" ||
        error.path !== "/overides"
      ) {
        throw error;
      }
    }
  });

  await page.evaluate(async () => {
    const workspaceApi = await import("/node_modules/@datafog/wasm/index.js");
    const { verifyWorkspace, verifyWorkspaceOperations } = await import("/workspace-conformance.mjs");
    await verifyWorkspace(workspaceApi, await fetch("/workspace-counters.json").then(r => r.json()));
    await verifyWorkspaceOperations(workspaceApi);
    const {verifyWorkspaceForget} = await import("/workspace-forget-conformance.mjs");
    verifyWorkspaceForget(workspaceApi);
    const {verifyDenylist} = await import("/denylist-conformance.mjs");
    verifyDenylist(workspaceApi);
    const {verifyAdjacentEntities} = await import("/adjacent-entities-conformance.mjs");
    verifyAdjacentEntities(workspaceApi, await fetch("/adjacent-entities.json").then(r => r.json()));
    let coreFailure;
    try { workspaceApi.Workspace.openBundle(new Uint8Array()); }
    catch (error) { coreFailure = error; }
    if (!(coreFailure instanceof workspaceApi.DataFogError) || coreFailure.detail !== "invalid_snapshot" || coreFailure.inputIndex !== null || coreFailure.findingIndex !== null)
      throw new Error("Absent Core workspace indices retain explicit null in the installed error");

    const {verifyWorkspacePolicy} = await import("/workspace-policy-conformance.mjs");
    await verifyWorkspacePolicy(workspaceApi, await fetch("/workspace-counters.json").then(r => r.json()));
    const {verifyWorkspaceBackupFields}=await import("/workspace-backup-fields-conformance.mjs");
    await verifyWorkspaceBackupFields(workspaceApi,await fetch("/workspace-backup-fields.json").then(response=>response.json()));
    const {verifyWorkspaceBackupOperationFields}=await import("/workspace-backup-operation-fields-conformance.mjs");
    verifyWorkspaceBackupOperationFields(workspaceApi,await fetch("/workspace-backup-operation-fields.json").then(response=>response.json()));
    const {verifyWorkspaceStreaming}=await import("/workspace-streaming-conformance.mjs");
    await verifyWorkspaceStreaming(workspaceApi,await fetch("/workspace-streaming.json").then(r=>r.json()));
    const {verifyWorkspaceConversations}=await import("/workspace-conversation-conformance.mjs");
    await verifyWorkspaceConversations(workspaceApi);
    const { NativeWorkspace } = await import("/node_modules/@datafog/wasm/dist/datafog_wasm.js");
    const native = NativeWorkspace.create(new Uint8Array(16).fill(1), new Uint8Array(16).fill(2));
    try {
      const before = native.export_bundle();
      for (const edits of [
        {rules: [{entityType: "PRODUCT_CODE"}], choices: []},
        {rules: [], choices: [{entityType: "PERSON", value: "May"}]},
      ]) {
        let code;
        try { native.prepare_policy_changes(JSON.stringify(edits), new Uint8Array(16).fill(3)); }
        catch (error) { code = JSON.parse(String(error)).detail; }
        if (code !== "invalid_policy") throw new Error("Raw policy input requires an explicit action");
      }
      if (JSON.stringify(native.export_bundle()) !== JSON.stringify(before)) throw new Error("Malformed policy input changed workspace");
    } finally { native.close(); native.free(); }
  });
  console.log("Installed @datafog/wasm package matches fixtures, findings and workspace contracts.");
  if (modelRequests.length) throw new Error("Rule-only imports/scans loaded optional model assets: " + modelRequests.join(", "));

} finally {
  await browser?.close();
  await new Promise((resolve) => server?.close(resolve) ?? resolve());
  if (tarball) {
    rmSync(tarball, { force: true });
  }
  rmSync(temporaryDirectory, { recursive: true, force: true });
}
