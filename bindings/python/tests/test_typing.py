"""Check typing metadata and downstream code against the installed wheel."""

import ast
import importlib.metadata
import inspect
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import datafog_core

VALID = """
from typing import TYPE_CHECKING
from typing_extensions import assert_type
from datafog_core import (
    DataFogConfigurationError, DataFogFindingError, DataFogInternalError,
    DataFogKeyProviderError, TextRange, Finding, Transformation, TransformResult,
    Restoration, RestoreResult, FieldMapping, StructuredFinding,
    StructuredScanResult, StructuredTransformation, StructuredTransformResult,
    StructuredRestoration, StructuredRestoreResult, PrivacyManager,
    __version__, capabilities, scan, transform, scan_and_transform, discover_fields, scan_structured,
    transform_structured, scan_and_transform_structured,
)
if TYPE_CHECKING:
    from datafog_core import (
        _TransformationConfig, _JsonDocument, _TokenizeItem, _TokenizeResult,
        _RestoreItem, _RestoreResult, _ResolvedKey, _Capabilities,
        _ErrorCode, _ErrorAction,
    )

assert_type(__version__, str)
assert_type(capabilities(), _Capabilities)
assert_type(capabilities()["supported_entities"], list[str])
assert_type(capabilities()["locales"]["de"]["enabled_entities"], list[str])

config: _TransformationConfig = {
    "default": {"strategy": "mask", "character": "*", "reveal": {"direction": "last", "count": 4}},
    "entities": ["EMAIL"],
    "overrides": {
        "PHONE": {"strategy": "remove"},
        "PERSON": {"strategy": "pseudonymize", "key_ref": "names", "key_version": "1"},
    },
    "allow": {"exact": {"EMAIL": ["safe@example.com"]}, "regex": {"EMAIL": [{"pattern": "safe", "case_sensitive": False}]}},
}
findings = scan("jane@example.com", {"locale": "en-US", "detect_uuid": True, "format": "env", "entities": ["EMAIL"]})
assert_type(findings, list[Finding])
finding = findings[0]
assert_type(finding.entity_type, str)
assert_type(finding.matched_text, str)
assert_type(finding.byte_range, TextRange)
assert_type(finding.byte_range.start, int)
assert_type(finding.codepoint_range.end, int)
assert_type(finding.confidence, float | None)
assert_type(finding.detector_name, str)
assert_type(finding.detector_version, str | None)
manual = Finding("EMAIL", "jane@example.com", TextRange(0, 16), TextRange(0, 16), "custom", confidence=0.9)
assert_type(transform("jane@example.com", (manual,), config), TransformResult)
result = scan_and_transform("jane@example.com", {"scan": {"locale": "en-US"}, "transform": config})
assert_type(result.text, str)
assert_type(result.transformations, list[Transformation])
assert_type(result.transformations[0].source_byte_range, TextRange)
assert_type(result.transformations[0].output_codepoint_range, TextRange)
assert_type(result.transformations[0].resolved_key_version, str | None)
assert_type(result.transformations[0].resolved_token_version, str | None)
assert_type(scan("", None), list[Finding])
data: _JsonDocument = {"name": "Jane", "users": [None, True, 1, 1.5, {"email": "jane@example.com"}]}
assert_type(discover_fields(data, {"discover_person": False, "mappings": {"/name": "PERSON"}, "exclude": ["/users"]}), list[FieldMapping])
structured = scan_structured(data)
assert_type(structured, StructuredScanResult)
assert_type(structured.mappings, list[FieldMapping])
assert_type(structured.mappings[0].rule, str)
assert_type(structured.findings, list[StructuredFinding])
assert_type(structured.findings[0].finding, Finding)
assert_type(structured.findings[0].path, str)
located = StructuredFinding("/email", manual)
assert_type(transform_structured(data, [located], config), StructuredTransformResult)
structured_result = scan_and_transform_structured(data, {"transform": config})
assert_type(structured_result.data, _JsonDocument)
assert_type(structured_result.transformations, list[StructuredTransformation])
assert_type(structured_result.transformations[0].transformation, Transformation)

class KeyProvider:
    async def resolve_key(self, ref: str, version: str | None) -> _ResolvedKey:
        return {"key": bytes(range(32)), "resolved_version": version or "1"}

class AttributeKey:
    key: bytes = bytes(range(32))
    resolved_version: str = "1"

class AttributeKeyProvider:
    async def resolve_key(self, ref: str, version: str | None) -> AttributeKey:
        return AttributeKey()

class TokenProvider:
    async def tokenize_batch(self, scope: str, items: list[_TokenizeItem]) -> list[_TokenizeResult]:
        return [{"id": item["id"], "payload": b"token", "resolved_version": "1"} for item in items]
    async def restore_batch(self, scope: str, items: list[_RestoreItem]) -> list[_RestoreResult]:
        return [{"id": item["id"], "value": "restored"} for item in items]

PrivacyManager(AttributeKeyProvider())
async def use_manager() -> None:
    manager = PrivacyManager(provider=KeyProvider(), token_provider=TokenProvider())
    assert_type(await manager.transform("text", findings, config), TransformResult)
    assert_type(await manager.scan_and_transform("text", {"transform": config}), TransformResult)
    restored = await manager.restore("text", {"scope": "tenant"})
    assert_type(restored, RestoreResult)
    assert_type(restored.restorations, list[Restoration])
    assert_type(restored.restorations[0].token_ref, str)
    assert_type(restored.restorations[0].output_byte_range, TextRange)
    assert_type(await manager.transform_structured(data, structured.findings, config), StructuredTransformResult)
    assert_type(await manager.scan_and_transform_structured(data, {"transform": {"default": {"strategy": "tokenize", "token_ref": "names"}}}, {"scope": "tenant"}), StructuredTransformResult)
    restored_data = await manager.restore_structured(data, {"scope": "tenant"})
    assert_type(restored_data, StructuredRestoreResult)
    assert_type(restored_data.data, _JsonDocument)
    assert_type(restored_data.restorations, list[StructuredRestoration])
    assert_type(restored_data.restorations[0].restoration, Restoration)

for error in (DataFogConfigurationError(), DataFogFindingError(), DataFogInternalError(), DataFogKeyProviderError()):
    assert_type(error.code, _ErrorCode)
    assert_type(error.detail, str)
    assert_type(error.action, _ErrorAction)
    assert_type(error.reason, str | None)
    assert_type(error.path, str | None)
    assert_type(error.finding_index, int | None)
"""

