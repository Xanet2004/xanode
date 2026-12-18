import unittest

from summarize import anonymize, describe


class SummaryTests(unittest.TestCase):
    def test_ranges_preserve_repeat_count(self):
        self.assertEqual(describe([12, 14, 18]), {"median": 14, "min": 12, "max": 18, "n": 3})
        self.assertIsNone(describe([None]))

    def test_failed_rows_are_not_in_measurement_summary(self):
        report = {
            "schemaVersion": 1, "os": "Windows", "kernel": "10.0", "logicalProcessors": 4,
            "repetitions": 2, "seconds": 4, "extendedSeconds": 30,
            "gpuMemory": "unavailable", "installedSize": "unavailable",
            "runs": [
                {"candidate": "egui", "scenario": "idle-online", "status": "failed", "error": "private path"},
                {"candidate": "egui", "scenario": "idle-online", "status": "measured", "samples": [
                    {"privateMiB": 40, "summedWorkingSetMiB": 80, "cpuCorePercent": 1, "processes": 1},
                    {"privateMiB": 42, "summedWorkingSetMiB": 82, "cpuCorePercent": 3, "processes": 1},
                ]},
            ],
        }
        result = anonymize(report)
        self.assertNotIn("error", result["runs"][0])
        self.assertEqual(result["summary"][0]["successfulRuns"], 1)
        self.assertEqual(result["summary"][0]["privateMiB"]["median"], 41)
        self.assertEqual(result["summary"][0]["cpuCorePercent"]["median"], 2)


if __name__ == "__main__":
    unittest.main()
