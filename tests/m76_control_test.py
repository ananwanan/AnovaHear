"""Test the optional serial controller without a gadget or audio endpoint."""

import os
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from m76_pi_control import respond, serve


class ControlTest(unittest.TestCase):
    def test_commands(self):
        child = Mock()
        child.poll.return_value = None
        for bad in [b"", b"ARM\n", b"AH1A0000cafe\n", b"AH1M0000cafe",
                    b"AH1M0000CAFE\n", b"AH1M0000cafe\nextra"]:
            self.assertIsNone(respond(bad, child))
        self.assertEqual(respond(b"AH1S0000cafe\n", child), b"AH1R0000cafe\n")
        child.terminate.assert_not_called()
        self.assertEqual(respond(b"AH1M0000cafe\n", child), b"AH1T0000cafe\n")
        child.terminate.assert_called_once_with()
        child.poll.return_value = 0
        self.assertEqual(respond(b"AH1M0000cafe\n", child), b"AH1X0000cafe\n")
        child.terminate.assert_called_once_with()

    def test_split_frame_and_disconnect(self):
        child = Mock()
        child.poll.return_value = None
        with (
            patch("select.select", return_value=([1], [], [])),
            patch.object(os, "read", side_effect=[b"AH1", b"S0000cafe\n", b""]),
            patch.object(os, "write", return_value=13) as write,
        ):
            serve(1, child)
        write.assert_called_once_with(1, b"AH1R0000cafe\n")
        child.terminate.assert_not_called()


if __name__ == "__main__":
    unittest.main()