VALID += """
from datafog_core import (
    Workspace, WorkspaceHead, WorkspaceFinding, WorkspaceInput,
    WorkspaceReviewInput, WorkspaceReviewCorrection, WorkspacePreparedChange,
    DataFogWorkspaceError,
)
workspace = Workspace.create(bytes(16), bytes(16))
assert_type(workspace.head(), WorkspaceHead)
assert_type(workspace.head().revision, int)
assert_type(workspace.head().commit_id, bytes)
assert_type(workspace.namespace(), bytes)
workspace_finding = WorkspaceFinding("PERSON", "Jane", TextRange(0, 4), source="user")
assert_type(WorkspaceFinding.from_finding(manual), WorkspaceFinding)
with workspace.prepare("Jane", [workspace_finding], bytes(16)) as pending:
    assert_type(pending, WorkspacePreparedChange)
    assert_type(pending.preview()["text"], str)
    assert_type(pending.previews()[0]["transformations"][0]["sourceUtf16Range"]["start"], int)
    assert_type(pending.export_candidate_bundle(), bytes)
    assert_type(pending.expected_head(), WorkspaceHead)
    assert_type(pending.candidate_head(), WorkspaceHead)
    workspace.activate_saved(pending, pending.expected_head(), pending.candidate_head())
assert_type(workspace.prepare_batch([WorkspaceInput("Jane", [workspace_finding])], bytes(16)), WorkspacePreparedChange)
review_input = WorkspaceReviewInput("Jane", scanner_findings=[workspace_finding])
reviewed = workspace.review(review_input)
assert_type(reviewed["head"]["revision"], int)
assert_type(reviewed["candidates"][0]["finding"]["matchedText"], str)
assert_type(reviewed["conflicts"][0]["findingIndex"], int)
correction = WorkspaceReviewCorrection(reviewed["candidates"][0]["key"], workspace_finding)
corrected = WorkspaceReviewInput("Jane", scanner_findings=[workspace_finding], corrections=[correction])
assert_type(workspace.prepare_review([corrected], bytes(16)), WorkspacePreparedChange)
assert_type(workspace.recall("Jane")["findings"][0]["utf16Range"]["end"], int)
assert_type(workspace.restore("text"), str)
assert_type(workspace.restore_report("text")["text"], str | None)
assert_type(workspace.export_bundle(), bytes)
assert_type(workspace.prepare_recovery(bytes(16)), WorkspacePreparedChange)
assert_type(workspace.prepare_policy_changes({"rules": [], "choices": [{"entityType": "PERSON", "value": "May", "disposition": "not_sensitive"}]}, bytes(16)), WorkspacePreparedChange)
assert_type(workspace.policy()["protectedTypes"], list[str])
workspace_error = DataFogWorkspaceError()
assert_type(workspace_error.input_index, int | None)
assert_type(workspace_error.review_conflicts[0]["findingIndex"], int)
assert_type(workspace_error.marker_issues[0]["byteRange"]["start"], int)
"""

