import copy
import hashlib
import json
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import worker
import modeltrace_adapter as adapter


def sse(text):
    return 'data: ' + json.dumps({"type": "response.completed", "response": {
        "id": "fixture", "status": "completed", "output": [{"type": "message", "role": "assistant",
        "content": [{"type": "output_text", "text": text}]}]}}) + '\n\n'


class ModelTraceTests(unittest.TestCase):
    def setUp(self):
        self.plan = worker.handle({"op": "prepare", "method": "modeltrace", "tier": "fixed",
                                   "claimed_model": "unified", "request_model": "gpt-6-astra"})

    def sample(self, job, text):
        return {"job_id": job["job_id"], **worker.handle({"op": "evaluate", "plan": self.plan,
                "job_id": job["job_id"], "sse": sse(text)})}

    def score(self, samples):
        return worker.handle({"op": "score", "plan": self.plan, "results": samples})

    def test_vendor_is_exact_and_catalog_has_two_methods(self):
        for name, digest in adapter.SOURCE["files"].items():
            self.assertEqual(hashlib.sha256((adapter.VENDOR / name).read_bytes()).hexdigest(), digest)
        catalogs = worker.handle({"op": "catalog"})["methods"]
        self.assertEqual([c["method"] for c in catalogs], ["meow", "modeltrace"])
        self.assertEqual(len(catalogs[1]["models"]), 23)
        self.assertEqual(catalogs[1]["engine_version"], "9dfc8ae")
        self.assertTrue({"gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-sol", "gpt-6.1-terra"}
                        <= {m["id"] for m in catalogs[1]["models"]})
        self.assertEqual(catalogs[1]["family_count"], 2)

    def test_previous_v6_plan_resumes_with_original_bank_and_scorer(self):
        bank_hash = "77e3a4b469ffdd8de4a546cc790cf71b72caf6e3de777ccb82e2ce9d39b697f7"
        plan = {**self.plan, "hash": bank_hash, "engine_version": "09a0ae5", "version": "09a0ae5"}
        first = plan["jobs"][0]
        query = {"plan": plan, "job_id": first["job_id"]}
        self.assertEqual(worker.handle({"op": "payload", **query})["input"][0]["content"], first["prompt"])
        detector = adapter.check_plan(plan)
        self.assertIs(detector.engine, adapter.fingerprint_09a0ae5)
        self.assertIs(detector.engine.vp, adapter.v6_portable_09a0ae5)
        self.assertIsNot(detector.engine.vp, adapter.fingerprint.vp)
        results = []
        for job in plan["jobs"]:
            sample = worker.handle({"op": "evaluate", "plan": plan, "job_id": job["job_id"],
                                    "sse": sse("7," * job["expected_count"])})
            results.append({"job_id": job["job_id"], **sample})
        report = worker.handle({"op": "score", "plan": plan, "results": results})
        self.assertEqual(report["valid_samples"], 3)
        self.assertEqual(len(report["analysis"]["results"]), 22)
        self.assertNotIn("decision_checks", report["analysis"])
        self.assertNotIn("gpt-6.3-astra", {r["model"] for r in report["analysis"]["results"]})
        for invalid in ({**plan, "hash": self.plan["hash"]}, {**self.plan, "hash": bank_hash}):
            with self.assertRaises(worker.AppError):
                adapter.check_plan(invalid)

    def test_legacy_banks_and_both_checkout_line_endings_remain_available(self):
        for version, count in (("d4131b3", 17), ("6cd4a8f", 18)):
            bank = (adapter.VENDOR / f"data/unified_bank-{version}.json").read_bytes()
            jobs = [{"job_id": c["id"], "prompt": c["prompt"], "expected_count": c["expected_count"]}
                    for c in adapter.fingerprint_legacy.generate_challenges(3)]
            for content in (bank, bank.replace(b"\n", b"\r\n")):
                plan = {**self.plan, "hash": hashlib.sha256(content).hexdigest(),
                        "engine_version": version, "version": version, "jobs": jobs}
                detector = adapter.check_plan(plan)
                samples = [{"job_id": job["job_id"], **adapter.evaluate("7," * 333, job, detector)}
                           for job in jobs]
                result = adapter.score(plan, samples)
                self.assertEqual(result["valid_samples"], 3)
                self.assertEqual(result["verdict"], "attributed")
                self.assertEqual(len(result["analysis"]["results"]), count)

    def test_frozen_challenges_and_payload_use_provider_defaults(self):
        restored = json.loads(json.dumps(self.plan))
        self.assertEqual(len(restored["jobs"]), 3)
        self.assertEqual(restored["retry_budget"], 2)
        for job in restored["jobs"]:
            self.assertIn(str(job["expected_count"]), job["prompt"])
            query = {"op": "payload", "plan": restored, "job_id": job["job_id"]}
            payload = worker.handle(query)
            self.assertEqual(payload, {"model": "gpt-6-astra", "stream": True, "store": False,
                                      "input": [{"role": "user", "content": job["prompt"]}]})
            self.assertEqual(worker.handle(query), payload)

    def test_exact_original_score_for_one_two_three_answers(self):
        samples, outputs = [], []
        for index, job in enumerate(self.plan["jobs"]):
            text = ', '.join(str(1 + (i * (37 + index) + 13) % 355) for i in range(job["expected_count"]))
            samples.append(self.sample(job, text))
            outputs.append({"text": text, "expected_count": job["expected_count"]})
            report = self.score(samples)
            self.assertEqual(report["analysis"], adapter.fingerprint.analyze_global_outputs(outputs, adapter.BANK))
            self.assertEqual(report["valid_samples"], index + 1)
            if index < 2:
                self.assertEqual(report["verdict"], "insufficient")
            else:
                self.assertEqual(report["verdict"], "rejected")
                self.assertIsNone(report["analysis"]["accepted_model"])
                analysis = report["analysis"]
                thresholds = analysis["thresholds"]
                self.assertEqual(analysis["decision_checks"], {
                    "tau_abs": analysis["probability"] >= thresholds["tau_abs"],
                    "dom_rival": analysis["rival_dominance_ratio"] >= thresholds["dom_rival"],
                    "dom_u": analysis["unknown_dominance_ratio"] >= thresholds["dom_u"],
                })
                self.assertFalse(all(analysis["decision_checks"].values()))
            known_probability = sum(r["probability"] for r in report["analysis"]["results"])
            self.assertAlmostEqual(known_probability + report["analysis"]["unknown_probability"], 1)
            self.assertTrue(samples[-1]["answer_truncated"])
            self.assertLessEqual(len(samples[-1]["answer"].encode()), 256)
        self.assertLess(len(json.dumps({"plan": self.plan, "attempts": samples, "report": report}).encode()), 262144)

    def test_length_threshold_and_preserved_order(self):
        import math
        job = self.plan["jobs"][0]
        minimum = max(80, math.ceil(job["expected_count"] * .55))
        short = self.sample(job, '7,' * (minimum - 1))
        self.assertEqual(short["error"], "insufficient_numbers")
        accepted = self.sample(job, '7,' * minimum)
        self.assertEqual(accepted["status"], "ok")
        self.assertEqual(accepted["numbers"], [7] * minimum)
        self.assertEqual(accepted["minimum_numbers"], minimum)
        answer = '说明 2 项文字\n' + ','.join(str(i % 355 + 1) for i in range(333))
        self.assertEqual(self.sample(job, answer)["numbers"], adapter.fingerprint.parse_numbers(answer))

    def test_error_refusal_truncation_and_no_samples_do_not_attribute(self):
        job = self.plan["jobs"][0]
        for stream in ['data: {"type":"response.refusal.done"}\n\n',
                       'data: {"type":"response.output_text.delta","delta":"1,2"}\n\n',
                       'data: {"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}\n\n']:
            result = worker.handle({"op": "evaluate", "plan": self.plan, "job_id": job["job_id"], "sse": stream})
            self.assertEqual(result["status"], "error")
        no_answer = self.sample(job, 'I will not produce a sequence')
        self.assertEqual(no_answer["status"], "error")
        self.assertEqual(self.score([no_answer]), self.score([]))
        self.assertIsNone(self.score([])["analysis"])

    def test_duplicate_unknown_stale_and_corrupt_samples_rejected(self):
        job = self.plan["jobs"][0]
        result = self.sample(job, '7,' * 333)
        for samples in [[result, result], [{**result, "job_id": "missing"}], [{**result, "numbers": [True] * 333}]]:
            with self.assertRaises(worker.AppError):
                self.score(samples)
        for field in ['hash', 'engine_version']:
            altered = copy.deepcopy(self.plan)
            altered[field] = 'changed'
            with self.assertRaises(worker.AppError):
                worker.handle({"op": "score", "plan": altered, "results": []})
        self.assertEqual(self.sample(job, '7,' * 4097)["error"], "too_many_numbers")

    def test_legacy_meow_has_unchanged_results(self):
        plan = worker.prepare({"tier": "low", "claimed_model": "gpt-6-astra", "request_model": "gpt-6-astra"})
        del plan["method"]
        self.assertEqual(worker.handle({"op": "score", "plan": plan, "results": []}), worker.score(plan, []))
        for method in ['unknown', None]:
            with self.assertRaises(worker.AppError):
                worker.handle({"op": "prepare", "method": method})

    def test_scoring_fault_is_not_disguised_as_a_short_answer(self):
        with patch.object(adapter.fingerprint, 'analyze_global_outputs', side_effect=ValueError('broken bank')):
            with self.assertRaisesRegex(ValueError, 'broken bank'):
                self.sample(self.plan["jobs"][0], '7,' * 333)


if __name__ == '__main__':
    unittest.main()
