"""Unit tests for tools/dashboard_data.py. Run: python3 -m unittest discover -s tools"""

import copy
import json
import os
import unittest

import dashboard_data as dd


class CheckTests(unittest.TestCase):
    def setUp(self):
        with open(dd.PROGRESS, encoding="utf-8") as f:
            self.good = json.load(f)

    def test_repo_file_is_valid(self):
        self.assertEqual(dd.check(self.good), [])

    def test_bad_item_status_is_reported(self):
        bad = copy.deepcopy(self.good)
        bad["phases"][0]["items"][0]["status"] = "finished"
        self.assertTrue(any("item 0" in e for e in dd.check(bad)))

    def test_done_when_needs_bool(self):
        bad = copy.deepcopy(self.good)
        bad["phases"][0]["done_when"][0]["done"] = "yes"
        self.assertTrue(any("done_when 0" in e for e in dd.check(bad)))

    def test_phase_ids_in_order(self):
        bad = copy.deepcopy(self.good)
        bad["phases"][1]["id"] = 5
        self.assertIn("phase ids must be 0, 1, 2, ... in order", dd.check(bad))

    def test_bad_time(self):
        bad = copy.deepcopy(self.good)
        bad["updated"] = "yesterday"
        self.assertTrue(any("updated" in e for e in dd.check(bad)))


if __name__ == "__main__":
    unittest.main()
