"""Run with python3 -m unittest discover -s training/test -p 'test_t075*.py'."""
import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import t075_treble as treble


class TrebleMetrics(unittest.TestCase):
    def test_missing_overtone_and_microphone_gain(self):
        time = np.arange(treble.RATE) / treble.RATE
        ring = np.sin(2 * np.pi * 440 * time)
        two = ring + .2 * np.sin(2 * np.pi * 880 * time)
        reference = treble.channel_metrics(two, 69)
        render = treble.channel_metrics(ring * .5, 69)
        self.assertAlmostEqual(render["pitch_hz"], 440, delta=1)
        self.assertEqual(treble.compare_partials(reference, render), ("1", "2", ""))
        self.assertAlmostEqual(treble.stereo_db(np.column_stack([ring, ring * .5])),
                               6.0206, places=3)

    def test_level_matching_preserves_stereo(self):
        x = np.array([[.25, -.125], [-.25, .125]])
        a, b = treble.match_levels([x, x * .01])
        np.testing.assert_allclose(a, b)
        self.assertLessEqual(np.max(abs(a)), .95)
