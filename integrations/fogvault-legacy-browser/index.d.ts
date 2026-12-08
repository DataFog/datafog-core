import type {Workspace,WorkspaceHead} from '@datafog/wasm';
import type {FogVaultWorkspace,WorkspaceVaultOptions} from '@datafog/core-fogvault-browser';
export type DataFogErrorCode = "scan.invalid_settings" | "scan.input_too_large" | "model.timeout" | "model.busy" | "model.unavailable" | "model.cancelled" | "review.overlapping_findings" | "placeholder.invalid" | "placeholder.unknown" | "placeholder.unsupported_version" | "token.expired" | "token.unavailable" | "key.unavailable" | "vault.closed" | "vault.changed_elsewhere" | "vault.busy" | "vault.full" | "vault.save_uncertain" | "vault.storage_failed" | "vault.wrong_credentials" | "vault.unsafe_storage" | "vault.unreadable" | "vault.unsupported_version" | "vault.cancelled" | "internal.invalid_request" | "internal.unexpected";
export type DataFogErrorAction = "retry" | "reload" | "change_settings" | "edit_text" | "update" | "report_issue" | "none";
/** Catalog error: `code` and `action` come from the shared catalog; `detail` names the specific failure. */
export class LegacyImportError extends Error {readonly code:DataFogErrorCode;readonly detail:string;readonly action:DataFogErrorAction;readonly requestId?:Uint8Array;readonly requiresReopen?:boolean;readonly cleanupFailed?:boolean;}
export interface LegacyOpenOptions {
 Workspace:typeof Workspace; archive:Uint8Array; credential:string; method?:'password'|'recovery';
 signal?:AbortSignal; expectedNamespace?:Uint8Array; expectedHead?:WorkspaceHead;
}
export class LegacyBackupImport {
 private constructor();
 static open(options:LegacyOpenOptions):Promise<LegacyBackupImport>;
 preview():{exportedAt:string;namespace:Uint8Array;head:WorkspaceHead;counts:ReturnType<Workspace['counts']>};
 /** Fresh unlocked destination exclusively owned by this operation. Exact literal approval required. */
 commit(options:Omit<WorkspaceVaultOptions,'Workspace'> & {operationId:Uint8Array;requestId:Uint8Array;approved:true}):Promise<FogVaultWorkspace>;
 /** Wipes the owned bundle; once publication starts also locks the destination. */
 close():Promise<void>;
}