VALID += """
from datafog_core import WorkspaceBufferedRestore, WorkspaceProgressiveRestore, DataFogWorkspaceStreamError
with workspace.buffered_restore() as buffered:
    assert_type(buffered, WorkspaceBufferedRestore)
    assert_type(buffered.feed(b"text"), None)
    assert_type(buffered.finalize()["text"], str | None)
    assert_type(buffered.reset(), None)
with workspace.progressive_restore("utf16") as progressive:
    assert_type(progressive, WorkspaceProgressiveRestore)
    assert_type(progressive.feed_utf16([65])["text"], str)
    assert_type(progressive.finalize()["delivered"]["restoredMarkers"], int)
    assert_type(progressive.finalize()["complete"], bool)
stream_error = DataFogWorkspaceStreamError()
assert_type(stream_error.delivered["bytes"], int)
assert_type(stream_error.marker_issues[0]["byteRange"]["start"], int)
"""

VALID += """
from typing import Literal
recorded = Workspace.create_with_operation(bytes(16), {"id": bytes(16), "occurredAtMs": 0})
assert_type(recorded, Workspace)
assert_type(recorded.operations()[0]["id"], list[int])
assert_type(recorded.operations()[0]["occurredAtMs"], int | None)
assert_type(recorded.operations()[0]["preparedInputs"], int)
assert_type(recorded.operations()[0]["transformedSpans"], int)
assert_type(recorded.operations_page(0, 2)["records"][0]["occurredAtMs"], int | None)
assert_type(recorded.operations_page(0, 2)["nextOffset"], int | None)
assert_type(recorded.operations_page(0, 2)["total"], int)
assert_type(recorded.operations_page(0, 2)["offset"], int)
assert_type(recorded.counts()["operations"], int)
assert_type(recorded.counts()["confirmedHandoffs"], int)
assert_type(recorded.history_coverage()["recordedHistoryOnly"], Literal[True])
assert_type(recorded.history_coverage()["preUpgradeHistory"], Literal["unknown", "not_applicable"])
assert_type(recorded.prepare_with_operation("Jane", [workspace_finding], {"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
assert_type(recorded.prepare_batch_with_operation([WorkspaceInput("Jane", [workspace_finding])], {"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
assert_type(recorded.prepare_recovery_with_operation({"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
assert_type(recorded.prepare_outcome({"kind": "blocked_input", "issueCount": 1}, {"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
"""

