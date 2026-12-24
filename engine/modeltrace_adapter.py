"""ModelTrace 离线适配，模型调用仍由宿主管理。"""
from __future__ import annotations

import hashlib
import json
import sys
from dataclasses import dataclass
from pathlib import Path
from types import ModuleType

ROOT = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parents[1]))
VENDOR = ROOT / "vendor/modeltrace"
sys.path.insert(0, str(VENDOR))

import fingerprint
import fingerprint_09a0ae5
import fingerprint_legacy
import v6_portable_09a0ae5
from gpt56_vnext.errors import AppError

SOURCE = json.loads((VENDOR / "SOURCE.json").read_text())
BANK_PATH = VENDOR / "data/unified_bank.json"
BANK = fingerprint.load_bank(BANK_PATH)
BANK_HASH = hashlib.sha256(BANK_PATH.read_bytes()).hexdigest()
ENGINE_VERSION = SOURCE["commit"][:7]
MAX_NUMBERS = 4096


@dataclass(frozen=True)
class Detector:
    engine: ModuleType
    bank: dict
    expected_counts: range


# 两份上游源码都用同名绝对导入。只在启动时绑定旧模块自己的依赖，
# 保持原文件逐字节一致，不切换全局 sys.modules 或运行中的评分器。
fingerprint_09a0ae5.vp = v6_portable_09a0ae5
CURRENT = Detector(fingerprint, BANK, range(308, 343))
DETECTORS = {(BANK_HASH, ENGINE_VERSION): CURRENT}
# 续测绑定创建任务时的候选库和评分器，不能用新库重算已有样本。
for version, engine, counts in (
    ("d4131b3", fingerprint_legacy, range(292, 333)),
    ("6cd4a8f", fingerprint_legacy, range(292, 333)),
    ("09a0ae5", fingerprint_09a0ae5, range(308, 343)),
):
    path = VENDOR / f"data/unified_bank-{version}.json"
    data = path.read_bytes()
    detector = Detector(engine, engine.load_bank(path), counts)
    # Earlier Windows builds could freeze the CRLF checkout's digest.
    for content in (data, data.replace(b"\n", b"\r\n")):
        DETECTORS[(hashlib.sha256(content).hexdigest(), version)] = detector


def catalog():
    return {"method": "modeltrace", "label": "ModelTrace", "id": "modeltrace-unified",
            "engine_version": ENGINE_VERSION, "version": ENGINE_VERSION,
            "hash": BANK_HASH, "models": [{"id": m["id"], "label": m["display_name"]} for m in BANK["models"]],
            "family_count": len({m["family"] for m in BANK["models"]}),
            "tiers": [{"id": "fixed", "count": 3}]}


def check_plan(plan):
    detector = DETECTORS.get((plan["hash"], plan["engine_version"]))
    if detector is None:
        raise AppError("baseline_changed")
    if plan["tier"] != "fixed" or plan["claimed_model"] != "unified":
        raise AppError("invalid_modeltrace_plan")
    jobs = plan["jobs"]
    if len(jobs) != 3 or len({j["job_id"] for j in jobs}) != 3:
        raise AppError("invalid_modeltrace_plan")
    for job in jobs:
        if type(job["expected_count"]) is not int or job["expected_count"] not in detector.expected_counts:
            raise AppError("invalid_modeltrace_plan")
        if not isinstance(job["prompt"], str) or not 1 <= len(job["prompt"].encode()) <= 4096:
            raise AppError("invalid_modeltrace_plan")
    return detector


def prepare(data):
    if data["tier"] != "fixed" or data["claimed_model"] != "unified":
        raise AppError("invalid_modeltrace_plan")
    if not isinstance(data["request_model"], str) or not 1 <= len(data["request_model"].strip()) <= 256:
        raise AppError("invalid_request_model")
    meta = catalog()
    # 随机题目只生成一次，重开进程和失败续测均复用已持久化的题目。
    return {k: v for k, v in {
        **meta, "tier": "fixed", "claimed_model": "unified", "request_model": data["request_model"],
        "jobs": [{"job_id": c["id"], "prompt": c["prompt"], "expected_count": c["expected_count"]}
                 for c in fingerprint.generate_challenges(3)], "retry_budget": 2,
    }.items() if k not in {"models", "tiers", "family_count", "label"}}


def evaluate(answer, job, detector):
    numbers = detector.engine.parse_numbers(answer)
    if len(numbers) > MAX_NUMBERS:
        return {"status": "error", "error": "too_many_numbers"}
    try:
        analysis = detector.engine.analyze_global_outputs(
            [{"text": answer, "expected_count": job["expected_count"]}], detector.bank)
    except ValueError as error:
        # 只把上游明确的短答错误转换为样本失败，其他评分故障保持可见。
        if str(error) != "没有可用回答：请粘贴完整数字序列；拒答或严重截断的回答不会计入。":
            raise
        return {"status": "error", "error": "insufficient_numbers", "parsed_numbers": len(numbers)}
    # 保存完整有序数字而非回答全文，既保留原评分输入，也限制宿主状态体积。
    return {"status": "ok", "error": None, "numbers": numbers,
            "parsed_numbers": len(numbers), "minimum_numbers": analysis["diagnostics"][0]["minimum_numbers"]}


def score(plan, results):
    detector = check_plan(plan)
    jobs = {j["job_id"]: j for j in plan["jobs"]}
    outputs, seen = [], set()
    for result in results:
        if result["status"] != "ok":
            continue
        identity = result["job_id"]
        if identity not in jobs or identity in seen:
            raise AppError("duplicate_or_unknown_sample")
        seen.add(identity)
        numbers = result["numbers"]
        if not isinstance(numbers, list) or len(numbers) > MAX_NUMBERS or any(
                type(n) is not int or not 1 <= n <= 355 for n in numbers):
            raise AppError("invalid_number_sample")
        outputs.append({"text": ",".join(map(str, numbers)), "expected_count": jobs[identity]["expected_count"]})
    analysis = detector.engine.analyze_global_outputs(outputs, detector.bank) if outputs else None
    valid = analysis["used_outputs"] if analysis else 0
    if valid < len(jobs):
        verdict = "insufficient"
        reasons = ["samples_incomplete" if valid else "no_valid_samples"]
    elif analysis.get("decision") == "reject":
        verdict = "rejected"
        reasons = []
    else:
        verdict = "attributed"
        reasons = []
    return {"method": "modeltrace", "verdict": verdict,
            "valid_samples": valid, "planned_samples": len(jobs),
            "reasons": reasons, "analysis": analysis}
