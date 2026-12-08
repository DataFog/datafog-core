"""Explicit installed-wheel lifecycle/failure qualification with actual local workers."""
from concurrent.futures import ThreadPoolExecutor
import faulthandler
import json
from pathlib import Path
import sys
import time

import psutil
from datafog_core import ModelSession, ModelCancellation, DataFogModelError, DataFogConfigurationError

config = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
limits = config["limits"]
wait_seconds = (limits["timeout_ms"] + limits["cleanup_timeout_ms"]) / 1000
prefix, suffix = "Ordinary words without private details. ", "John Smith lives at 123 Main Street."
long_text = prefix * ((limits["max_input_bytes"] - len(suffix)) // len(prefix)) + suffix


def open_worker():
    parent = psutil.Process()
    previous = {p.pid for p in parent.children()}
    session = ModelSession.open(config)
    workers = [p for p in parent.children() if p.pid not in previous]
    assert len(workers) == 1
    worker = workers[0]
    # Windows venv launchers run Python in a child; observe inference and cleanup
    # across the process tree rather than measuring the idle launcher's CPU.
    processes = [worker, *worker.children(recursive=True)]
    return session, worker, processes


def cpu_time(processes):
    total = 0.0
    for process in processes:
        times = process.cpu_times()
        total += times.user + times.system
    return total


def await_inference(processes, baseline, future):
    deadline = time.monotonic() + limits["timeout_ms"] / 1000
    while time.monotonic() < deadline:
        if future.done():
            future.result()
            raise AssertionError("fixture completed before active cancellation could be exercised")
        if cpu_time(processes) > baseline:
            return
        time.sleep(0.001)
    raise AssertionError("worker did not begin inference within its configured deadline")


def assert_stopped(processes, started):
    # Windows process termination is asynchronous. Verify the existing cleanup
    # deadline instead of requiring every descendant PID to disappear instantly.
    deadline = started + limits["cleanup_timeout_ms"] / 1000
    while True:
        remaining = [process for process in processes if process.is_running()]
        if time.monotonic() > deadline:
            raise AssertionError(f"cleanup deadline exceeded; remaining worker PIDs: {[p.pid for p in remaining]}")
        if not remaining:
            return
        time.sleep(0.001)


def reject(call, code):
    try:
        call()
    except (DataFogModelError, DataFogConfigurationError) as error:
        assert error.detail == code, (error.detail, code)
        assert config["bundle"] not in str(error) and "private@example.test" not in str(error)
    else:
        raise AssertionError(f"expected {code}; operation returned successful protection")


# Emit stacks if a worker exceeds its request and cleanup budgets on CI.
faulthandler.dump_traceback_later(wait_seconds, repeat=True)
with ThreadPoolExecutor(max_workers=1) as executor:
    print("Checking active cancellation and busy admission", flush=True)
    session, worker, processes = open_worker()
    try:
        reject(lambda: session.scan_model("x" * (limits["max_input_bytes"] + 1)), "invalid_configuration")
        cancellation = ModelCancellation()
        baseline = cpu_time(processes)
        pending = executor.submit(session.scan_model, long_text, cancellation=cancellation)
        await_inference(processes, baseline, pending)
        reject(lambda: session.scan_model("private@example.test"), "model_busy")
        # Rule-only routing proceeds while inference holds the worker.
        routed = session.scan("private@example.test", {"entities": ["EMAIL"]})
        assert [f.matched_text for f in routed.findings] == ["private@example.test"]
        stopped_at = time.monotonic()
        cancellation.cancel()
        reject(lambda: pending.result(timeout=wait_seconds), "model_cancelled")
        assert_stopped(processes, stopped_at)
        reject(lambda: session.scan_model("private@example.test"), "model_session_failed")
        # Default routing needs the model too, so a failed session rejects it.
        reject(lambda: session.scan("Jane Doe"), "model_session_failed")
    finally:
        session.close()

    print("Checking abrupt worker death", flush=True)
    session, worker, processes = open_worker()
    try:
        stopped_at = time.monotonic()
        worker.kill()
        # Core, the process owner, performs the reap; psutil must not consume its exit status.
        reject(lambda: session.scan_model("private@example.test"), "model_inference_failed")
        assert_stopped(processes, stopped_at)
    finally:
        session.close()

    print("Checking close during active inference", flush=True)
    session, worker, processes = open_worker()
    baseline = cpu_time(processes)
    pending = executor.submit(session.scan_model, long_text)
    await_inference(processes, baseline, pending)
    stopped_at = time.monotonic()
    session.close()
    reject(lambda: pending.result(timeout=wait_seconds), "model_cancelled")
    assert_stopped(processes, stopped_at)
    session.close()

print("Checking model startup failures", flush=True)
if "gliner2" in config:
    # The Core test interpreter has the runner but no optional model dependencies.
    missing_runtime = dict(config, gliner2=dict(config["gliner2"], python=sys.executable))
    reject(lambda: ModelSession.open(missing_runtime), "model_load_failed")
    missing_python = str(Path(config["bundle"]) / "missing-python-executable")
    bad_interpreter = dict(config, gliner2=dict(config["gliner2"], python=missing_python))
    reject(lambda: ModelSession.open(bad_interpreter), "model_load_failed")

bad = dict(config, manifest_sha256="0" * 64)
reject(lambda: ModelSession.open(bad), "model_load_failed")
faulthandler.cancel_dump_traceback_later()
print("Actual worker active cancellation, busy admission, abrupt death, close interruption, oversize and sanitized atomic failures passed.")