VALID += """
conversation_plan = recorded.prepare_conversation_send([{"input": review_input, "conversation": {"id": bytes(16), "surface": "synthetic_chat", "siteId": None, "siteIdByteBudget": 128}}], {"id": bytes(16), "occurredAtMs": 0})
intent = conversation_plan.send_intents()[0]
assert_type(intent["inputIndex"], int)
assert_type(recorded.conversation(bytes(16))["pendingIntents"], int)
assert_type(recorded.conversation_for_site("synthetic_chat", "thread"), bytes)
assert_type(recorded.send_intent_status(intent), Literal["pending", "observed_sent", "definitely_not_sent"])
assert_type(recorded.prepare_observed_send(intent, bytes(16), "synthetic_chat", "thread", {"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
assert_type(recorded.prepare_definitely_not_sent(intent, bytes(16), {"id": bytes(16), "occurredAtMs": 1}), WorkspacePreparedChange)
assert_type(recorded.restore_in_conversation("text", bytes(16)), str)
assert_type(recorded.restore_report_in_conversation("text", bytes(16))["text"], str | None)
assert_type(recorded.buffered_restore_in_conversation(bytes(16)), WorkspaceBufferedRestore)
assert_type(recorded.progressive_restore_in_conversation(bytes(16), "utf16"), WorkspaceProgressiveRestore)
"""

VALID += """
scan("Project Atlas", {"deny": [{"phrase": "Project Atlas", "case_sensitive": False, "boundary": "word"}]})
scan_structured({"note": "Atlas"}, {"deny": [{"phrase": "Atlas"}]})
"""

# Each marked line must produce a diagnostic; a missing stub or Any cannot satisfy this.
INVALID = """
from datafog_core import capabilities, scan, transform, scan_structured, PrivacyManager, TransformResult
capabilities(1)  # error
scan(123)  # error
scan("", {"deny": [{"boundary": "word"}]})  # error
scan("", {"deny": [{"phrase": "Atlas", "boundary": "regex"}]})  # error
scan("", {"deny": [{"phrase": "Atlas", "case_sensitive": "false"}]})  # error
scan("text", {"format": "yaml"})  # error
scan("text", {"locale": 123})  # error
scan("text", {"detect_uuid": "true"})  # error
scan("text", {"max_bytes": 100})  # error
scan("text", {"entities": "EMAIL"})  # error
scan_structured({"email": "jane@example.com"}, {"entities": ["EMAIL"]})  # error
scan("text")[0].entity_type = "OTHER"  # error
scan("text")[0].byte_range.start = 1  # error
transform("text", ["not a finding"], {"default": {"strategy": "redact"}})  # error
transform("text", [], {"default": {"strategy": "invalid"}})  # error
transform("text", [], {"default": {"strategy": "pseudonymize"}})  # error
transform("text", [], {"default": {"strategy": "mask", "reveal": {"direction": "middle", "count": 4}}})  # error
scan_structured({"name": "Jane"}, {"mappings": {"/name": "EMAIL"}})  # error
scan_structured("not a document")  # error
PrivacyManager(object())  # error
PrivacyManager().restore("text")  # error
PrivacyManager().restore("text", {"scope": 12})  # error
TransformResult()  # error
"""

