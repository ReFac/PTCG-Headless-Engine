"""The training and evaluation frontends must surface timeout fallbacks."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless

from tools.rust_bins import ROOT, release_binary

BINARY = release_binary("cardlab")


@skipUnless(BINARY.is_file(), "build the engine for end-to-end timeout tests")
class TimeoutReports(TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.tmp = Path(folder.name)

    def simulate(self, script, *args, timeout=0):
        result = subprocess.run([sys.executable, script, *args], check=True, cwd=ROOT,
                                capture_output=True, encoding="utf-8", timeout=60,
                                env=dict(os.environ, PYTHONUTF8="1", PTCG_AI_TIMEOUT_MS=str(timeout)))
        report = json.loads(result.stdout)
        if timeout == 0:
            self.assertIn("PTCG_AI_TIMEOUT_MS", result.stderr)
            self.assertGreater(report["ai_timeout_count"], 0)
        else:
            self.assertNotIn("ai_timeout_count", report)
            self.assertNotIn("PTCG_AI_TIMEOUT_MS", result.stderr)
        return report

    def test_resume_reports_only_new_fallbacks(self):
        path = self.tmp / "model.json"
        args = ("examples/train.py", "--model", path, "--episodes", "1", "--opponent", "greedy")
        total = 0
        for budget in (0, 0, 10000):
            report = self.simulate(*args, timeout=budget)
            self.assertEqual(sum(report["run"].values()), 1)
            total += report.get("ai_timeout_count", 0)
            self.assertEqual(json.loads(path.read_bytes())["ai_timeout_count"], total)

    def test_search_and_paired_evaluation_report_timeouts(self):
        self.simulate("examples/search.py", "--arms", "2", "--rounds", "2", "--pairs", "1",
                      "--holdout", "1", "--out", self.tmp / "chosen.json")
        cfg = json.loads((ROOT / "configs/fuzhou.json").read_bytes())
        cfg.update(opponents=[1], candidates=[5])
        cfg["train"]["pairs"] = cfg["holdout"]["pairs"] = 1
        config, out = self.tmp / "cfg.json", self.tmp / "report.json"
        config.write_text(json.dumps(cfg), encoding="utf-8")
        brief = self.simulate("tools/metagame.py", "--config", config, "--out", out)
        report = json.loads(out.read_bytes())
        evaluations = [*report["train"], report["holdout"]]
        self.assertEqual(brief["ai_timeout_count"], sum(e["ai_timeout_count"] for e in evaluations))
        for entry in evaluations:
            self.assertEqual(entry["ai_timeout_count"], entry["by_opponent"][0]["ai_timeout_count"])
