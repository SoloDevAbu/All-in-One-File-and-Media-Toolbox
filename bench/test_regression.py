import unittest

from regression import regressions


class PolicyTests(unittest.TestCase):
    def test_shared_and_different_hosts_only_enforce_size(self):
        reference = {"startup_ms": 1000, "installer_bytes": 10000}
        measured = {"startup_ms": 1300, "installer_bytes": 11001}
        for stable, comparable in [(False, True), (True, False)]:
            changes = dict(
                regressions(measured, reference, stable=stable, comparable=comparable)
            )
            self.assertEqual(changes, {"startup_ms": False, "installer_bytes": True})

    def test_stable_hosts_gate_both_directions_and_ignore_noise(self):
        reference = {
            "test.mib_s": 100,
            "peak_mib": 20,
            "scroll_fps": 60,
            "idle_cpu_pct": 0.1,
            "selection_ms": 10,
        }
        measured = {
            "test.mib_s": 74,
            "peak_mib": 32,
            "scroll_fps": 70,
            "idle_cpu_pct": 0.3,
            "selection_ms": 20,
        }
        self.assertEqual(
            dict(regressions(measured, reference, stable=True, comparable=True)),
            {"test.mib_s": True, "peak_mib": True},
        )


if __name__ == "__main__":
    unittest.main()