INVALID += """
from datafog_core import Workspace, WorkspaceHead, WorkspaceFinding, WorkspacePreparedChange, WorkspaceReviewInput, TextRange
Workspace()  # error
WorkspacePreparedChange()  # error
Workspace.create("namespace", bytes(16))  # error
WorkspaceHead("1", bytes(16))  # error
WorkspaceHead(1, "commit")  # error
WorkspaceFinding("PERSON", "Jane", TextRange(0, 4), source="automatic")  # error
Workspace.create(bytes(16), bytes(16)).prepare("Jane", ["bad"], bytes(16))  # error
Workspace.create(bytes(16), bytes(16)).prepare_policy_changes({"rules": [{"entityType": "CUSTOM"}], "choices": []}, bytes(16))  # error
Workspace.create(bytes(16), bytes(16)).prepare_policy_changes({"rules": [], "choices": [{"entityType": "PERSON", "value": "May", "disposition": "notSensitive"}]}, bytes(16))  # error
Workspace.create(bytes(16), bytes(16)).head().revision = 3  # error
"""

INVALID += """
from datafog_core import WorkspaceBufferedRestore, WorkspaceProgressiveRestore
WorkspaceBufferedRestore()  # error
WorkspaceProgressiveRestore()  # error
Workspace.create(bytes(16), bytes(16)).buffered_restore("bytes")  # error
Workspace.create(bytes(16), bytes(16)).progressive_restore().feed("text")  # error
Workspace.create(bytes(16), bytes(16)).buffered_restore().feed_utf16([1.5])  # error
Workspace.create(bytes(16), bytes(16)).buffered_restore().feed_utf16(b"text")  # error
"""


INVALID += """
Workspace.create(bytes(16), bytes(16)).operations_page("0", 2)  # error
Workspace.create(bytes(16), bytes(16)).operations_page(0, 1.5)  # error
Workspace.create_with_operation(bytes(16), {"id": bytes(16)})  # error
Workspace.create_with_operation(bytes(16), {"id": "bad", "occurredAtMs": 1})  # error
Workspace.create_with_operation(bytes(16), {"id": bytes(16), "occurredAtMs": "1"})  # error
Workspace.create_with_operation(bytes(16), {"id": bytes(16), "occurredAtMs": 1, "text": "forbidden"})  # error
Workspace.create(bytes(16), bytes(16)).prepare_with_operation("", [], bytes(16))  # error
Workspace.create(bytes(16), bytes(16)).prepare_outcome({"kind": "sent", "issueCount": 0}, {"id": bytes(16), "occurredAtMs": 1})  # error
Workspace.create(bytes(16), bytes(16)).prepare_outcome({"kind": "user_cancelled", "issueCount": "0"}, {"id": bytes(16), "occurredAtMs": 1})  # error
Workspace.create(bytes(16), bytes(16)).prepare_outcome({"kind": "copy_confirmed", "issueCount": 0, "text": "forbidden"}, {"id": bytes(16), "occurredAtMs": 1})  # error
"""


INVALID += """
Workspace.create(bytes(16), bytes(16)).prepare_conversation_send([{"input": WorkspaceReviewInput("text"), "conversation": {"id": bytes(16), "surface": "synthetic_chat", "siteId": None, "siteIdByteBudget": "128"}}], {"id": bytes(16), "occurredAtMs": 0})  # error
Workspace.create(bytes(16), bytes(16)).send_intent_status({"preparationId": bytes(16), "inputIndex": "0"})  # error
Workspace.create(bytes(16), bytes(16)).buffered_restore_in_conversation(bytes(16), "bytes")  # error
"""


def verify_metadata() -> None:
    distribution = importlib.metadata.distribution("datafog-core")
    files = {str(path) for path in distribution.files or []}
    assert "datafog_core/py.typed" in files, files
    assert "datafog_core/__init__.pyi" in files, files
    stub = Path(distribution.locate_file("datafog_core/__init__.pyi"))
    tree = ast.parse(stub.read_text())
    declarations = {
        node.name: node
        for node in tree.body
        if isinstance(node, (ast.ClassDef, ast.FunctionDef))
        and not node.name.startswith("_")
    }
    native_module = importlib.import_module("datafog_core.datafog_core")
    # PyO3 includes module metadata and its private conformance probe in the
    # extension's generated __all__. The package exposes only reviewed API.
    native_exports = set(native_module.__all__)
    exports = set(datafog_core.__all__)
    assert native_exports - exports == {"__version__", "_panic_probe"}
    assert exports - native_exports == set()
    assert (
        datafog_core.__version__ == native_module.__version__ == distribution.version
    )
    version_declarations = [
        node for node in tree.body
        if isinstance(node, ast.AnnAssign)
        and isinstance(node.target, ast.Name)
        and node.target.id == "__version__"
    ]
    assert len(version_declarations) == 1
    assert ast.unparse(version_declarations[0].annotation) == "str"
    # The deprecated, non-panicking compatibility stub remains importable but
    # is intentionally absent from star imports and the native extension.
    assert "panic_probe" not in exports
    assert callable(datafog_core.panic_probe)
    expected_declarations = exports | {"panic_probe"}
    assert set(declarations) == expected_declarations, (
        set(declarations) - expected_declarations,
        expected_declarations - set(declarations),
    )
    for name, declaration in declarations.items():
        value = getattr(datafog_core, name)
        if isinstance(declaration, ast.ClassDef):
            # Every native read-only field needs a corresponding typed property.
            properties = {
                member.name
                for member in declaration.body
                if isinstance(member, ast.FunctionDef)
                and any(
                    isinstance(d, ast.Name) and d.id == "property"
                    for d in member.decorator_list
                )
            }
            native = {
                key
                for key, member in vars(value).items()
                if (
                    inspect.isgetsetdescriptor(member)
                    or inspect.ismemberdescriptor(member)
                )
                and not key.startswith("_")
            }
            assert properties == native, (name, properties, native)


def main() -> None:
    verify_metadata()
    with tempfile.TemporaryDirectory(prefix="datafog-typing-") as temporary:
        root = Path(temporary)
        (root / "valid.py").write_text(VALID)
        (root / "invalid.py").write_text(INVALID)
        (root / "pyrightconfig.json").write_text(
            json.dumps(
                {
                    "typeCheckingMode": "strict",
                    "pythonVersion": "3.10",
                    "reportPrivateUsage": False,
                }
            )
        )
        for checker in ("mypy", "pyright"):
            command = [sys.executable, "-m", checker]
            if checker == "mypy":
                command += [
                    "--strict",
                    "--python-version",
                    "3.10",
                    "--no-incremental",
                    "--show-column-numbers",
                ]
            else:
                command += ["--pythonpath", sys.executable, "--outputjson"]
            valid = subprocess.run(
                command + ["valid.py"],
                cwd=root,
                capture_output=True,
                text=True,
                check=False,
            )
            assert valid.returncode == 0, (
                f"{checker} valid usage failed:\n{valid.stdout}\n{valid.stderr}"
            )
            invalid = subprocess.run(
                command + ["invalid.py"],
                cwd=root,
                capture_output=True,
                text=True,
                check=False,
            )
            assert invalid.returncode == 1, (
                f"{checker} expected type errors:\n{invalid.stdout}\n{invalid.stderr}"
            )
            expected = {
                number
                for number, line in enumerate(INVALID.splitlines(), 1)
                if "# error" in line
            }
            if checker == "pyright":
                diagnostics = json.loads(invalid.stdout)["generalDiagnostics"]
                actual = {
                    item["range"]["start"]["line"] + 1
                    for item in diagnostics
                    if item["severity"] == "error"
                }
            else:
                actual = {
                    int(line.split(":")[1])
                    for line in invalid.stdout.splitlines()
                    if line.startswith("invalid.py:") and ": error:" in line
                }
            assert actual == expected, (
                f"{checker}: expected lines {expected}, got {actual}\n{invalid.stdout}"
            )
            print(f"{checker}: valid usage passes; all invalid cases rejected.")
    print("Installed typing metadata covers every runtime export and native property.")


if __name__ == "__main__":
    main()
